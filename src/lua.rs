use std::{
    clone::Clone,
    fmt,
    fmt::Formatter,
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result};
use globset::{Glob, GlobMatcher, GlobSet, GlobSetBuilder};
use mlua::{
    AnyUserData, FromLua, IntoLua, Lua, LuaSerdeExt, MultiValue, Table, UserData, Value,
    prelude::{LuaError, LuaFunction, LuaResult, LuaUserDataMethods, LuaValue},
};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::{content::PageSummary, highlight, minify, utils::slugify};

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
    pub browsers: Vec<String>,
    pub source_maps: bool,
    pub highlight: HighlightConfig,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct HighlightConfig {
    pub theme: Option<String>,
    pub dark_theme: Option<String>,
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
            browsers: vec!["> .5% and last 5 versions".to_string()],
            source_maps: false,
            highlight: HighlightConfig::default(),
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
            browsers: self.browsers,
            source_maps: self.source_maps,
            highlight: self.highlight,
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
    pub data: serde_json::Value,
    #[serde(skip)]
    pub modules: Vec<PathBuf>,
    #[serde(skip)]
    pub outputs: Vec<Output>,
}

#[derive(Default)]
struct Modules(Vec<PathBuf>);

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

    pub fn copy_outputs(&self) -> impl Iterator<Item = &Output> {
        self.outputs
            .iter()
            .filter(|o| matches!(o.kind, OutputKind::Copy))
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
        lua.load(config).eval().context("failed to load lua config")
    }
}

