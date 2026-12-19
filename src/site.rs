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
                bail!(
                    "both {} and {} would be written to '{out}'",
                    previous.display(),
                    relative.display()
                );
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
    use tempfile::TempDir;

    use super::{Render, Site, collect_pages};
    use crate::{
        build_mode::BuildMode,
        content::Content,
        lua::{LuaStatisk, create_lua_context},
        render::{render_pages, render_site},
        templating::Templates,
        utils::{find_files, is_file},
        watcher::{Change, ChangeKind, ChangeSet},
    };

    const OUTPUTS: &str = r#"
        statisk.template("index.html"),
        statisk.template("404.html"),
        statisk.template("sitemap.xml"):watch("content/pages/*.typ"):watch("data/*.json")
    "#;
    const INDEX: &str = "templates/index.html";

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

    fn load_config(root: &Path, outputs: &str) -> Loaded {
        let lua = create_lua_context(root).unwrap();
        let statisk = lua
            .load(format!(
                r#"
            local statisk = require("statisk")
            return {{
                site = {{ url = "https://www.example.org", title = "Example" }},
                outputs = {{ {outputs} }},
            }}"#
            ))
            .eval()
            .unwrap();
        Loaded { _lua: lua, statisk }
    }

    fn example_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("example")
    }

    fn example(outputs: &str) -> Loaded {
        load_config(&example_dir(), outputs)
    }

    struct Scratch {
        _dir: TempDir,
        root: PathBuf,
    }

    impl Scratch {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            for sources in ["templates", "content"] {
                for file in find_files(&example_dir().join(sources), is_file) {
                    let target = root.join(file.strip_prefix(example_dir()).unwrap());
                    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
                    std::fs::copy(&file, &target).unwrap();
                }
            }
            Scratch { _dir: dir, root }
        }

        fn edit(&self, path: &str, from: &str, to: &str) {
            let file = self.root.join(path);
            let content = std::fs::read_to_string(&file).unwrap();
            assert!(content.contains(from));
            std::fs::write(file, content.replace(from, to)).unwrap();
        }

        fn retitle(&self) {
            self.edit(INDEX, r#"title = "Home""#, r#"title = "Start""#);
        }
    }

    fn paths(paths: &[&str]) -> Vec<PathBuf> {
        paths.iter().map(PathBuf::from).collect()
    }

    fn out_paths(pages: &[Content]) -> Vec<PathBuf> {
        pages.iter().map(|p| p.out_path.clone()).collect()
    }

    fn change(path: &str, kind: ChangeKind) -> ChangeSet {
        let path = PathBuf::from(path);
        ChangeSet(std::iter::once(Change { path, kind }).collect())
    }

    fn rendered(render: Render) -> Option<Vec<PathBuf>> {
        match render {
            Render::Everything => None,
            Render::Pages {
                mut out_paths,
                stale,
            } => {
                assert_eq!(stale, paths(&[]));
                out_paths.sort();
                Some(out_paths)
            }
        }
    }

    fn rebuild(path: &str, kind: ChangeKind) -> Option<Vec<PathBuf>> {
        let config = example(OUTPUTS);
        let site = Site::build(&config, BuildMode::Normal).unwrap();
        let (next, render) = site
            .rebuild(&config, BuildMode::Normal, &change(path, kind))
            .unwrap();
        assert_eq!(next.pages.len(), site.pages.len());
        rendered(render)
    }

    fn rebuild_after(
        render_first: bool,
        edit: impl Fn(&Scratch),
    ) -> (Option<Vec<PathBuf>>, Vec<PathBuf>) {
        let scratch = Scratch::new();
        let config = load_config(&scratch.root, OUTPUTS);
        let templates = Templates::new(&config.config.templates).unwrap();
        let mut site = Site::build(&config, BuildMode::Normal).unwrap();
        if render_first {
            render_site(&config, &templates, BuildMode::Normal, &mut site).unwrap();
        }

        edit(&scratch);
        let (mut next, render) = site
            .rebuild(
                &config,
                BuildMode::Normal,
                &change(INDEX, ChangeKind::Template),
            )
            .unwrap();
        if let Render::Pages { out_paths, stale } = &render {
            render_pages(
                &config,
                &templates,
                BuildMode::Normal,
                &mut next,
                out_paths,
                stale,
            )
            .unwrap();
        }

        let mut uses_pages: Vec<_> = next.uses_pages.unwrap_or_default().into_iter().collect();
        uses_pages.sort();
        (rendered(render), uses_pages)
    }

    fn render(outputs: &str, out_path: &str) -> anyhow::Result<String> {
        let config = example(outputs);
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
    fn outputs_select_which_templates_become_pages() {
        for (outputs, expected) in [
            (r#"statisk.copy("public/**")"#, paths(&[])),
            (
                r#"statisk.template("index.html"), statisk.template("sitemap.xml")"#,
                paths(&["index.html", "sitemap.xml"]),
            ),
            (
                r#"statisk.template("**")"#,
                paths(&["404.html", "index.html", "sitemap.xml"]),
            ),
        ] {
            let mut pages = out_paths(&collect_pages(&example(outputs)).unwrap());
            pages.sort();
            assert_eq!(pages, expected, "{outputs}");
        }
    }

    #[test]
    fn out_overrides_the_output_path() {
        let config = example(r#"statisk.template("sitemap.xml"):out("meta/map.xml")"#);
        let pages = collect_pages(&config).unwrap();
        assert_eq!(out_paths(&pages), paths(&["meta/map.xml"]));
        assert_eq!(pages[0].url, "meta/map.xml");
    }

    #[test]
    fn out_shared_by_several_templates_is_an_error() {
        let config = example(r#"statisk.template("*.html"):out("x.html")"#);
        let error = collect_pages(&config).unwrap_err().to_string();
        assert!(error.ends_with("would be written to 'x.html'"), "{error}");
    }

    #[test]
    fn pages_are_sorted_and_skip_ignored_sources() {
        let scratch = Scratch::new();
        std::fs::write(
            scratch.root.join(".statiskignore"),
            "content/pages/other.typ\ntemplates/404.html\n",
        )
        .unwrap();
        let site = Site::build(&load_config(&scratch.root, OUTPUTS), BuildMode::Normal).unwrap();
        assert_eq!(
            out_paths(&site.pages),
            paths(&["about/index.html", "index.html", "sitemap.xml"])
        );
    }

    #[test]
    fn changes_render_only_the_outputs_they_match() {
        for (path, kind, expected) in [
            (INDEX, ChangeKind::Template, Some(paths(&["index.html"]))),
            (
                "data/posts.json",
                ChangeKind::Watched,
                Some(paths(&["sitemap.xml"])),
            ),
            ("other/file.txt", ChangeKind::Watched, Some(paths(&[]))),
            ("content/pages/about.typ", ChangeKind::Content, None),
            ("templates/_base.html", ChangeKind::Layout, None),
            ("css/styles.css", ChangeKind::CSS, None),
            ("public/robots.txt", ChangeKind::Public, None),
        ] {
            assert_eq!(rebuild(path, kind), expected, "{path}");
        }
    }

    #[test]
    fn body_only_edit_stays_partial() {
        let (rendered, _) = rebuild_after(false, |s| s.edit(INDEX, "Hello World!", "Hello there!"));
        assert_eq!(rendered, Some(paths(&["index.html"])));
    }

    #[test]
    fn summary_change_before_any_render_renders_everything() {
        let (rendered, _) = rebuild_after(false, Scratch::retitle);
        assert_eq!(rendered, None);

        let (rendered, _) = rebuild_after(false, |s| {
            std::fs::remove_file(s.root.join(INDEX)).unwrap();
        });
        assert_eq!(rendered, None);
    }

    #[test]
    fn summary_change_after_a_render_renders_only_pages_reading_pages() {
        let (rendered, _) = rebuild_after(true, Scratch::retitle);
        assert_eq!(rendered, Some(paths(&["index.html", "sitemap.xml"])));
    }

    #[test]
    fn rendering_tracks_which_pages_read_pages() {
        let (_, uses_pages) = rebuild_after(true, |_| {});
        assert_eq!(uses_pages, paths(&["sitemap.xml"]));

        let (rendered, uses_pages) = rebuild_after(true, |s| {
            s.edit(INDEX, "Hello World!", "{{ pages | length }} pages");
        });
        assert_eq!(rendered, Some(paths(&["index.html"])));
        assert_eq!(uses_pages, paths(&["index.html", "sitemap.xml"]));
    }

    #[test]
    fn filter_selects_the_pages_a_template_sees() {
        let unfiltered = render(
            r#"statisk.template("index.html"), statisk.template("sitemap.xml")"#,
            "sitemap.xml",
        )
        .unwrap();
        assert_eq!(unfiltered.matches("<url>").count(), 4);

        let filtered = render(
            r#"
            statisk.template("index.html"),
            statisk.template("sitemap.xml"):filter(function(page)
                return page.dir == "pages" and page.slug == nil
            end)"#,
            "sitemap.xml",
        )
        .unwrap();
        assert_eq!(filtered.matches("<url>").count(), 2);
        assert!(filtered.contains("https://www.example.org/about/"));
        assert!(filtered.contains("https://www.example.org/other/"));
    }

    #[test]
    fn filter_errors_fail_the_render() {
        let result = render(
            r#"statisk.template("sitemap.xml"):filter(function(page) error("boom") end)"#,
            "sitemap.xml",
        );
        assert!(format!("{:?}", result.unwrap_err()).contains("boom"));
    }
}
