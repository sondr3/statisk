use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

use anyhow::{Result, anyhow, bail};
use jiff::civil::Date;
use minijinja::{
    context,
    value::{Serde, Value},
};
use mlua::{IntoLua, Lua, LuaSerdeExt, serde::SerializeOptions};
use serde::Serialize;
use url::Url;

use crate::{
    frontmatter::{Extra, Frontmatter},
    lua::{Entry, LuaStatisk, OutputId},
    render::RenderPass,
    templating::{TemplatePath, TrackedPages},
    typst::{TypstInputs, compile_typst},
    utils::{split_frontmatter, unprefixed_parent},
};

#[allow(clippy::upper_case_acronyms)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub enum ContentType {
    HTML,
    XML,
    Typst,
    Unknown,
}

impl ContentType {
    pub fn from_ext(path: &Path) -> Result<Self> {
        match path.extension() {
            None => bail!("no file extension to tell the content type from"),
            Some(kind) => match kind.to_string_lossy().to_string().as_ref() {
                "xml" | "xsl" => Ok(ContentType::XML),
                "html" => Ok(ContentType::HTML),
                "typ" => Ok(ContentType::Typst),
                _ => Ok(ContentType::Unknown),
            },
        }
    }
}

pub struct Rendered {
    pub output: String,
    pub uses_pages: bool,
}

#[derive(Debug, Clone)]
pub struct Content {
    pub source: PathBuf,
    pub out_path: PathBuf,
    pub dir: Option<String>,
    pub url: String,
    pub frontmatter: Frontmatter,
    pub body: String,
    pub kind: ContentType,
    pub output: Option<OutputId>,
    pub generated: Option<Generated>,
}

#[derive(Debug, Clone)]
pub struct Generated {
    pub pages: Vec<PathBuf>,
    pub context: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageSummary {
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub slug: Option<String>,
    pub last_modified: Option<Date>,
    pub created: Option<Date>,
    pub draft: bool,
    pub extra: Extra,
    pub url: String,
    pub canonical_url: Url,
    pub out_path: String,
    pub dir: Option<String>,
    pub kind: ContentType,
}

impl IntoLua for &PageSummary {
    fn into_lua(self, lua: &Lua) -> mlua::Result<mlua::Value> {
        let options = SerializeOptions::new()
            .serialize_none_to_null(false)
            .serialize_unit_to_null(false);
        lua.to_value_with(self, options)
    }
}

impl Content {
    pub fn summary(&self, config: &LuaStatisk) -> Result<PageSummary> {
        Ok(PageSummary {
            title: self.frontmatter.title.clone(),
            subtitle: self.frontmatter.subtitle.clone(),
            description: self.frontmatter.description.clone(),
            slug: self.frontmatter.slug.clone(),
            last_modified: self.frontmatter.last_modified,
            created: self.frontmatter.created,
            draft: self.frontmatter.draft,
            extra: self.frontmatter.extra.clone(),
            url: self.url.clone(),
            canonical_url: config.site.url.join(&self.url)?,
            out_path: self.out_path.to_string_lossy().to_string(),
            dir: self.dir.clone(),
            kind: self.kind,
        })
    }

    pub fn from_path(path: &Path, root: &Path, inputs: &TypstInputs) -> Result<Self> {
        Self::load(path, root, inputs)
            .map_err(|err| anyhow!("failed to load {}: {err:#}", path.display()))
    }

    fn load(path: &Path, root: &Path, inputs: &TypstInputs) -> Result<Self> {
        let kind = ContentType::from_ext(path)?;
        let file = std::fs::read_to_string(path)?;
        let stem = path.file_stem().unwrap().to_string_lossy();
        let stem = stem.as_ref();

        let (frontmatter, body): (Frontmatter, String) = if kind == ContentType::Typst {
            let page = compile_typst(&file, path, root, inputs)?;
            let json = serde_json::to_value(page.frontmatter)?;
            let fm = Frontmatter::from_json(json)?;
            (fm, page.html)
        } else {
            let (frontmatter, body) = split_frontmatter(&file);
            let frontmatter = match (kind, frontmatter) {
                (ContentType::XML, None) => Frontmatter::empty(),
                (_, Some(fm)) => Frontmatter::deserialize(&fm)?,
                _ => bail!("missing frontmatter, expected a +++ block at the top"),
            };
            (frontmatter, body)
        };

        let dir = unprefixed_parent(path, root);
        let out_path = out_path(kind, path, dir.as_ref(), stem, &frontmatter);

        let url = frontmatter.url(
            &out_path
                .parent()
                .map_or_default(|p| p.to_string_lossy().to_string()),
        );

        Ok(Content {
            source: path.to_path_buf(),
            url,
            kind,
            out_path,
            dir,
            body,
            frontmatter,
            output: None,
            generated: None,
        })
    }

