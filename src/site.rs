use std::path::{Path, PathBuf};

use ahash::{HashMap, HashSet};
use anyhow::{Result, bail};

use crate::{
    asset::{Asset, PublicFile, is_buildable_css_file, is_js},
    build_mode::BuildMode,
    content::{Content, ContentType},
    lua::{LuaConfig, LuaStatisk},
    templating::{is_page, is_partial},
    utils::{find_files, is_file},
    watcher::{ChangeKind, ChangeSet},
};

pub const LIVERELOAD_JS: &str = include_str!("livereload.js");

pub struct Site {
    pub assets: Vec<Asset>,
    pub pages: Vec<Content>,
    pub public_files: Vec<PublicFile>,
}

impl Site {
    pub fn new() -> Self {
        Self {
            assets: vec![],
            pages: vec![],
            public_files: vec![],
        }
    }

    pub fn build(config: &LuaStatisk, mode: BuildMode) -> Result<Self> {
        let paths = &config.config;
        let mut pages = collect_content(paths)?;
        pages.extend(collect_pages(config)?);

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
        })
    }

    pub fn rebuild(
        &self,
        config: &LuaStatisk,
        mode: BuildMode,
        changeset: &ChangeSet,
    ) -> Result<Site> {
        let paths = &config.config;
        let unique_changes: HashSet<_> = changeset.0.iter().map(|c| c.kind).collect();

        let assets_changed =
            unique_changes.contains(&ChangeKind::JS) || unique_changes.contains(&ChangeKind::CSS);
        let pages_changed = unique_changes.contains(&ChangeKind::Content)
            || unique_changes.contains(&ChangeKind::Template);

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
            let mut pages = collect_content(paths)?;
            pages.extend(collect_pages(config)?);
            pages
        } else {
            self.pages.clone()
        };

        let public_files = if unique_changes.contains(&ChangeKind::Public) {
            collect_public_files(paths)
        } else {
            self.public_files.clone()
        };

        Ok(Self {
            pages,
            assets,
            public_files,
        })
    }
}

fn collect_css(paths: &LuaConfig, mode: BuildMode) -> Result<Vec<Asset>> {
    find_files(&paths.css, is_buildable_css_file)
        .map(|f| Asset::build_css(&f, mode))
        .collect()
}

fn collect_js(paths: &LuaConfig, mode: BuildMode) -> Result<Vec<Asset>> {
    find_files(&paths.js, is_js)
        .map(|f| Asset::build_js(&f, mode))
        .collect()
}

pub fn collect_content(paths: &LuaConfig) -> Result<Vec<Content>> {
    find_files(&paths.content, is_file)
        .filter(|f| !is_partial(f))
        .map(|f| Content::from_path(&f, &paths.content, ContentType::from_ext(&f)?))
        .collect()
}

pub fn collect_pages(config: &LuaStatisk) -> Result<Vec<Content>> {
    let paths = &config.config;
    let mut pages = Vec::new();
    let mut explicit_outs: HashMap<&str, PathBuf> = HashMap::default();

    for file in find_files(&paths.templates, is_file).filter(|f| is_page(f)) {
        let Ok(relative) = file.strip_prefix(&paths.root) else {
            continue;
        };
        let Some(output) = config.template_output(relative) else {
            tracing::debug!("no template output for {relative:?}, skipping");
            continue;
        };

        let mut page = Content::from_path(&file, &paths.templates, ContentType::from_ext(&file)?)?;
        if let Some(out) = &output.out {
            if let Some(previous) = explicit_outs.insert(out, relative.to_path_buf()) {
                bail!("both {previous:?} and {relative:?} would be written to '{out}'");
            }
            page.set_out_path(out);
        }
        pages.push(page);
    }

    Ok(pages)
}

fn collect_public_files(paths: &LuaConfig) -> Vec<PublicFile> {
    find_files(&paths.public, is_file)
        .map(|f| PublicFile {
            path: f,
            prefix: paths.public.display().to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::collect_pages;
    use crate::lua::{LuaStatisk, create_lua_context};

    fn example_config(outputs: &str) -> mlua::Result<LuaStatisk> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("example");
        let lua = create_lua_context(&root)?;
        lua.load(format!(
            r#"
            local statisk = require("statisk")
            return {{
                site = {{ url = "https://www.example.org", title = "Example" }},
                outputs = {{ {outputs} }},
            }}"#
        ))
        .eval()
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

    #[test]
    fn out_must_stay_inside_the_output_directory() {
        assert!(example_config(r#"statisk.template("index.html"):out("../x.html")"#).is_err());
        assert!(example_config(r#"statisk.template("index.html"):out("/tmp/x.html")"#).is_err());
    }
}
