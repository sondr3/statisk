use std::{
    fs::read_to_string,
    path::{Path, PathBuf},
};

use ahash::AHashMap;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use tracing::debug;
use url::Url;

use crate::build_mode::BuildMode;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct StatiskConfig {
    pub site: SiteConfig,
    pub author: Option<Author>,
    #[serde(default)]
    pub paths: SitePaths,
    #[serde(default)]
    pub extra: AHashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SiteConfig {
    pub url: Url,
    pub title: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SitePaths {
    #[serde(skip)]
    pub root: PathBuf,
    pub out: PathBuf,
    pub templates: PathBuf,
    pub public: PathBuf,
    pub css: PathBuf,
    pub js: PathBuf,
    pub content: PathBuf,
}

impl Default for SitePaths {
    fn default() -> Self {
        Self {
            root: PathBuf::from("./"),
            out: PathBuf::from("_dist/"),
            templates: PathBuf::from("templates/"),
            public: PathBuf::from("public/"),
            css: PathBuf::from("css/"),
            js: PathBuf::from("js/"),
            content: PathBuf::from("content/"),
        }
    }
}

impl SitePaths {
    fn resolve(self, root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            out: root.join(self.out),
            templates: root.join(self.templates),
            public: root.join(self.public),
            css: root.join(self.css),
            js: root.join(self.js),
            content: root.join(self.content),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Author {
    pub name: String,
    pub description: Option<String>,
    pub contact: Option<String>,
}

impl StatiskConfig {
    pub fn from_path(root: &Path, mode: BuildMode) -> Result<StatiskConfig> {
        let config = root.join("statisk.kdl");
        let content = read_to_string(config)?;
        let mut config: StatiskConfig = kdl::de::from_str(&content)?;
        config.paths = config.paths.resolve(root);
        if mode.normal() {
            config.site.url = Url::parse("http://localhost:3000")?;
        }

        debug!("{:#?}", &config);

        Ok(config)
    }
}
