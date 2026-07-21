use std::{
    clone::Clone,
    fmt,
    fmt::Formatter,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use anyhow::{Context, Result};
use globset::{Glob, GlobMatcher, GlobSet, GlobSetBuilder};
use mlua::{
    FromLua, IntoLua, Lua, LuaSerdeExt, RegistryKey, Table, UserData, Value,
    prelude::{LuaError, LuaResult, LuaUserDataMethods, LuaValue},
};
use serde::{Deserialize, Serialize};
use url::Url;

pub static ROOT_KEY: OnceLock<RegistryKey> = OnceLock::new();

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LuaSiteConfig {
    pub url: Url,
    pub title: String,
    pub description: Option<String>,
}

impl FromLua for LuaSiteConfig {
    fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
        lua.from_value(value)
    }
}

impl IntoLua for LuaSiteConfig {
    fn into_lua(self, lua: &Lua) -> LuaResult<Value> {
        lua.to_value(&self)
    }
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

impl FromLua for LuaConfig {
    fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
        lua.from_value(value)
    }
}

impl IntoLua for LuaConfig {
    fn into_lua(self, lua: &Lua) -> LuaResult<Value> {
        lua.to_value(&self)
    }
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

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LuaStatisk {
    pub site: LuaSiteConfig,
    pub author: Option<LuaAuthor>,
    #[serde(default)]
    pub config: LuaConfig,
    #[serde(skip)]
    pub outputs: Vec<Output>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LuaAuthor {
    pub name: String,
    pub description: Option<String>,
    pub contact: Option<String>,
}

impl FromLua for LuaAuthor {
    fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
        lua.from_value(value)
    }
}

impl IntoLua for LuaAuthor {
    fn into_lua(self, lua: &Lua) -> LuaResult<Value> {
        lua.to_value(&self)
    }
}

impl LuaStatisk {
    pub fn load(lua: &Lua, root: &Path) -> Result<Self> {
        let config = root.join("statisk.lua");
        let mut config: LuaStatisk = lua
            .load(config)
            .eval()
            .context("failed to load lua config")?;
        config.config = config.config.resolve(root);
        Ok(config)
    }
}

impl FromLua for LuaStatisk {
    fn from_lua(value: LuaValue, lua: &Lua) -> LuaResult<Self> {
        if let LuaValue::Table(table) = value {
            let root: PathBuf = lua.registry_value(ROOT_KEY.get().unwrap())?;
            let site: LuaSiteConfig = table.get("site")?;
            let author: Option<LuaAuthor> = table.get("author")?;
            let config: LuaConfig = table.get("config").unwrap_or_default();
            let config = config.resolve(&root);

            let outputs: Vec<Output> = table.get("outputs")?;

            let config = LuaStatisk {
                site,
                author,
                config,
                outputs,
            };
            Ok(config)
        } else {
            Err(LuaError::runtime("Statisk was not a config"))
        }
    }
}

impl IntoLua for LuaStatisk {
    fn into_lua(self, lua: &Lua) -> LuaResult<LuaValue> {
        let table = lua.create_table()?;
        table.set("site", self.site)?;
        table.set("author", self.author)?;
        table.set("config", self.config)?;
        table.set("outputs", self.outputs)?;

        Ok(LuaValue::Table(table))
    }
}

#[derive(Clone)]
pub struct Output {
    glob: GlobMatcher,
    watch: GlobSet,
    out: Option<String>,
}

impl fmt::Debug for Output {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("LuaOutput")
            // .field("kind", &self.kind)
            .field("glob", &self.glob.glob().glob())
            .field("watch_set", &self.watch.len())
            .field("out_pattern", &self.out)
            // .field("filter_fn", &self.filter_fn.is_some())
            .finish()
    }
}

impl Default for Output {
    fn default() -> Self {
        Self {
            glob: Glob::new("*").unwrap().compile_matcher(),
            watch: GlobSet::empty(),
            out: None,
        }
    }
}

impl UserData for Output {}

impl FromLua for Output {
    fn from_lua(value: LuaValue, _lua: &Lua) -> LuaResult<Self> {
        match &value {
            LuaValue::UserData(ud) => {
                if let Ok(builder) = ud.borrow::<OutputBuilder>() {
                    dbg!(builder.clone().build())
                } else if let Ok(output) = ud.borrow::<Output>() {
                    dbg!(Ok(output.clone()))
                } else {
                    Err(LuaError::FromLuaConversionError {
                        from: "UserData",
                        to: "LuaOutput".to_string(),
                        message: Some(
                            "UserData is not a LuaOutputBuilder or LuaOutput".to_string(),
                        ),
                    })
                }
            }
            _ => Err(LuaError::FromLuaConversionError {
                from: value.type_name(),
                to: "LuaOutput".to_string(),
                message: Some(
                    "Expected a statisk.file() or statisk.template() builder".to_string(),
                ),
            }),
        }
    }
}

#[derive(Clone)]
pub struct OutputBuilder {
    pub glob: Glob,
    pub watch: GlobSetBuilder,
    pub out: Option<String>,
}

impl OutputBuilder {
    pub fn build(mut self) -> LuaResult<Output> {
        self.watch.add(self.glob.clone());
        Ok(Output {
            glob: self.glob.compile_matcher(),
            watch: self.watch.build().context("Failed to build glob set")?,
            out: self.out,
        })
    }

    pub fn new(glob: Glob) -> Result<Self> {
        Ok(Self {
            glob,
            watch: GlobSetBuilder::new(),
            out: None,
        })
    }
}

impl UserData for OutputBuilder {
    fn add_methods<'lua, M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut("watch", |_lua, this, glob: String| {
            let glob = Glob::new(&glob).context("invalid glob pattern")?;
            this.watch.add(glob);
            Ok(this.clone())
        });

        methods.add_method_mut("out", |_, this, pattern: String| {
            this.out = Some(pattern);
            Ok(this.clone())
        });
    }
}

pub fn create_lua_context(root: &Path) -> LuaResult<Lua> {
    let lua = Lua::new();
    let package: Table = lua.globals().get("package")?;
    let loaded: Table = package.get("loaded")?;

    let root_key = lua.create_registry_value(root)?;
    ROOT_KEY.set(root_key).expect("Failed to set ROOT_KEY");

    let statisk_table = lua.create_table()?;

    statisk_table.set(
        "copy",
        lua.create_function(|_, glob: String| {
            let glob = Glob::new(&glob).context("invalid regex")?;
            Ok(OutputBuilder::new(glob)?)
        })?,
    )?;

    loaded.set("statisk", statisk_table)?;

    Ok(lua)
}
