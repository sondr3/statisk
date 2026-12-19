use std::path::{Path, PathBuf};

use ahash::{HashMap, HashSet};
use anyhow::{Result, bail};

use crate::{
    asset::{Asset, PublicFile, is_buildable_css_file, is_js},
    build_mode::BuildMode,
    content::{Content, ContentType, PageSummary},
    ignorer::StatiskIgnore,
    lua::{LuaConfig, LuaStatisk, OutputId},
    templating::{is_page, is_partial},
    watcher::{ChangeKind, ChangeSet},
};

pub const LIVERELOAD_JS: &str = include_str!("livereload.js");

pub enum Render {
    Everything,
    Pages {
        out_paths: Vec<PathBuf>,
        stale: Vec<PathBuf>,
    },
}

pub struct Site {
    pub assets: Vec<Asset>,
    pub pages: Vec<Content>,
    pub public_files: Vec<PublicFile>,
    pub uses_pages: Option<HashSet<PathBuf>>,
}

impl Site {
    pub fn new() -> Self {
        Self {
            assets: vec![],
            pages: vec![],
            public_files: vec![],
            uses_pages: None,
        }
    }

    pub fn build(config: &LuaStatisk, mode: BuildMode) -> Result<Self> {
        let paths = &config.config;
        let pages = collect_all_pages(config)?;

        let mut assets = collect_css(paths, mode)?;
        assets.extend(collect_js(paths, mode)?);

        if mode == BuildMode::Normal {
            assets.push(Asset {
                source_name: "livereload.js".to_string(),
                build_path: paths.out_dir.join(Path::new("livereload.js")),
                content: LIVERELOAD_JS.to_string(),
            });
        }

        let public_files = collect_public_files(paths);

        Ok(Self {
            pages,
            assets,
            public_files,
            uses_pages: None,
        })
    }

    pub fn rebuild(
        &self,
        config: &LuaStatisk,
        mode: BuildMode,
        changeset: &ChangeSet,
    ) -> Result<(Site, Render)> {
        let paths = &config.config;

        let assets_changed = changeset.has(ChangeKind::JS) || changeset.has(ChangeKind::CSS);
        let all_pages_changed =
            changeset.has(ChangeKind::Content) || changeset.has(ChangeKind::Layout);
        let public_changed = changeset.has(ChangeKind::Public);

        if !assets_changed && !all_pages_changed && !public_changed {
            return self.rebuild_outputs(config, changeset);
        }

        let pages_changed = all_pages_changed
            || changeset.has(ChangeKind::Template)
            || changeset.has(ChangeKind::Watched);

        let assets = if assets_changed {
            let mut assets = collect_css(paths, mode)?;
            assets.extend(collect_js(paths, mode)?);

            if mode == BuildMode::Normal {
                assets.push(Asset {
                    source_name: "livereload.js".to_string(),
                    build_path: paths.out_dir.join(Path::new("livereload.js")),
                    content: LIVERELOAD_JS.to_string(),
                });
            }

            assets
        } else {
            self.assets.clone()
        };

        let pages = if pages_changed {
            collect_all_pages(config)?
        } else {
            self.pages.clone()
        };

        let public_files = if public_changed {
            collect_public_files(paths)
        } else {
            self.public_files.clone()
        };

        let site = Self {
            pages,
            assets,
            public_files,
            uses_pages: None,
        };
        Ok((site, Render::Everything))
    }

