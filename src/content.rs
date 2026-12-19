use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use jiff::civil::Date;
use minijinja::{context, value::Value};
use mlua::{IntoLua, Lua, LuaSerdeExt, serde::SerializeOptions};
use serde::Serialize;
use url::Url;

use crate::{
    BuildMode,
    frontmatter::Frontmatter,
    lua::{LuaStatisk, OutputId},
    site::Site,
    templating::{TemplatePath, Templates, create_base_context},
    typst::{render_typst, typst_frontmatter},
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
            None => bail!("No extension for content type"),
            Some(kind) => match kind.to_string_lossy().to_string().as_ref() {
                "xml" | "xsl" => Ok(ContentType::XML),
                "html" => Ok(ContentType::HTML),
                "typ" => Ok(ContentType::Typst),
                _ => Ok(ContentType::Unknown),
            },
        }
    }
}

#[derive(Debug, Clone)]
pub struct Content {
    pub source: PathBuf,
    pub out_path: PathBuf,
    pub dir: Option<String>,
    pub url: String,
    pub frontmatter: Frontmatter,
    pub content: String,
    pub kind: ContentType,
    pub output: Option<OutputId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageSummary {
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub slug: Option<String>,
    pub last_modified: Option<Date>,
    pub created: Option<Date>,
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
            url: self.url.clone(),
            canonical_url: config.site.url.join(&self.url)?,
            out_path: self.out_path.to_string_lossy().to_string(),
            dir: self.dir.clone(),
            kind: self.kind,
        })
    }

    fn visible_pages(&self, site: &Site, config: &LuaStatisk) -> Result<Vec<PageSummary>> {
        let output = self.output.map(|id| config.output(id));
        let mut pages = Vec::new();
        for page in &site.pages {
            let summary = page.summary(config)?;
            let included = match output {
                Some(output) => output
                    .includes(&summary)
                    .map_err(|err| anyhow!("filter failed for {:?}: {err}", self.source))?,
                None => true,
            };
            if included {
                pages.push(summary);
            }
        }

        Ok(pages)
    }

    pub fn from_path(path: &Path, root: &Path, kind: ContentType) -> Result<Self> {
        let file = std::fs::read_to_string(path)?;
        let stem = path.file_stem().unwrap().to_string_lossy();
        let stem = stem.as_ref();

        let (frontmatter, content): (Frontmatter, String) = match kind {
            ContentType::Typst => {
                let value = typst_frontmatter(&file, path)?;
                let json = serde_json::to_value(value)?;
                let fm: Frontmatter = serde_json::from_value(json)?;
                (fm, file.clone())
            }
            _ => {
                let (frontmatter, content) = split_frontmatter(&file);
                let frontmatter = match (kind, frontmatter) {
                    (ContentType::XML, None) => Frontmatter::empty(),
                    (_, Some(fm)) => Frontmatter::deserialize(&fm)?,
                    _ => bail!("Missing frontmatter in content"),
                };
                (frontmatter, content)
            }
        };

        let dir = unprefixed_parent(path, root);
        let out_path = out_path(kind, path, dir.as_ref(), stem, &frontmatter);

        let url = frontmatter.url(
            &out_path
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
        );

        Ok(Content {
            source: path.to_path_buf(),
            url,
            kind,
            out_path,
            dir,
            content,
            frontmatter,
            output: None,
        })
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

    pub fn render(
        &self,
        mode: BuildMode,
        templates: &Templates,
        site: &Site,
        config: &LuaStatisk,
    ) -> Result<String> {
        match self.kind {
            ContentType::HTML | ContentType::XML => {
                self.render_template(mode, templates, site, config)
            }
            ContentType::Typst => self.render_content(mode, templates, site, config),
            ContentType::Unknown => bail!("Cannot render unknown files"),
        }
    }

    pub fn _filename(&self) -> String {
        self.source.file_name().map_or_else(
            || panic!("No filename found"),
            |name| name.to_string_lossy().to_string(),
        )
    }

    pub fn _is_public_page(&self) -> bool {
        matches!(self.kind, ContentType::Typst | ContentType::HTML) && !self._is_special_page()
    }

    pub fn context(&self, config: &LuaStatisk) -> Result<Value> {
        let content = match self.kind {
            ContentType::Typst => render_typst(&self.content, &self.source),
            _ => Ok(self.content.clone()),
        }?;
        let frontmatter_context = self.frontmatter.to_context();

        Ok(context! {
            ..frontmatter_context,
            ..context! {
                content => content,
                canonical_url => config.site.url.join(&self.url)?,
            }
        })
    }

    fn _is_special_page(&self) -> bool {
        self.out_path.as_os_str() == "404.html" || self.out_path.as_os_str() == "500.html"
    }

    fn layout(&self) -> TemplatePath {
        match &self.frontmatter.layout {
            Some(layout) => TemplatePath(None, layout.to_string()),
            None => TemplatePath(self.dir.clone(), "page".to_string()),
        }
    }

    fn render_content(
        &self,
        mode: BuildMode,
        templates: &Templates,
        site: &Site,
        config: &LuaStatisk,
    ) -> Result<String> {
        let pages = self.visible_pages(site, config)?;
        let base_context = create_base_context(mode, config, site, &pages);
        let context = self.context(config)?;
        let context = context! { ..base_context, ..context };
        templates.render_template(&self.layout(), context)
    }

    fn render_template(
        &self,
        mode: BuildMode,
        templates: &Templates,
        site: &Site,
        config: &LuaStatisk,
    ) -> Result<String> {
        let pages = self.visible_pages(site, config)?;
        let base_context = create_base_context(mode, config, site, &pages);
        let context = self.context(config)?;
        let context = context! { ..base_context, ..context };
        let env = templates.environment.acquire_env()?;
        let template = env.template_from_str(&self.content)?;
        template.render(context).context("Could not render")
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
