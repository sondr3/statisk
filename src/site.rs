use std::path::{Path, PathBuf};

use ahash::{HashMap, HashSet};
use anyhow::{Result, anyhow, bail};

use crate::{
    asset::{Asset, HIGHLIGHT_CSS, PublicFile, is_buildable_css_file, is_js},
    build_mode::BuildMode,
    content::{Content, PageSummary},
    ignorer::StatiskIgnore,
    lua::{LuaConfig, LuaStatisk, OutputId},
    templating::is_page,
    typst::TypstInputs,
    watcher::{ChangeKind, ChangeSet},
};

pub const LIVERELOAD_JS: &str = include_str!("livereload.js");

pub enum Render {
    Everything,
    Pages(Vec<PathBuf>),
}

pub struct Rebuild {
    pub pages: Render,
    pub assets: bool,
    pub public: bool,
    pub stale: Vec<PathBuf>,
}

pub struct Site {
    pub assets: Vec<Asset>,
    pub pages: Vec<Content>,
    pub fanouts: Vec<Content>,
    pub public_files: Vec<PublicFile>,
    pub uses_pages: Option<HashSet<PathBuf>>,
}

impl Site {
    pub fn build(config: &LuaStatisk, mode: BuildMode) -> Result<Self> {
        let paths = &config.config;
        let (pages, fanouts) = collect_all_pages(config, mode)?;

        let assets = collect_assets(paths, mode)?;
        let public_files = collect_public_files(config)?;

        Ok(Self {
            pages,
            fanouts,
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
    ) -> Result<(Site, Rebuild)> {
        let paths = &config.config;

        let assets_changed = changeset.has(ChangeKind::JS) || changeset.has(ChangeKind::CSS);
        let public_changed = changeset.has(ChangeKind::Public)
            || changeset
                .paths()
                .any(|p| config.copy_outputs().any(|o| o.source.is_match(p)));

        let assets = if assets_changed {
            collect_assets(paths, mode)?
        } else {
            self.assets.clone()
        };
        let public_files = if public_changed {
            collect_public_files(config)?
        } else {
            self.public_files.clone()
        };

        let changed_content: Vec<PathBuf> = changeset
            .0
            .iter()
            .filter(|c| c.kind == ChangeKind::Content)
            .map(|c| paths.root.join(&c.path))
            .collect();
        let all_content = changed_content
            .iter()
            .any(|p| !is_content_page(p, &paths.content));
        let dirty: HashSet<OutputId> = config
            .template_outputs()
            .filter(|(_, o)| changeset.paths().any(|p| o.globs.is_match(p)))
            .map(|(i, _)| i)
            .collect();
        let is_replaced = |page: &Content| match page.output {
            Some(output) => dirty.contains(&output),
            None => all_content || changed_content.contains(&page.source),
        };

        let inputs = TypstInputs::new(config, mode)?;
        let mut fresh = if all_content {
            collect_content(paths, &inputs)?
        } else {
            changed_content
                .iter()
                .filter(|p| p.is_file() && is_content_page(p, &paths.content))
                .map(|p| Content::from_path(p, &paths.content, &inputs))
                .collect::<Result<Vec<_>>>()?
        };
        if !dirty.is_empty() {
            fresh.extend(collect_pages_where(config, |output| {
                dirty.contains(&output)
            })?);
        }
        drop_drafts(&mut fresh, mode);
        let (fresh, fresh_fanouts) = split_fanouts(config, fresh);
        let mut out_paths: Vec<PathBuf> = fresh.iter().map(|p| p.out_path.clone()).collect();

        let mut pages: Vec<Content> = self
            .pages
            .iter()
            .filter(|p| p.generated.is_none() && !is_replaced(p))
            .cloned()
            .collect();
        pages.extend(fresh);
        let mut fanouts: Vec<Content> = self
            .fanouts
            .iter()
            .filter(|p| !is_replaced(p))
            .cloned()
            .collect();
        fanouts.extend(fresh_fanouts);
        let pages = expand(config, pages, &fanouts)?;

        let generated = |pages: &[Content], only_dirty: bool| -> Vec<PathBuf> {
            pages
                .iter()
                .filter(|p| p.generated.is_some())
                .filter(|p| !only_dirty || p.output.is_some_and(|o| dirty.contains(&o)))
                .map(|p| p.out_path.clone())
                .collect()
        };
        out_paths.extend(generated(&pages, true));

        let render = if changeset.has(ChangeKind::Layout)
            || asset_paths(&self.assets) != asset_paths(&assets)
        {
            Render::Everything
        } else if summaries(&self.pages, config)? == summaries(&pages, config)? {
            Render::Pages(out_paths)
        } else if let Some(uses_pages) = &self.uses_pages {
            for page in &pages {
                if uses_pages.contains(&page.out_path) && !out_paths.contains(&page.out_path) {
                    out_paths.push(page.out_path.clone());
                }
            }
            for out_path in generated(&pages, false) {
                if !out_paths.contains(&out_path) {
                    out_paths.push(out_path);
                }
            }
            Render::Pages(out_paths)
        } else {
            Render::Everything
        };

        let site = Self {
            pages,
            fanouts,
            assets,
            public_files,
            uses_pages: self.uses_pages.clone(),
        };
        let written = site.out_files();
        let stale = self
            .out_files()
            .into_iter()
            .filter(|path| !written.contains(path))
            .collect();

        let rebuild = Rebuild {
            pages: render,
            assets: assets_changed,
            public: public_changed,
            stale,
        };
        Ok((site, rebuild))
    }

    fn out_files(&self) -> HashSet<PathBuf> {
        let pages = self.pages.iter().map(|p| p.out_path.clone());
        let assets = self.assets.iter().map(|a| a.build_path.clone());
        let source_maps = self.assets.iter().filter_map(Asset::source_map_path);
        let public = self.public_files.iter().map(|f| f.dest.clone());
        pages
            .chain(assets)
            .chain(source_maps)
            .chain(public)
            .collect()
    }
}

fn asset_paths(assets: &[Asset]) -> HashSet<(&str, &Path)> {
    assets
        .iter()
        .map(|a| (a.source_name.as_str(), a.build_path.as_path()))
        .collect()
}

fn collect_assets(paths: &LuaConfig, mode: BuildMode) -> Result<Vec<Asset>> {
    let mut assets = collect_css(paths, mode)?;
    if let Some(highlight) = Asset::build_highlight(paths, mode)? {
        if assets
            .iter()
            .any(|a| a.source_name == highlight.source_name)
        {
            bail!(
                "css/{HIGHLIGHT_CSS} clashes with the stylesheet generated for the highlight theme"
            );
        }
        assets.push(highlight);
    }
    assets.extend(collect_js(paths, mode)?);

    if mode == BuildMode::Normal {
        assets.push(Asset {
            source_name: "livereload.js".to_string(),
            build_path: PathBuf::from("livereload.js"),
            content: LIVERELOAD_JS.to_string(),
            source_map: None,
        });
    }

    Ok(assets)
}

fn summaries(pages: &[Content], config: &LuaStatisk) -> Result<Vec<PageSummary>> {
    pages.iter().map(|p| p.summary(config)).collect()
}

fn sort_pages(pages: &mut [Content]) {
    pages.sort_by(|a, b| a.out_path.cmp(&b.out_path));
}

fn ensure_unique_out_paths(pages: &[Content], root: &Path) -> Result<()> {
    let relative = |page: &Content| {
        let source = page.source.strip_prefix(root).unwrap_or(&page.source);
        source.display().to_string()
    };

    for pair in pages.windows(2) {
        if pair[0].out_path == pair[1].out_path {
            bail!(
                "both {} and {} would be written to '{}'",
                relative(&pair[0]),
                relative(&pair[1]),
                pair[0].out_path.display()
            );
        }
    }

    Ok(())
}

fn drop_drafts(pages: &mut Vec<Content>, mode: BuildMode) {
    if mode == BuildMode::Optimized {
        pages.retain(|page| !page.frontmatter.draft);
    }
}

fn split_fanouts(config: &LuaStatisk, pages: Vec<Content>) -> (Vec<Content>, Vec<Content>) {
    pages.into_iter().partition(|page| {
        page.output
            .is_none_or(|output| config.output(output).each.is_none())
    })
}

fn expand(
    config: &LuaStatisk,
    mut pages: Vec<Content>,
    fanouts: &[Content],
) -> Result<Vec<Content>> {
    let root = &config.config.root;
    sort_pages(&mut pages);
    let summaries = summaries(&pages, config)?;
    let mut generated = Vec::new();

    for fanout in fanouts {
        let Some(id) = fanout.output else { continue };
        let output = config.output(id);
        let source = fanout.source.strip_prefix(root).unwrap_or(&fanout.source);

        let mut visible = Vec::new();
        for summary in &summaries {
            let included = output
                .includes(summary)
                .map_err(|err| anyhow!("filter failed for {}: {err}", source.display()))?;
            if included {
                visible.push(summary);
            }
        }

        let entries = output
            .entries(visible)
            .map_err(|err| anyhow!("each failed for {}: {err}", source.display()))?;
        generated.extend(entries.into_iter().map(|entry| fanout.generate(entry)));
    }

    pages.extend(generated);
    sort_pages(&mut pages);
    ensure_unique_out_paths(&pages, root)?;
    Ok(pages)
}

fn collect_all_pages(config: &LuaStatisk, mode: BuildMode) -> Result<(Vec<Content>, Vec<Content>)> {
    let inputs = TypstInputs::new(config, mode)?;
    let mut pages = collect_content(&config.config, &inputs)?;
    pages.extend(collect_pages(config)?);
    drop_drafts(&mut pages, mode);
    let (pages, fanouts) = split_fanouts(config, pages);
    let pages = expand(config, pages, &fanouts)?;
    Ok((pages, fanouts))
}

fn source_files(directory: &Path) -> impl Iterator<Item = PathBuf> {
    StatiskIgnore::walker(directory)
        .map(move |f| directory.join(f))
        .filter(|f| f.is_file())
}

fn collect_css(paths: &LuaConfig, mode: BuildMode) -> Result<Vec<Asset>> {
    source_files(&paths.css)
        .filter(|f| is_buildable_css_file(f))
        .map(|f| Asset::build_css(&f, paths, mode))
        .collect()
}

fn collect_js(paths: &LuaConfig, mode: BuildMode) -> Result<Vec<Asset>> {
    source_files(&paths.js)
        .filter(|f| is_js(f))
        .map(|f| Asset::build_js(&f, paths, mode))
        .collect()
}

fn is_content_page(path: &Path, content: &Path) -> bool {
    let relative = path.strip_prefix(content).unwrap_or(path);
    path.extension().is_some_and(|ext| ext == "typ")
        && !relative
            .components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with('_'))
}

pub fn collect_content(paths: &LuaConfig, inputs: &TypstInputs) -> Result<Vec<Content>> {
    source_files(&paths.content)
        .filter(|f| is_content_page(f, &paths.content))
        .map(|f| Content::from_path(&f, &paths.content, inputs))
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

        let mut page = Content::from_path(&file, &paths.templates, &TypstInputs::default())?;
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

fn collect_public_files(config: &LuaStatisk) -> Result<Vec<PublicFile>> {
    let paths = &config.config;
    let mut files = Vec::new();

    for output in config.copy_outputs() {
        let base = paths.root.join(&output.base);
        for path in StatiskIgnore::copy_walker(&base, &paths.out_dir) {
            let Ok(relative) = path.strip_prefix(&paths.root) else {
                continue;
            };
            if !output.source.is_match(relative) {
                continue;
            }

            let dest = path.strip_prefix(&base)?;
            let dest = match &output.out {
                Some(out) => Path::new(out).join(dest),
                None => dest.to_owned(),
            };
            files.push(PublicFile { path, dest });
        }
    }

    Ok(files)
}

#[cfg(test)]
mod tests {
    use std::{
        ops::Deref,
        path::{Path, PathBuf},
    };

    use mlua::Lua;
    use tempfile::TempDir;

    use super::{Rebuild, Render, Site, collect_assets, collect_pages};
    use crate::{
        build_mode::BuildMode,
        content::Content,
        lua::{LuaStatisk, create_lua_context},
        render::{RenderPass, render_rebuild, render_site},
        templating::Templates,
        watcher::{Change, ChangeKind, ChangeSet},
    };

    const OUTPUTS: &str = r#"
        statisk.template("index.html"),
        statisk.template("404.html"),
        statisk.template("sitemap.xml"):watch("content/pages/*.typ"):watch("data/*.json"),
        statisk.copy("fonts/*")
    "#;
    const INDEX: &str = "templates/index.html";
    const FIXTURE: &[(&str, &str)] = &[
        (
            "templates/_base.html",
            "<title>{{ title }}</title>{% block content %}{% endblock %}",
        ),
        (
            INDEX,
            "+++\ntitle = \"Home\"\n+++\n{% extends \"_base.html\" %}\n\
             {% block content %}Hello World!{% endblock %}",
        ),
        (
            "templates/404.html",
            "+++\ntitle = \"404\"\n+++\n{% extends \"_base.html\" %}",
        ),
        (
            "templates/sitemap.xml",
            "{% for page in pages %}<url><loc>{{ page.canonical_url }}</loc></url>{% endfor %}",
        ),
        (
            "templates/pages/[page].html",
            "{% extends \"_base.html\" %}\n{% block content %}{{ content }}{% endblock %}",
        ),
        (
            "content/pages/about.typ",
            "#metadata((title: \"About\", description: \"About me\")) <frontmatter>\n\n\
             == Hello, world!",
        ),
        (
            "content/pages/other.typ",
            "#metadata((title: \"Other page\", description: \"Some other page\")) <frontmatter>\n\n\
             With words",
        ),
    ];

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

    struct Scratch {
        _dir: TempDir,
        root: PathBuf,
    }

    impl Scratch {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            let scratch = Scratch { _dir: dir, root };
            for (path, content) in FIXTURE {
                scratch.write(path, content);
            }
            scratch
        }

        fn config(&self, outputs: &str) -> Loaded {
            load_config(&self.root, outputs)
        }

        fn edit(&self, path: &str, from: &str, to: &str) {
            let file = self.root.join(path);
            let content = std::fs::read_to_string(&file).unwrap();
            assert!(content.contains(from));
            std::fs::write(file, content.replace(from, to)).unwrap();
        }

        fn write(&self, path: &str, content: &str) {
            let file = self.root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, content).unwrap();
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

    fn rendered(rebuild: Rebuild) -> Option<Vec<PathBuf>> {
        match rebuild.pages {
            Render::Everything => None,
            Render::Pages(mut out_paths) => {
                assert_eq!(rebuild.stale, paths(&[]));
                out_paths.sort();
                Some(out_paths)
            }
        }
    }

    fn rebuild(path: &str, kind: ChangeKind) -> Option<Vec<PathBuf>> {
        let scratch = Scratch::new();
        let config = scratch.config(OUTPUTS);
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
        let config = scratch.config(OUTPUTS);
        let templates = Templates::new(&config.config.templates).unwrap();
        let mut site = Site::build(&config, BuildMode::Normal).unwrap();
        if render_first {
            render_site(&config, &templates, BuildMode::Normal, &mut site).unwrap();
        }

        edit(&scratch);
        let (mut next, rebuild) = site
            .rebuild(
                &config,
                BuildMode::Normal,
                &change(INDEX, ChangeKind::Template),
            )
            .unwrap();
        if matches!(rebuild.pages, Render::Pages(_)) {
            render_rebuild(&config, &templates, BuildMode::Normal, &mut next, &rebuild).unwrap();
        }

        let mut uses_pages: Vec<_> = next.uses_pages.unwrap_or_default().into_iter().collect();
        uses_pages.sort();
        (rendered(rebuild), uses_pages)
    }

    fn render(outputs: &str, out_path: &str) -> anyhow::Result<String> {
        let scratch = Scratch::new();
        let config = scratch.config(outputs);
        let templates = Templates::new(&config.config.templates).unwrap();
        let site = Site::build(&config, BuildMode::Normal).unwrap();
        let page = site
            .pages
            .iter()
            .find(|p| p.out_path == Path::new(out_path))
            .unwrap();
        let pass = RenderPass::new(&config, &templates, BuildMode::Normal, &site)?;
        page.render(&pass).map(|rendered| rendered.output)
    }

    #[test]
    fn out_shared_by_several_templates_is_an_error() {
        let scratch = Scratch::new();
        let config = scratch.config(r#"statisk.template("*.html"):out("x.html")"#);
        let error = collect_pages(&config).unwrap_err().to_string();
        assert!(error.ends_with("would be written to 'x.html'"), "{error}");
    }

    #[test]
    fn pages_sharing_an_out_path_are_an_error() {
        let scratch = Scratch::new();
        let about = std::fs::read_to_string(scratch.root.join("content/pages/about.typ")).unwrap();
        scratch.write("content/blog/about.typ", &about);

        let config = scratch.config(OUTPUTS);
        let error = Site::build(&config, BuildMode::Normal).err().unwrap();
        assert_eq!(
            error.to_string(),
            "both content/blog/about.typ and content/pages/about.typ \
             would be written to 'about/index.html'"
        );
    }

    #[test]
    fn highlight_themes_become_a_stylesheet_asset() {
        let scratch = Scratch::new();
        let mut config = scratch.config(OUTPUTS);
        let built = |config: &LuaStatisk, mode| {
            let assets = collect_assets(&config.config, mode).unwrap();
            assets
                .into_iter()
                .find(|a| a.source_name == "highlight.css")
        };
        assert!(built(&config.statisk, BuildMode::Normal).is_none());

        config.statisk.config.highlight.theme = Some("github_light".to_string());
        config.statisk.config.highlight.dark_theme = Some("github_dark".to_string());

        let dev = built(&config.statisk, BuildMode::Normal).unwrap();
        assert_eq!(dev.build_path, Path::new("highlight.css"));
        assert!(dev.content.contains(".l-keyword"), "{}", dev.content);
        assert!(dev.content.contains("[data-theme=dark] .l-keyword"));

        let production = built(&config.statisk, BuildMode::Optimized).unwrap();
        assert_ne!(production.build_path, Path::new("highlight.css"));
        assert!(production.content.contains(".l-keyword"));
        assert!(production.content.len() < dev.content.len());

        scratch.write("css/highlight.css", "");
        let error = collect_assets(&config.statisk.config, BuildMode::Normal).unwrap_err();
        assert!(error.to_string().contains("clashes"), "{error}");
    }

    #[test]
    fn drafts_are_only_built_in_dev() {
        let scratch = Scratch::new();
        scratch.edit(
            "content/pages/other.typ",
            "description:",
            "draft: true, description:",
        );
        let config = scratch.config(OUTPUTS);

        let dev = Site::build(&config, BuildMode::Normal).unwrap();
        assert!(out_paths(&dev.pages).contains(&PathBuf::from("other/index.html")));

        let production = Site::build(&config, BuildMode::Optimized).unwrap();
        assert!(!out_paths(&production.pages).contains(&PathBuf::from("other/index.html")));
    }

    #[test]
    fn typst_pages_follow_the_files_they_load() {
        let scratch = Scratch::new();
        scratch.write("content/_shared/names.typ", "#let name = \"shared\"");
        scratch.write("content/pages/facts.json", r#"{ "answer": 42 }"#);
        scratch.write(
            "content/pages/assets.typ",
            "#metadata((title: \"Assets\")) <frontmatter>\n\
             #import \"/_shared/names.typ\": name\n\
             #name #json(\"facts.json\").answer\n\
             #datetime.today().display(\"[year]\")",
        );

        let config = scratch.config(OUTPUTS);
        let site = Site::build(&config, BuildMode::Normal).unwrap();
        let page = site
            .pages
            .iter()
            .find(|p| p.out_path == Path::new("assets/index.html"))
            .unwrap();
        assert!(page.body.contains("shared 42 20"), "{}", page.body);

        scratch.edit("content/pages/facts.json", "42", "43");
        scratch.edit("content/_shared/names.typ", "shared", "common");
        for (path, expected) in [
            ("content/pages/facts.json", "common 43"),
            ("content/_shared/names.typ", "common 43"),
            ("content/pages/about.typ", "shared 42"),
        ] {
            let (next, _) = site
                .rebuild(
                    &config,
                    BuildMode::Normal,
                    &change(path, ChangeKind::Content),
                )
                .unwrap();
            let page = next
                .pages
                .iter()
                .find(|p| p.out_path == Path::new("assets/index.html"))
                .unwrap();
            assert!(page.body.contains(expected), "{path}: {}", page.body);
        }
    }

    #[test]
    fn typst_pages_read_the_configuration_from_sys_inputs() {
        let scratch = Scratch::new();
        scratch.write(
            "content/pages/inputs.typ",
            "#metadata((title: \"Inputs\")) <frontmatter>\n\
             #let inputs = sys.inputs\n\
             #inputs.config.site.title, #inputs.data.projects.at(0).name, \
             #inputs.data.count, #if inputs.is_dev [dev] else [production]",
        );

        let lua = create_lua_context(&scratch.root).unwrap();
        let config: LuaStatisk = lua
            .load(
                r#"
                return {
                    site = { url = "https://www.example.org", title = "Example" },
                    data = { count = 3, projects = { { name = "statisk" } } },
                }"#,
            )
            .eval()
            .unwrap();

        for (mode, expected) in [
            (BuildMode::Normal, "Example, statisk, 3, dev"),
            (BuildMode::Optimized, "Example, statisk, 3, production"),
        ] {
            let site = Site::build(&config, mode).unwrap();
            let page = site
                .pages
                .iter()
                .find(|p| p.out_path == Path::new("inputs/index.html"))
                .unwrap();
            assert!(page.body.contains(expected), "{}", page.body);
        }
    }

    #[test]
    fn unknown_frontmatter_fields_are_an_error() {
        let scratch = Scratch::new();
        scratch.edit(INDEX, "title =", "tags = []\ntitle =");

        let config = scratch.config(OUTPUTS);
        let error = Site::build(&config, BuildMode::Normal).err().unwrap();
        assert!(
            format!("{error:#}").contains("unknown field `tags`"),
            "{error:#}"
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
            ("fonts/inter.woff2", ChangeKind::Watched, Some(paths(&[]))),
            (
                "content/pages/about.typ",
                ChangeKind::Content,
                Some(paths(&["about/index.html", "sitemap.xml"])),
            ),
            ("templates/_base.html", ChangeKind::Layout, None),
            ("css/styles.css", ChangeKind::CSS, Some(paths(&[]))),
            ("public/robots.txt", ChangeKind::Public, Some(paths(&[]))),
        ] {
            assert_eq!(rebuild(path, kind), expected, "{path}");
        }
    }

    #[test]
    fn removed_sources_make_their_outputs_stale() {
        let scratch = Scratch::new();
        scratch.write("css/print.css", "");
        let config = scratch.config(OUTPUTS);
        let site = Site::build(&config, BuildMode::Normal).unwrap();

        std::fs::remove_file(scratch.root.join("content/pages/other.typ")).unwrap();
        std::fs::remove_file(scratch.root.join("css/print.css")).unwrap();
        let changes = [
            ("content/pages/other.typ", ChangeKind::Content),
            ("css/print.css", ChangeKind::CSS),
        ];
        let changeset = ChangeSet(
            changes
                .into_iter()
                .map(|(path, kind)| Change {
                    path: PathBuf::from(path),
                    kind,
                })
                .collect(),
        );
        let (next, mut rebuild) = site
            .rebuild(&config, BuildMode::Normal, &changeset)
            .unwrap();

        rebuild.stale.sort();
        assert_eq!(rebuild.stale, paths(&["other/index.html", "print.css"]));
        assert_eq!(next.pages.len(), site.pages.len() - 1);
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

    const EACH: &str = r#"
        statisk.template("tag.html")
            :filter(function(page) return page.dir == "posts" end)
            :each(function(pages)
                local tags, by_tag = {}, {}
                for _, page in ipairs(pages) do
                    for _, tag in ipairs(page.extra.tags or {}) do
                        if not by_tag[tag] then
                            by_tag[tag] = {}
                            table.insert(tags, tag)
                        end
                        table.insert(by_tag[tag], page)
                    end
                end

                local outputs = {}
                for _, tag in ipairs(tags) do
                    table.insert(outputs, {
                        out = "tags/" .. statisk.slug(tag) .. "/index.html",
                        title = "Tagged " .. tag,
                        pages = by_tag[tag],
                        context = { tag = tag },
                    })
                end
                return outputs
            end),
        statisk.template("blog.html")
            :filter(function(page) return page.dir == "posts" end)
            :each(function(pages)
                table.sort(pages, function(a, b) return a.title > b.title end)
                local outputs = {}
                for i = 1, #pages, 2 do
                    local number = (i + 1) // 2
                    table.insert(outputs, {
                        out = number == 1 and "blog/index.html" or ("blog/" .. number .. "/index.html"),
                        pages = { pages[i], pages[i + 1] },
                        context = { number = number },
                    })
                end
                return outputs
            end),
        statisk.template("sitemap.xml")
    "#;

    fn each_site() -> Scratch {
        let scratch = Scratch::new();
        for (name, tags) in [
            ("a", r#"("Rust", "Static Sites")"#),
            ("b", r#"("Rust",)"#),
            ("c", "()"),
        ] {
            scratch.write(
                &format!("content/posts/{name}.typ"),
                &format!(
                    "#metadata((title: \"{}\", extra: (tags: {tags}))) <frontmatter>",
                    name.to_uppercase()
                ),
            );
        }
        scratch.write("templates/posts/[page].html", "{{ content }}");
        scratch.write(
            "templates/tag.html",
            "+++\ntitle = \"Tag\"\n+++\n\
             {{ title }}|{{ tag }}|{{ tag | slug }}|{% for p in pages %}{{ p.title }},{% endfor %}",
        );
        scratch.write(
            "templates/blog.html",
            "+++\ntitle = \"Blog\"\n+++\n\
             {{ title }}|{{ number }}|{% for p in pages %}{{ p.title }},{% endfor %}",
        );
        scratch
    }

    #[test]
    fn each_outputs_follow_the_pages_in_dev() {
        let scratch = each_site();
        let config = scratch.config(EACH);
        let templates = Templates::new(&config.config.templates).unwrap();
        let mut site = Site::build(&config, BuildMode::Normal).unwrap();
        render_site(&config, &templates, BuildMode::Normal, &mut site).unwrap();

        let rebuild = |site: &Site, path: &str, kind: ChangeKind| {
            let (mut next, rebuild) = site
                .rebuild(&config, BuildMode::Normal, &change(path, kind))
                .unwrap();
            render_rebuild(&config, &templates, BuildMode::Normal, &mut next, &rebuild).unwrap();
            let Render::Pages(mut rendered) = rebuild.pages else {
                panic!("rendered everything for {path}");
            };
            rendered.sort();
            (next, rendered, rebuild.stale)
        };
        let exists = |path: &str| config.config.out_dir.join(path).exists();

        scratch.edit("content/posts/c.typ", "tags: ()", "tags: (\"New\",)");
        let (site, rendered, stale) = rebuild(&site, "content/posts/c.typ", ChangeKind::Content);
        assert_eq!(
            rendered,
            paths(&[
                "blog/2/index.html",
                "blog/index.html",
                "c/index.html",
                "sitemap.xml",
                "tags/new/index.html",
                "tags/rust/index.html",
                "tags/static-sites/index.html",
            ])
        );
        assert_eq!(stale, paths(&[]));
        assert!(exists("tags/new/index.html"));

        let (site, rendered, _) = rebuild(&site, "templates/tag.html", ChangeKind::Template);
        assert_eq!(
            rendered,
            paths(&[
                "tags/new/index.html",
                "tags/rust/index.html",
                "tags/static-sites/index.html",
            ])
        );

        scratch.edit("content/posts/c.typ", "tags: (\"New\",)", "tags: ()");
        let (_, _, stale) = rebuild(&site, "content/posts/c.typ", ChangeKind::Content);
        assert_eq!(stale, paths(&["tags/new/index.html"]));
        assert!(!exists("tags/new/index.html"));
    }

    #[test]
    fn each_gets_pages_sorted_by_out_path() {
        let scratch = each_site();
        scratch.write(
            "templates/order.html",
            "+++\ntitle = \"Order\"\n+++\n{% for p in pages %}{{ p.title }},{% endfor %}",
        );
        let outputs = r#"
            statisk.template("order.html")
                :filter(function(page) return page.dir == "posts" end)
                :each(function(pages) return { { out = "order.html", pages = pages } } end)
        "#;
        let config = scratch.config(outputs);
        let templates = Templates::new(&config.config.templates).unwrap();
        let site = Site::build(&config, BuildMode::Normal).unwrap();
        let page = site
            .pages
            .iter()
            .find(|p| p.out_path == Path::new("order.html"))
            .unwrap();
        let pass = RenderPass::new(&config, &templates, BuildMode::Normal, &site).unwrap();
        assert_eq!(page.render(&pass).unwrap().output.trim(), "A,B,C,");
    }

    #[test]
    fn invalid_dates_name_the_field() {
        let scratch = Scratch::new();
        let config = scratch.config(OUTPUTS);
        let failure = || {
            let error = Site::build(&config, BuildMode::Normal).err().unwrap();
            format!("{error:#}")
        };

        scratch.edit(INDEX, "title =", "created = 12\ntitle =");
        let error = failure();
        assert!(
            error.ends_with("index.html: `created` must be a date like 2026-01-05, got 12"),
            "{error}"
        );

        scratch.edit(INDEX, "created = 12\n", "");
        scratch.write(
            "content/pages/dated.typ",
            "#metadata((title: \"Dated\", last_modified: \"January\")) <frontmatter>",
        );
        let error = failure();
        assert!(
            error.ends_with(
                "dated.typ: `last_modified` must be a date like 2026-01-05, got \"January\""
            ),
            "{error}"
        );
    }

    #[test]
    fn each_errors_name_the_template() {
        let scratch = each_site();
        for (each, expected) in [
            (r#"error("boom")"#, "each failed for templates/tag.html"),
            (
                r#"return { { pages = {} } }"#,
                "each must return a list of outputs: deserialize error: missing field `out`",
            ),
            (
                r#"return { { out = "../x.html" } }"#,
                "out path '../x.html' must be a relative path",
            ),
        ] {
            let outputs =
                format!(r#"statisk.template("tag.html"):each(function(pages) {each} end)"#);
            let config = scratch.config(&outputs);
            let error = Site::build(&config, BuildMode::Normal).err().unwrap();
            assert!(format!("{error:#}").contains(expected), "{error:#}");
        }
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