    pub fn generate(&self, entry: Entry) -> Self {
        let mut page = self.clone();
        page.set_out_path(&entry.out);
        if let Some(title) = entry.title {
            page.frontmatter.title = title;
        }
        page.generated = Some(Generated {
            pages: entry.pages.into_iter().map(|p| p.out_path).collect(),
            context: entry.context,
        });
        page
    }

    /// Override the computed output path, e.g. from an output's `:out()`.
    pub fn set_out_path(&mut self, out: &str) {
        let out_path = PathBuf::from(out);
        self.url = if out_path.file_name().is_some_and(|f| f == "index.html") {
            let parent = out_path.parent().unwrap_or(Path::new(""));
            format!("{}/", parent.to_string_lossy())
        } else {
            out.to_string()
        };
        self.out_path = out_path;
    }

    pub fn render(&self, pass: &RenderPass) -> Result<Rendered> {
        if self.kind == ContentType::Unknown {
            bail!("Cannot render unknown files");
        }

        let (pages, used) = TrackedPages::wrap(pass.visible_pages(self)?);
        let context = context! { ..pass.base.clone(), ..self.context(pass.config)? };
        let context = context! { pages => pages, ..context };
        let context = match &self.generated {
            Some(generated) => context! { ..context, ..Value::from(Serde(&generated.context)) },
            None => context,
        };

        let output = if self.kind == ContentType::Typst {
            pass.templates.render_template(&self.layout(), context)?
        } else {
            let name = self
                .source
                .strip_prefix(&pass.config.config.templates)
                .unwrap_or(&self.source)
                .to_string_lossy();
            pass.templates.render_named(&name, &self.body, context)?
        };

        Ok(Rendered {
            output,
            uses_pages: used.load(Ordering::Relaxed),
        })
    }

    pub fn context(&self, config: &LuaStatisk) -> Result<Value> {
        let content = self.body.clone();
        let frontmatter_context = self.frontmatter.to_context();

        Ok(context! {
            ..frontmatter_context,
            ..context! {
                content => Value::from_safe_string(content),
                canonical_url => Serde(config.site.url.join(&self.url)?),
            }
        })
    }

    fn layout(&self) -> TemplatePath {
        match &self.frontmatter.layout {
            Some(layout) => TemplatePath(None, layout.clone()),
            None => TemplatePath(self.dir.clone(), "page".to_string()),
        }
    }
}

fn out_path(
    kind: ContentType,
    path: &Path,
    dir: Option<&String>,
    stem: &str,
    frontmatter: &Frontmatter,
) -> PathBuf {
    match kind {
        ContentType::XML => PathBuf::from(path.file_name().unwrap_or_default()),
        ContentType::HTML | ContentType::Unknown => {
            // First check if this is a special page (like 404.html)
            if let Some(filename) = path.file_name().and_then(|f| f.to_str())
                && (filename == "404.html" || filename == "500.html")
            {
                return PathBuf::from(filename);
            }

            // Then handle regular pages
            match (dir, &frontmatter.slug) {
                (None, None) => PathBuf::from("index.html"),
                (None, Some(slug)) => [slug, "index.html"].into_iter().collect(),
                (Some(dir), Some(slug)) => [dir, slug, "index.html"].into_iter().collect(),
                (Some(dir), None) => [dir, "index.html"].into_iter().collect(),
            }
        }
        ContentType::Typst => match &frontmatter.slug {
            Some(slug) => [slug, "index.html"].into_iter().collect(),
            None => [stem, "index.html"].into_iter().collect(),
        },
    }
}