    fn rebuild_outputs(
        &self,
        config: &LuaStatisk,
        changeset: &ChangeSet,
    ) -> Result<(Site, Render)> {
        let dirty: HashSet<OutputId> = config
            .template_outputs()
            .filter(|(_, o)| changeset.paths().any(|p| o.globs.is_match(p)))
            .map(|(i, _)| i)
            .collect();
        let is_dirty = |page: &Content| page.output.is_some_and(|o| dirty.contains(&o));

        let fresh = collect_pages_where(config, |output| dirty.contains(&output))?;
        let out_paths: Vec<PathBuf> = fresh.iter().map(|p| p.out_path.clone()).collect();
        let stale = self
            .pages
            .iter()
            .filter(|p| is_dirty(p) && !out_paths.contains(&p.out_path))
            .map(|p| p.out_path.clone())
            .collect();

        let mut pages: Vec<Content> = self
            .pages
            .iter()
            .filter(|p| !is_dirty(p))
            .cloned()
            .collect();
        pages.extend(fresh);
        sort_pages(&mut pages);

        let render = if summaries(&self.pages, config)? == summaries(&pages, config)? {
            Render::Pages { out_paths, stale }
        } else if let Some(uses_pages) = &self.uses_pages {
            let mut out_paths = out_paths;
            for page in &pages {
                if uses_pages.contains(&page.out_path) && !out_paths.contains(&page.out_path) {
                    out_paths.push(page.out_path.clone());
                }
            }
            Render::Pages { out_paths, stale }
        } else {
            Render::Everything
        };

        let site = Self {
            pages,
            assets: self.assets.clone(),
            public_files: self.public_files.clone(),
            uses_pages: self.uses_pages.clone(),
        };
        Ok((site, render))
    }
}

fn summaries(pages: &[Content], config: &LuaStatisk) -> Result<Vec<PageSummary>> {
    pages.iter().map(|p| p.summary(config)).collect()
}

fn sort_pages(pages: &mut [Content]) {
    pages.sort_by(|a, b| a.out_path.cmp(&b.out_path));
}

fn collect_all_pages(config: &LuaStatisk) -> Result<Vec<Content>> {
    let mut pages = collect_content(&config.config)?;
    pages.extend(collect_pages(config)?);
    sort_pages(&mut pages);
    Ok(pages)
}

fn source_files(directory: &Path) -> impl Iterator<Item = PathBuf> {
    StatiskIgnore::walker(directory)
        .map(move |f| directory.join(f))
        .filter(|f| f.is_file())
}

fn collect_css(paths: &LuaConfig, mode: BuildMode) -> Result<Vec<Asset>> {
    source_files(&paths.css)
        .filter(|f| is_buildable_css_file(f))
        .map(|f| Asset::build_css(&f, mode))
        .collect()
}

fn collect_js(paths: &LuaConfig, mode: BuildMode) -> Result<Vec<Asset>> {
    source_files(&paths.js)
        .filter(|f| is_js(f))
        .map(|f| Asset::build_js(&f, mode))
        .collect()
}

pub fn collect_content(paths: &LuaConfig) -> Result<Vec<Content>> {
    source_files(&paths.content)
        .filter(|f| !is_partial(f))
        .map(|f| Content::from_path(&f, &paths.content, ContentType::from_ext(&f)?))
        .collect()
}

pub fn collect_pages(config: &LuaStatisk) -> Result<Vec<Content>> {
    collect_pages_where(config, |_| true)
}

fn collect_pages_where(
    config: &LuaStatisk,
    include: impl Fn(OutputId) -> bool,
) -> Result<Vec<Content>> {
    let paths = &config.config;
    let mut pages = Vec::new();
    let mut explicit_outs: HashMap<&str, PathBuf> = HashMap::default();

    for file in source_files(&paths.templates).filter(|f| is_page(f)) {
        let Ok(relative) = file.strip_prefix(&paths.root) else {
            continue;
        };
        let Some((index, output)) = config.template_output(relative) else {
            tracing::debug!("no template output for {relative:?}, skipping");
            continue;
        };
        if !include(index) {
            continue;
        }

        let mut page = Content::from_path(&file, &paths.templates, ContentType::from_ext(&file)?)?;
        if let Some(out) = &output.out {
            if let Some(previous) = explicit_outs.insert(out, relative.to_path_buf()) {
                bail!("both {previous:?} and {relative:?} would be written to '{out}'");
            }
            page.set_out_path(out);
        }
        page.output = Some(index);
        pages.push(page);
    }

    Ok(pages)
}

