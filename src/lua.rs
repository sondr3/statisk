use std::{
    clone::Clone,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use mlua::{Lua, LuaSerdeExt, Table, Value, prelude::LuaResult};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Deserialize, Serialize)]
pub struct LuaSiteConfig {
    pub url: Url,
    pub title: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct LuaConfig {
    #[serde(skip)]
    pub root: PathBuf,
    pub out_dir: PathBuf,
    pub templates: PathBuf,
    pub public: PathBuf,
    pub css: PathBuf,
    pub js: PathBuf,
    pub content: PathBuf,
}

impl Default for LuaConfig {
    fn default() -> Self {
        Self {
            root: PathBuf::from("./"),
            out_dir: PathBuf::from("_dist/"),
            templates: PathBuf::from("templates/"),
            public: PathBuf::from("public/"),
            css: PathBuf::from("css/"),
            js: PathBuf::from("js/"),
            content: PathBuf::from("content/"),
        }
    }
}

impl LuaConfig {
    fn resolve(self, root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            out_dir: root.join(self.out_dir),
            templates: root.join(self.templates),
            public: root.join(self.public),
            css: root.join(self.css),
            js: root.join(self.js),
            content: root.join(self.content),
        }
    }

    pub fn is_reloadable(&self, p: &Path) -> bool {
        (p.starts_with(&self.content) && p.extension().is_some_and(|p| p == "typ"))
            || (p.starts_with(&self.templates) && p.extension().is_some_and(|p| p == "html"))
            || (p.starts_with(&self.css) && p.extension().is_some_and(|p| p == "css"))
            || (p.starts_with(&self.js)
                && p.extension()
                    .is_some_and(|p| p.eq("js") || p.eq("cjs") || p.eq("mjs")))
            || p.starts_with(&self.public)
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct LuaStatisk {
    pub site: LuaSiteConfig,
    pub author: Option<LuaAuthor>,
    #[serde(default)]
    pub config: LuaConfig,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LuaAuthor {
    pub name: String,
    pub description: Option<String>,
    pub contact: Option<String>,
}

impl LuaStatisk {
    pub fn load(lua: &Lua, root: &Path) -> Result<Self> {
        let config = root.join("statisk.lua");
        let value: Value = lua
            .load(config)
            .eval()
            .context("failed to load lua config")?;
        let mut config: LuaStatisk = lua
            .from_value(value)
            .context("invalid statisk.lua config")?;
        config.config = config.config.resolve(root);
        Ok(config)
    }
}

pub fn create_lua_context(_root: &Path) -> LuaResult<Lua> {
    let lua = Lua::new();
    let package: Table = lua.globals().get("package")?;
    let loaded: Table = package.get("loaded")?;

    let statisk_table = lua.create_table()?;
    loaded.set("statisk", statisk_table)?;

    Ok(lua)
}
