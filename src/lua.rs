use std::{
    clone::Clone,
    fmt,
    fmt::Formatter,
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result};
use globset::{Glob, GlobMatcher, GlobSet, GlobSetBuilder};
use mlua::{
    AnyUserData, FromLua, IntoLua, Lua, LuaSerdeExt, Table, UserData, Value,
    prelude::{LuaError, LuaFunction, LuaResult, LuaUserDataMethods, LuaValue},
};
use serde::{Deserialize, Serialize};
use url::Url;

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
    pub fn template_outputs(&self) -> impl Iterator<Item = (OutputId, &Output)> {
        self.outputs
            .iter()
            .enumerate()
            .filter(|(_, o)| matches!(o.kind, OutputKind::Template))
            .map(|(i, o)| (OutputId(i), o))
    }

    pub fn output(&self, id: OutputId) -> &Output {
        &self.outputs[id.0]
    }

    pub fn template_output(&self, path: &Path) -> Option<(OutputId, &Output)> {
        self.template_outputs()
            .find(|(_, o)| o.source.is_match(path))
    }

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
            let root = lua.app_data_ref::<PathBuf>().context("no root set")?;
            let site: LuaSiteConfig = table.get("site")?;
            let author: Option<LuaAuthor> = table.get("author")?;
            let config: LuaConfig = table.get("config").unwrap_or_default();

            let outputs: Vec<OutputBuilder> = table.get("outputs")?;
            let outputs = outputs
                .iter()
                .map(|b| b.finalize(&config))
                .collect::<LuaResult<Vec<_>>>()?;

            let config = config.resolve(&root);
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

        Ok(LuaValue::Table(table))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutputId(usize);

#[derive(Debug, Serialize, Deserialize, Clone, Copy)]
pub enum OutputKind {
    Copy,
    Template,
}

#[derive(Clone)]
pub struct Output {
    pub kind: OutputKind,
    pub source: GlobMatcher,
    pub globs: GlobSet,
    pub out: Option<String>,
    pub filter: Option<LuaFunction>,
}

impl fmt::Debug for Output {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("LuaOutput")
            .field("kind", &self.kind)
            .field("source", &self.source.glob().glob())
            .field("globs", &self.globs.len())
            .field("out", &self.out)
            .field("filter_fn", &self.filter.is_some())
            .finish()
    }
}

impl Output {
    pub fn includes(&self, page: impl IntoLua) -> LuaResult<bool> {
        match &self.filter {
            Some(filter) => filter.call(page),
            None => Ok(true),
        }
    }
}

impl UserData for Output {}

#[derive(Clone)]
pub struct OutputBuilder {
    pub kind: OutputKind,
    pub source: String,
    pub globs: Vec<String>,
    pub out: Option<String>,
    pub filter: Option<LuaFunction>,
}

impl OutputBuilder {
    pub fn finalize(&self, config: &LuaConfig) -> LuaResult<Output> {
        let root = match self.kind {
            OutputKind::Copy => None,
            OutputKind::Template => Some(config.templates.as_path()),
        };

        let source = resolve_path(root, &self.source);
        let source = Glob::new(&source).context("invalid glob")?;

        let mut watcher = GlobSetBuilder::new();
        watcher.add(source.clone());
        for watch_glob in &self.globs {
            // watch globs are always relative to the site root, not the kind's base dir
            watcher.add(Glob::new(&resolve_path(None, watch_glob)).context("invalid glob")?);
        }

        if let Some(out) = &self.out {
            let is_relative = Path::new(out)
                .components()
                .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
            if out.is_empty() || !is_relative {
                return Err(LuaError::runtime(format!(
                    "out path '{out}' must be a relative path inside the output directory"
                )));
            }
        }

        Ok(Output {
            kind: self.kind,
            source: source.compile_matcher(),
            globs: watcher.build().context("Failed to build glob set")?,
            out: self.out.clone(),
            filter: self.filter.clone(),
        })
    }

    pub fn new(kind: OutputKind, glob: String) -> Result<Self> {
        Ok(Self {
            kind,
            source: glob,
            globs: Vec::new(),
            out: None,
            filter: None,
        })
    }
}

fn resolve_path(base: Option<&Path>, glob: &str) -> String {
    let glob = glob.strip_prefix("./").unwrap_or(glob);
    let glob = match base {
        Some(base) => base.join(glob).to_string_lossy().to_string(),
        None => glob.to_string(),
    };
    glob.strip_prefix("./").unwrap_or(&glob).to_string()
}

impl FromLua for OutputBuilder {
    fn from_lua(value: LuaValue, _lua: &Lua) -> LuaResult<Self> {
        match &value {
            LuaValue::UserData(ud) => Ok(ud.borrow::<OutputBuilder>()?.clone()),
            _ => Err(LuaError::FromLuaConversionError {
                from: value.type_name(),
                to: "OutputBuilder".to_string(),
                message: Some(
                    "Expected a statisk.copy() or statisk.template() builder".to_string(),
                ),
            }),
        }
    }
}

impl UserData for OutputBuilder {
    fn add_methods<'lua, M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_function("watch", |_lua, (this, glob): (AnyUserData, String)| {
            this.borrow_mut::<Self>()?.globs.push(glob);
            Ok(this)
        });

        methods.add_function("out", |_, (this, pattern): (AnyUserData, String)| {
            this.borrow_mut::<Self>()?.out = Some(pattern);
            Ok(this)
        });

        methods.add_function("filter", |_, (this, filter): (AnyUserData, LuaFunction)| {
            this.borrow_mut::<Self>()?.filter = Some(filter);
            Ok(this)
        });
    }
}

pub fn create_lua_context(root: &Path) -> LuaResult<Lua> {
    let lua = Lua::new();
    let package: Table = lua.globals().get("package")?;
    let loaded: Table = package.get("loaded")?;

    lua.set_app_data(root.to_owned());

    let statisk_table = lua.create_table()?;

    statisk_table.set(
        "copy",
        lua.create_function(|_, glob: String| Ok(OutputBuilder::new(OutputKind::Copy, glob)?))?,
    )?;

    statisk_table.set(
        "template",
        lua.create_function(|_, glob: String| Ok(OutputBuilder::new(OutputKind::Template, glob)?))?,
    )?;

    loaded.set("statisk", statisk_table)?;

    Ok(lua)
}
