use std::path::Path;

use anyhow::Result;

use crate::{
    asset::{Asset, PublicFile, is_buildable_css_file, is_js},
    build_mode::BuildMode,
    content::{Content, ContentType},
    statisk_config::SitePaths,
    templating::{is_page, is_partial},
    utils::{find_files, is_file},
};

pub struct Site {
    pub assets: Vec<Asset>,
    pub pages: Vec<Content>,
    pub public_files: Vec<PublicFile>,
}

impl Site {
    pub fn build(paths: &SitePaths, mode: BuildMode) -> Result<Self> {
        let mut pages = collect_content(paths)?;
        pages.extend(collect_pages(paths)?);

        let mut assets = collect_css(paths, mode)?;
        assets.extend(collect_js(paths, mode)?);

        if mode.normal() {
            assets.push(Asset {
                source_name: "livereload.js".to_string(),
                build_path: paths.out.join(Path::new("livereload.js")),
                content: crate::context::LIVERELOAD_JS.to_string(),
            });
        }

        let public_files = collect_public_files(paths);

        Ok(Self {
            pages,
            assets,
            public_files,
        })
    }
}

fn collect_css(paths: &SitePaths, mode: BuildMode) -> Result<Vec<Asset>> {
    find_files(&paths.css, is_buildable_css_file)
        .map(|f| Asset::build_css(&f, mode))
        .collect()
}

fn collect_js(paths: &SitePaths, mode: BuildMode) -> Result<Vec<Asset>> {
    find_files(&paths.js, is_js)
        .map(|f| Asset::build_js(&f, mode))
        .collect()
}

pub fn collect_content(paths: &SitePaths) -> Result<Vec<Content>> {
    find_files(&paths.content, is_file)
        .filter(|f| !is_partial(f))
        .map(|f| Content::from_path(&f, &paths.content, ContentType::from_ext(&f)?))
        .collect()
}

pub fn collect_pages(paths: &SitePaths) -> Result<Vec<Content>> {
    find_files(&paths.templates, is_file)
        .filter(|f| is_page(f))
        .map(|f| Content::from_path(&f, &paths.templates, ContentType::from_ext(&f)?))
        .collect()
}

fn collect_public_files(paths: &SitePaths) -> Vec<PublicFile> {
    find_files(&paths.public, is_file)
        .map(|f| PublicFile {
            path: f,
            prefix: paths.public.display().to_string(),
        })
        .collect()
}