fn collect_public_files(paths: &LuaConfig) -> Vec<PublicFile> {
    source_files(&paths.public)
        .map(|f| PublicFile {
            path: f,
            prefix: paths.public.display().to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::{
        ops::Deref,
        path::{Path, PathBuf},
    };

    use mlua::Lua;

    use super::{Render, Site, collect_pages};
    use crate::{
        build_mode::BuildMode,
        lua::{LuaStatisk, create_lua_context},
        render::{render_pages, render_site},
        templating::Templates,
        utils::{find_files, is_file},
        watcher::{Change, ChangeKind, ChangeSet},
    };

    struct Loaded {
        _lua: Lua,
        statisk: LuaStatisk,
    }

    impl Deref for Loaded {
        type Target = LuaStatisk;

        fn deref(&self) -> &LuaStatisk {
            &self.statisk
        }
    }

    fn example_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("example")
    }

    fn example_config(outputs: &str) -> mlua::Result<Loaded> {
        load_config(&example_dir(), outputs)
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("statisk-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            for dir in ["templates", "content"] {
                for file in find_files(&example_dir().join(dir), is_file) {
                    let target = root.join(file.strip_prefix(example_dir()).unwrap());
                    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
                    std::fs::copy(&file, &target).unwrap();
                }
            }
            Scratch(root.canonicalize().unwrap())
        }

        fn edit(&self, path: &str, from: &str, to: &str) {
            let file = self.0.join(path);
            let content = std::fs::read_to_string(&file).unwrap();
            assert!(content.contains(from));
            std::fs::write(file, content.replace(from, to)).unwrap();
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn rebuild_after(name: &str, change: impl Fn(&Scratch)) -> Render {
        let scratch = Scratch::new(name);
        let config = load_config(&scratch.0, OUTPUTS).unwrap();
        let site = Site::build(&config, BuildMode::Normal).unwrap();
        change(&scratch);
        let changeset = changes(&[("templates/index.html", ChangeKind::Template)]);
        site.rebuild(&config, BuildMode::Normal, &changeset)
            .unwrap()
            .1
    }

    #[test]
    fn body_only_edit_stays_partial() {
        let render = rebuild_after("body", |s| {
            s.edit("templates/index.html", "Hello World!", "Hello there!")
        });
        match render {
            Render::Pages { out_paths, stale } => {
                assert_eq!(out_paths, vec![PathBuf::from("index.html")]);
                assert!(stale.is_empty());
            }
            Render::Everything => panic!("expected a partial render"),
        }
    }

    #[test]
    fn frontmatter_edit_before_any_render_renders_everything() {
        let render = rebuild_after("frontmatter", |s| {
            s.edit(
                "templates/index.html",
                r#"title = "Home""#,
                r#"title = "Start""#,
            )
        });
        assert!(matches!(render, Render::Everything));
    }

    #[test]
    fn removed_page_before_any_render_renders_everything() {
        let render = rebuild_after("removed", |s| {
            std::fs::remove_file(s.0.join("templates/index.html")).unwrap()
        });
        assert!(matches!(render, Render::Everything));
    }

    fn rendered_rebuild_after(name: &str, change: impl Fn(&Scratch)) -> (Vec<PathBuf>, Site) {
        let scratch = Scratch::new(name);
        let config = load_config(&scratch.0, OUTPUTS).unwrap();
        let templates = Templates::new(&config.config.templates).unwrap();
        let mut site = Site::build(&config, BuildMode::Normal).unwrap();
        render_site(&config, &templates, BuildMode::Normal, &mut site).unwrap();

        change(&scratch);
        let changeset = changes(&[("templates/index.html", ChangeKind::Template)]);
        let (mut next, render) = site
            .rebuild(&config, BuildMode::Normal, &changeset)
            .unwrap();
        let Render::Pages {
            mut out_paths,
            stale,
        } = render
        else {
            panic!("expected a partial render");
        };
        render_pages(
            &config,
            &templates,
            BuildMode::Normal,
            &mut next,
            &out_paths,
            &stale,
        )
        .unwrap();
        out_paths.sort();
        (out_paths, next)
    }

    #[test]
    fn rendering_records_which_pages_read_pages() {
        let (_, site) = rendered_rebuild_after("records", |_| {});
        let uses_pages = site.uses_pages.unwrap();
        assert_eq!(uses_pages.len(), 1);
        assert!(uses_pages.contains(Path::new("sitemap.xml")));
    }

    #[test]
    fn summary_change_renders_only_pages_reading_pages() {
        let (out_paths, _) = rendered_rebuild_after("summary", |s| {
            s.edit(
                "templates/index.html",
                r#"title = "Home""#,
                r#"title = "Start""#,
            )
        });
        assert_eq!(
            out_paths,
            vec![PathBuf::from("index.html"), PathBuf::from("sitemap.xml")]
        );
    }

    #[test]
    fn a_page_that_starts_reading_pages_is_tracked() {
        let (out_paths, site) = rendered_rebuild_after("starts", |s| {
            s.edit(
                "templates/index.html",
                "Hello World!",
                "{{ pages | length }} pages",
            )
        });
        assert_eq!(out_paths, vec![PathBuf::from("index.html")]);
        assert!(site.uses_pages.unwrap().contains(Path::new("index.html")));
    }

    #[test]
    fn ignored_sources_are_not_built() {
        let scratch = Scratch::new("ignored");
        std::fs::write(
            scratch.0.join(".statiskignore"),
            "content/pages/other.typ\ntemplates/404.html\n",
        )
        .unwrap();
        let config = load_config(&scratch.0, OUTPUTS).unwrap();
        let site = Site::build(&config, BuildMode::Normal).unwrap();
        let paths: Vec<_> = site.pages.iter().map(|p| p.out_path.clone()).collect();
        assert_eq!(
            paths,
            vec![
                PathBuf::from("about/index.html"),
                PathBuf::from("index.html"),
                PathBuf::from("sitemap.xml"),
            ]
        );
    }

    #[test]
    fn pages_are_sorted_by_output_path() {
        let config = example_config(OUTPUTS).unwrap();
        let site = Site::build(&config, BuildMode::Normal).unwrap();
        let paths: Vec<_> = site.pages.iter().map(|p| p.out_path.clone()).collect();
        let mut sorted = paths.clone();
        sorted.sort();
        assert_eq!(paths, sorted);
    }

    fn load_config(root: &Path, outputs: &str) -> mlua::Result<Loaded> {
        let lua = create_lua_context(root)?;
        let statisk = lua
            .load(format!(
                r#"
            local statisk = require("statisk")
            return {{
                site = {{ url = "https://www.example.org", title = "Example" }},
                outputs = {{ {outputs} }},
            }}"#
            ))
            .eval()?;
        Ok(Loaded { _lua: lua, statisk })
    }

    fn out_paths(outputs: &str) -> Vec<PathBuf> {
        let config = example_config(outputs).unwrap();
        let mut paths: Vec<_> = collect_pages(&config)
            .unwrap()
            .into_iter()
            .map(|p| p.out_path)
            .collect();
        paths.sort();
        paths
    }

    #[test]
    fn no_template_outputs_means_no_pages() {
        assert!(out_paths(r#"statisk.copy("public/**")"#).is_empty());
    }

    #[test]
    fn only_selected_templates_become_pages() {
        assert_eq!(
            out_paths(r#"statisk.template("index.html"), statisk.template("sitemap.xml")"#),
            vec![PathBuf::from("index.html"), PathBuf::from("sitemap.xml")]
        );
    }

    #[test]
    fn globs_never_select_partials_or_layouts() {
        assert_eq!(
            out_paths(r#"statisk.template("**")"#),
            vec![
                PathBuf::from("404.html"),
                PathBuf::from("index.html"),
                PathBuf::from("sitemap.xml")
            ]
        );
    }

    #[test]
    fn out_overrides_the_output_path() {
        let config =
            example_config(r#"statisk.template("sitemap.xml"):out("meta/map.xml")"#).unwrap();
        let pages = collect_pages(&config).unwrap();
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].out_path, PathBuf::from("meta/map.xml"));
        assert_eq!(pages[0].url, "meta/map.xml");
    }

    #[test]
    fn out_shared_by_several_templates_is_an_error() {
        let config = example_config(r#"statisk.template("*.html"):out("x.html")"#).unwrap();
        assert!(collect_pages(&config).is_err());
    }

    fn changes(changes: &[(&str, ChangeKind)]) -> ChangeSet {
        ChangeSet(
            changes
                .iter()
                .map(|(path, kind)| Change {
                    path: PathBuf::from(path),
                    kind: *kind,
                })
                .collect(),
        )
    }

    const OUTPUTS: &str = r#"
        statisk.template("index.html"),
        statisk.template("404.html"),
        statisk.template("sitemap.xml"):watch("content/pages/*.typ"):watch("data/*.json")
    "#;

    fn rebuild(changeset: &ChangeSet) -> (usize, Render) {
        let config = example_config(OUTPUTS).unwrap();
        let site = Site::build(&config, BuildMode::Normal).unwrap();
        let (next, render) = site.rebuild(&config, BuildMode::Normal, changeset).unwrap();
        assert_eq!(next.pages.len(), site.pages.len());
        (next.pages.len(), render)
    }

    fn rendered(changeset: &ChangeSet) -> Vec<PathBuf> {
        match rebuild(changeset).1 {
            Render::Pages {
                mut out_paths,
                stale,
            } => {
                assert!(stale.is_empty());
                out_paths.sort();
                out_paths
            }
            Render::Everything => panic!("expected a partial render"),
        }
    }

    #[test]
    fn page_template_change_renders_only_its_output() {
        let changeset = changes(&[("templates/index.html", ChangeKind::Template)]);
        assert_eq!(rendered(&changeset), vec![PathBuf::from("index.html")]);
    }

    #[test]
    fn watched_path_renders_the_watching_output() {
        let changeset = changes(&[("data/posts.json", ChangeKind::Watched)]);
        assert_eq!(rendered(&changeset), vec![PathBuf::from("sitemap.xml")]);
    }

    #[test]
    fn unmatched_change_renders_nothing() {
        let changeset = changes(&[("other/file.txt", ChangeKind::Watched)]);
        assert!(rendered(&changeset).is_empty());
    }

    #[test]
    fn hardcoded_pipelines_render_everything() {
        for (path, kind) in [
            ("content/pages/about.typ", ChangeKind::Content),
            ("templates/_base.html", ChangeKind::Layout),
            ("css/styles.css", ChangeKind::CSS),
            ("public/robots.txt", ChangeKind::Public),
        ] {
            let (_, render) = rebuild(&changes(&[(path, kind)]));
            assert!(matches!(render, Render::Everything), "{path}");
        }
    }

    fn render(outputs: &str, out_path: &str) -> anyhow::Result<String> {
        let config = example_config(outputs).unwrap();
        let templates = Templates::new(&config.config.templates).unwrap();
        let site = Site::build(&config, BuildMode::Normal).unwrap();
        let page = site
            .pages
            .iter()
            .find(|p| p.out_path == Path::new(out_path))
            .unwrap();
        page.render(BuildMode::Normal, &templates, &site, &config)
            .map(|rendered| rendered.output)
    }

    #[test]
    fn templates_see_every_page_without_a_filter() {
        let sitemap = render(
            r#"statisk.template("index.html"), statisk.template("sitemap.xml")"#,
            "sitemap.xml",
        )
        .unwrap();
        assert_eq!(sitemap.matches("<url>").count(), 4);
    }

    #[test]
    fn filter_selects_the_pages_a_template_sees() {
        let sitemap = render(
            r#"
            statisk.template("index.html"),
            statisk.template("sitemap.xml"):filter(function(page)
                return page.dir == "pages" and page.slug == nil
            end)"#,
            "sitemap.xml",
        )
        .unwrap();
        assert_eq!(sitemap.matches("<url>").count(), 2);
        assert!(sitemap.contains("https://www.example.org/about/"));
        assert!(sitemap.contains("https://www.example.org/other/"));
    }

    #[test]
    fn filter_errors_fail_the_render() {
        let result = render(
            r#"statisk.template("sitemap.xml"):filter(function(page) error("boom") end)"#,
            "sitemap.xml",
        );
        assert!(format!("{:?}", result.unwrap_err()).contains("boom"));
    }

    #[test]
    fn out_must_stay_inside_the_output_directory() {
        assert!(example_config(r#"statisk.template("index.html"):out("../x.html")"#).is_err());
        assert!(example_config(r#"statisk.template("index.html"):out("/tmp/x.html")"#).is_err());
    }
}