impl FromLua for LuaStatisk {
    fn from_lua(value: LuaValue, lua: &Lua) -> LuaResult<Self> {
        if let LuaValue::Table(table) = value {
            let root = lua.app_data_ref::<PathBuf>().context("no root set")?;
            let site: LuaSiteConfig = table.get("site")?;
            let author: Option<LuaAuthor> = table.get("author")?;
            let config = match table.get::<LuaValue>("config")? {
                LuaValue::Nil => LuaConfig::default(),
                value => lua
                    .from_value(value)
                    .map_err(|err| LuaError::runtime(format!("could not read config: {err}")))?,
            };
            minify::targets(&config.browsers)?;
            highlight::stylesheet(&config.highlight)?;

            let outputs: Option<Vec<OutputBuilder>> = table.get("outputs")?;
            let outputs = outputs
                .unwrap_or_default()
                .iter()
                .map(|b| b.finalize(&config))
                .collect::<LuaResult<Vec<_>>>()?;

            let data = match table.get::<LuaValue>("data")? {
                LuaValue::Nil => serde_json::Value::Object(serde_json::Map::new()),
                value => lua
                    .from_value(value)
                    .map_err(|err| LuaError::runtime(format!("could not read data: {err}")))?,
            };
            let modules = lua
                .app_data_ref::<Modules>()
                .map(|modules| modules.0.clone())
                .unwrap_or_default();

            let config = config.resolve(&root);
            let config = LuaStatisk {
                site,
                author,
                config,
                data,
                modules,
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
    pub base: PathBuf,
    pub watch_bases: Vec<PathBuf>,
    pub globs: GlobSet,
    pub out: Option<String>,
    pub filter: Option<LuaFunction>,
    pub each: Option<LuaFunction>,
}

#[derive(Debug, Deserialize)]
pub struct Entry {
    pub out: String,
    pub title: Option<String>,
    #[serde(default)]
    pub pages: Vec<EntryPage>,
    #[serde(default)]
    pub context: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct EntryPage {
    pub out_path: PathBuf,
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

    pub fn entries(&self, pages: Vec<&PageSummary>) -> LuaResult<Vec<Entry>> {
        let Some(each) = &self.each else {
            return Ok(Vec::new());
        };

        let entries: LuaValue = each.call(pages)?;
        let entries =
            Vec::<Entry>::deserialize(mlua::serde::Deserializer::new(entries)).map_err(|err| {
                LuaError::runtime(format!("each must return a list of outputs: {err}"))
            })?;
        for entry in &entries {
            validate_out(&entry.out)?;
        }
        Ok(entries)
    }
}

fn validate_out(out: &str) -> LuaResult<()> {
    let is_relative = Path::new(out)
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if out.is_empty() || !is_relative {
        return Err(LuaError::runtime(format!(
            "out path '{out}' must be a relative path inside the output directory"
        )));
    }
    Ok(())
}

impl UserData for Output {}

#[derive(Clone)]
pub struct OutputBuilder {
    pub kind: OutputKind,
    pub source: String,
    pub globs: Vec<String>,
    pub out: Option<String>,
    pub filter: Option<LuaFunction>,
    pub each: Option<LuaFunction>,
}

impl OutputBuilder {
    pub fn finalize(&self, config: &LuaConfig) -> LuaResult<Output> {
        let root = match self.kind {
            OutputKind::Copy => None,
            OutputKind::Template => Some(config.templates.as_path()),
        };

        let resolved = resolve_path(root, &self.source);
        let source = self.compile("source", &resolved)?;

        let mut watcher = GlobSetBuilder::new();
        watcher.add(source.clone());
        let mut watch_bases: Vec<PathBuf> = watch_base(&resolved).into_iter().collect();
        for watch_glob in &self.globs {
            let watch_glob = resolve_path(None, watch_glob);
            watcher.add(self.compile("watch", &watch_glob)?);
            watch_bases.extend(watch_base(&watch_glob));
        }

        if let Some(out) = &self.out {
            validate_out(out)?;
            if self.each.is_some() {
                return Err(LuaError::runtime(format!(
                    "statisk.template(\"{}\") has both :out() and :each(), \
                     set the out path of each output in :each() instead",
                    self.source
                )));
            }
        }
        if self.each.is_some() && matches!(self.kind, OutputKind::Copy) {
            return Err(LuaError::runtime(format!(
                "statisk.copy(\"{}\") cannot use :each(), it is for templates",
                self.source
            )));
        }

        Ok(Output {
            kind: self.kind,
            source: source.compile_matcher(),
            base: glob_base(&resolved),
            watch_bases,
            globs: watcher.build().context("Failed to build glob set")?,
            out: self.out.clone(),
            filter: self.filter.clone(),
            each: self.each.clone(),
        })
    }

    fn compile(&self, role: &str, glob: &str) -> Result<Glob> {
        Glob::new(glob).with_context(|| {
            let function = match self.kind {
                OutputKind::Copy => "copy",
                OutputKind::Template => "template",
            };
            format!(
                "invalid {role} glob in statisk.{function}(\"{}\")",
                self.source
            )
        })
    }

    pub fn new(kind: OutputKind, glob: String) -> Self {
        Self {
            kind,
            source: glob,
            globs: Vec::new(),
            out: None,
            filter: None,
            each: None,
        }
    }
}

fn glob_base(glob: &str) -> PathBuf {
    let mut parts: Vec<&str> = glob.split('/').collect();
    let literal = parts
        .iter()
        .take_while(|part| !part.contains(['*', '?', '[', '{']))
        .count();
    parts.truncate(literal.min(parts.len() - 1));
    parts.iter().collect()
}

fn watch_base(glob: &str) -> Option<PathBuf> {
    let base = glob_base(glob);
    let is_literal = !glob.contains(['*', '?', '[', '{']);
    (!is_literal || base.components().next().is_some()).then_some(base)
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

        methods.add_function("each", |_, (this, each): (AnyUserData, LuaFunction)| {
            this.borrow_mut::<Self>()?.each = Some(each);
            Ok(this)
        });
    }
}

fn track_modules(lua: &Lua, package: &Table, root: &Path) -> LuaResult<()> {
    let root = root.to_string_lossy();
    let path: String = package.get("path")?;
    package.set("path", format!("{root}/?.lua;{root}/?/init.lua;{path}"))?;

    let searchers: Table = package.get("searchers")?;
    let search: LuaFunction = searchers.get(2)?;
    let tracked = lua.create_function(move |lua, name: LuaValue| {
        let found: MultiValue = search.call(name)?;
        if let Some(LuaValue::String(path)) = found.get(1)
            && let Some(mut modules) = lua.app_data_mut::<Modules>()
        {
            modules.0.push(PathBuf::from(path.to_string_lossy()));
        }
        Ok(found)
    })?;
    searchers.set(2, tracked)
}

pub fn create_lua_context(root: &Path) -> LuaResult<Lua> {
    let lua = Lua::new();
    let package: Table = lua.globals().get("package")?;
    let loaded: Table = package.get("loaded")?;

    lua.set_app_data(root.to_owned());
    lua.set_app_data(Modules::default());
    track_modules(&lua, &package, root)?;

    let statisk_table = lua.create_table()?;

    statisk_table.set(
        "copy",
        lua.create_function(|_, glob: String| Ok(OutputBuilder::new(OutputKind::Copy, glob)))?,
    )?;

    statisk_table.set(
        "template",
        lua.create_function(|_, glob: String| Ok(OutputBuilder::new(OutputKind::Template, glob)))?,
    )?;

    statisk_table.set(
        "slug",
        lua.create_function(|_, input: String| Ok(slugify(&input)))?,
    )?;

    loaded.set("statisk", statisk_table)?;

    Ok(lua)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{LuaStatisk, create_lua_context};

    fn load(body: &str) -> mlua::Result<LuaStatisk> {
        let lua = create_lua_context(Path::new("/site"))?;
        lua.load(format!(
            r#"
            local statisk = require("statisk")
            return {{
                site = {{ url = "https://www.example.org", title = "Example" }},
                {body}
            }}"#
        ))
        .eval()
    }

    #[test]
    fn directories_default_and_resolve_against_the_root() {
        let config = load(r#"config = { out_dir = "build" }"#).unwrap().config;
        assert_eq!(config.root, Path::new("/site"));
        assert_eq!(config.out_dir, Path::new("/site/build"));
        assert_eq!(config.templates, Path::new("/site/templates/"));
        assert_eq!(config.content, Path::new("/site/content/"));
    }

    #[test]
    fn browsers_and_source_maps_have_defaults() {
        let config = load("").unwrap().config;
        assert_eq!(config.browsers, ["> .5% and last 5 versions"]);
        assert!(!config.source_maps);

        let config =
            load(r#"config = { browsers = { "defaults", "firefox esr" }, source_maps = true }"#)
                .unwrap()
                .config;
        assert_eq!(config.browsers, ["defaults", "firefox esr"]);
        assert!(config.source_maps);
    }

    #[test]
    fn invalid_config_is_an_error() {
        for (config, expected) in [
            (r#"browsers = { "netscape 99" }"#, "invalid browsers"),
            (r#"browsers = "defaults""#, "could not read config"),
            (r#"source_maps = "yes""#, "could not read config"),
            (
                r#"highlight = { theme = "nope" }"#,
                "unknown highlight theme nope",
            ),
            (
                r#"highlight = { dark_theme = "github_dark" }"#,
                "highlight.dark_theme needs highlight.theme",
            ),
        ] {
            let error = load(&format!("config = {{ {config} }}")).unwrap_err();
            let message = format!("{:#}", anyhow::Error::from(error));
            assert!(message.contains(expected), "{message}");
        }
    }

    #[test]
    fn data_defaults_to_empty_and_rejects_functions() {
        let config = load("").unwrap();
        assert_eq!(config.data, serde_json::json!({}));
        assert!(config.modules.is_empty());

        let config = load(r#"data = { links = { "a", "b" }, nested = { n = 1 } }"#).unwrap();
        assert_eq!(
            config.data,
            serde_json::json!({ "links": ["a", "b"], "nested": { "n": 1 } })
        );

        let error = load("data = { f = function() end }").err().unwrap();
        assert!(error.to_string().contains("could not read data"), "{error}");
    }

    #[test]
    fn slugs_are_lowercase_words_joined_by_dashes() {
        let lua = create_lua_context(Path::new("/site")).unwrap();
        for (input, expected) in [
            ("Static Sites", "static-sites"),
            ("  Hello, World!  ", "hello-world"),
            ("Blåbærsyltetøy", "blåbærsyltetøy"),
            ("C++", "c"),
            ("", ""),
        ] {
            let slug: String = lua
                .load(format!(r#"return require("statisk").slug("{input}")"#))
                .eval()
                .unwrap();
            assert_eq!(slug, expected, "{input}");
        }
    }

    #[test]
    fn outputs_are_optional() {
        assert_eq!(load("").unwrap().outputs.len(), 0);
    }

    #[test]
    fn sources_resolve_against_their_base_directory() {
        for (body, source) in [
            (
                r#"outputs = { statisk.template("./sitemap.xml") }"#,
                "templates/sitemap.xml",
            ),
            (
                r#"config = { templates = "./views" }, outputs = { statisk.template("index.html") }"#,
                "views/index.html",
            ),
            (r#"outputs = { statisk.copy("./public/**") }"#, "public/**"),
        ] {
            let config = load(body).unwrap();
            assert_eq!(config.outputs[0].source.glob().glob(), source);
        }
    }

    #[test]
    fn watch_globs_resolve_against_the_root() {
        let config = load(
            r#"outputs = {
                statisk.template("index.html"):watch("content/pages/*.typ"):watch("./data/*.json"),
            }"#,
        )
        .unwrap();
        let watch = &config.outputs[0].globs;
        assert_eq!(watch.len(), 3);
        assert!(watch.is_match("templates/index.html"));
        assert!(watch.is_match("content/pages/about.typ"));
        assert!(watch.is_match("data/posts.json"));
        assert!(!watch.is_match("templates/content/pages/about.typ"));
    }

    #[test]
    fn chained_and_unchained_builders_are_the_same_output() {
        let config = load(
            r#"outputs = (function()
                local output = statisk.template("index.html")
                output:watch("a/*")
                output:watch("b/*")
                return { output }
            end)()"#,
        )
        .unwrap();
        assert_eq!(config.outputs.len(), 1);
        assert_eq!(config.outputs[0].globs.len(), 3);
    }

    #[test]
    fn invalid_outputs_say_what_is_wrong() {
        for (outputs, expected) in [
            (
                r#"statisk.template("index.html"):watch("data/[abc")"#,
                r#"invalid watch glob in statisk.template("index.html")"#,
            ),
            (
                r#"statisk.copy("public/{a")"#,
                r#"invalid source glob in statisk.copy("public/{a")"#,
            ),
            (
                r#""public/**""#,
                "Expected a statisk.copy() or statisk.template() builder",
            ),
            (
                r#"statisk.template("index.html"):out("../x.html")"#,
                "out path '../x.html' must be a relative path inside the output directory",
            ),
            (
                r#"statisk.template("index.html"):out("/tmp/x.html")"#,
                "out path '/tmp/x.html' must be a relative path inside the output directory",
            ),
            (
                r#"statisk.template("tag.html"):out("tag.html"):each(function() end)"#,
                r#"statisk.template("tag.html") has both :out() and :each()"#,
            ),
            (
                r#"statisk.copy("public/**"):each(function() end)"#,
                r#"statisk.copy("public/**") cannot use :each()"#,
            ),
        ] {
            let error = load(&format!("outputs = {{ {outputs} }}")).unwrap_err();
            let message = format!("{:#}", anyhow::Error::from(error));
            assert!(message.contains(expected), "{message}");
        }
    }
}
