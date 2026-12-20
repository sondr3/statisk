use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::Arc,
};

use ahash::{HashMap, HashSet};
use anyhow::{Context, Result, anyhow};
use minijinja::{Value, context, value::Serde};

use crate::{
    asset::{Asset, PublicFile},
    build_mode::BuildMode,
    content::{Content, ContentType, PageSummary, Rendered},
    lua::{LuaStatisk, OutputId},
    minify::{self},
    site::{Rebuild, Render, Site},
    templating::{Templates, create_base_context},
    utils::{copy_file, write_file},
};

pub struct RenderPass<'a> {
    pub config: &'a LuaStatisk,
    pub templates: &'a Templates,
    pub mode: BuildMode,
    pub base: Value,
    summaries: Vec<(PageSummary, Value)>,
    by_out_path: HashMap<PathBuf, Value>,
    visible: RefCell<HashMap<OutputId, Arc<Vec<Value>>>>,
    unfiltered: Arc<Vec<Value>>,
}

impl<'a> RenderPass<'a> {
    pub fn new(
        config: &'a LuaStatisk,
        templates: &'a Templates,
        mode: BuildMode,
        site: &Site,
    ) -> Result<Self> {
        let summaries = site
            .pages
            .iter()
            .map(|page| {
                let summary = page.summary(config)?;
                let content = match page.kind {
                    ContentType::Typst => page.body.as_str(),
                    _ => "",
                };
                let value = context! { content => content, ..Value::from(Serde(&summary)) };
                Ok((summary, value))
            })
            .collect::<Result<Vec<(PageSummary, Value)>>>()?;
        let unfiltered = Arc::new(summaries.iter().map(|(_, value)| value.clone()).collect());
        let by_out_path = site
            .pages
            .iter()
            .zip(&summaries)
            .map(|(page, (_, value))| (page.out_path.clone(), value.clone()))
            .collect();

        Ok(Self {
            config,
            templates,
            mode,
            base: create_base_context(mode, config, site),
            summaries,
            by_out_path,
            visible: RefCell::default(),
            unfiltered,
        })
    }

    pub fn visible_pages(&self, page: &Content) -> Result<Arc<Vec<Value>>> {
        if let Some(generated) = &page.generated {
            let pages = generated
                .pages
                .iter()
                .map(|out_path| {
                    self.by_out_path.get(out_path).cloned().ok_or_else(|| {
                        anyhow!(
                            "each returned a page that does not exist: {}",
                            out_path.display()
                        )
                    })
                })
                .collect::<Result<Vec<Value>>>()?;
            return Ok(Arc::new(pages));
        }

        let Some(id) = page.output else {
            return Ok(self.unfiltered.clone());
        };
        if let Some(pages) = self.visible.borrow().get(&id) {
            return Ok(pages.clone());
        }

        let output = self.config.output(id);
        let mut pages = Vec::new();
        for (summary, value) in &self.summaries {
            let included = output
                .includes(summary)
                .map_err(|err| anyhow!("filter failed for {}: {err}", page.source.display()))?;
            if included {
                pages.push(value.clone());
            }
        }

        let pages = Arc::new(pages);
        self.visible.borrow_mut().insert(id, pages.clone());
        Ok(pages)
    }
}

pub fn render_site(
    config: &LuaStatisk,
    templates: &Templates,
    mode: BuildMode,
    site: &mut Site,
) -> Result<()> {
    create_dest(&config.config.out_dir)?;

    copy_public_files(&config.config.out_dir, &site.public_files)?;
    write_assets(&config.config.out_dir, &site.assets)?;

    let uses_pages = write_pages(config, templates, mode, site, |_| true)?;
    site.uses_pages = Some(uses_pages);

    Ok(())
}

pub fn render_rebuild(
    config: &LuaStatisk,
    templates: &Templates,
    mode: BuildMode,
    site: &mut Site,
    rebuild: &Rebuild,
) -> Result<()> {
    let out = &config.config.out_dir;

    if rebuild.public {
        copy_public_files(out, &site.public_files)?;
    }
    if rebuild.assets {
        write_assets(out, &site.assets)?;
    }

    let uses_pages = match &rebuild.pages {
        Render::Everything => write_pages(config, templates, mode, site, |_| true)?,
        Render::Pages(out_paths) => {
            let mut uses_pages = site.uses_pages.take().unwrap_or_default();
            uses_pages.retain(|path| !out_paths.contains(path) && !rebuild.stale.contains(path));
            if !out_paths.is_empty() {
                uses_pages.extend(write_pages(config, templates, mode, site, |page| {
                    out_paths.contains(&page.out_path)
                })?);
            }
            uses_pages
        }
    };
    site.uses_pages = Some(uses_pages);

    for path in &rebuild.stale {
        let file = out.join(path);
        if file.exists() {
            std::fs::remove_file(file)?;
        }
    }

    Ok(())
}

fn write_pages(
    config: &LuaStatisk,
    templates: &Templates,
    mode: BuildMode,
    site: &Site,
    include: impl Fn(&Content) -> bool,
) -> Result<HashSet<PathBuf>> {
    let pass = RenderPass::new(config, templates, mode, site)?;
    let mut uses_pages = HashSet::default();
    for page in site.pages.iter().filter(|page| include(page)) {
        if write_page(&pass, page)? {
            uses_pages.insert(page.out_path.clone());
        }
    }

    Ok(uses_pages)
}

const LIVERELOAD_SCRIPT: &str = r#"<script src="/livereload.js"></script>"#;

fn inject_livereload(mut html: String) -> String {
    if html.contains("/livereload.js") {
        return html;
    }

    match html.rfind("</body>") {
        Some(index) => html.insert_str(index, LIVERELOAD_SCRIPT),
        None => html.push_str(LIVERELOAD_SCRIPT),
    }
    html
}

fn render_page(pass: &RenderPass, page: &Content) -> Result<Rendered> {
    page.render(pass).with_context(|| {
        let root = &pass.config.config.root;
        let source = page.source.strip_prefix(root).unwrap_or(&page.source);
        format!("failed to render {}", source.display())
    })
}

fn write_page(pass: &RenderPass, page: &Content) -> Result<bool> {
    let rendered = render_page(pass, page)?;
    let is_html = matches!(page.kind, ContentType::HTML | ContentType::Typst);
    write_file(
        &pass.config.config.out_dir.join(&page.out_path),
        match pass.mode {
            BuildMode::Optimized if is_html => minify::html(&rendered.output),
            BuildMode::Normal if is_html => inject_livereload(rendered.output).into(),
            _ => rendered.output.into(),
        },
    )?;

    Ok(rendered.uses_pages)
}

pub fn check_site(
    config: &LuaStatisk,
    templates: &Templates,
    mode: BuildMode,
    site: &Site,
) -> Result<()> {
    let pass = RenderPass::new(config, templates, mode, site)?;
    site.pages
        .iter()
        .try_for_each(|page| render_page(&pass, page).map(|_| ()))
}

pub fn copy_public_files(out: &Path, files: &[PublicFile]) -> Result<()> {
    files
        .iter()
        .try_for_each(|f| copy_file(&f.path, &out.join(&f.dest)))
}

pub fn write_assets(out: &Path, assets: &[Asset]) -> Result<()> {
    for asset in assets {
        write_file(&out.join(&asset.build_path), &asset.content)?;
        if let (Some(path), Some(source_map)) = (asset.source_map_path(), &asset.source_map) {
            write_file(&out.join(path), source_map)?;
        }
    }

    Ok(())
}

fn create_dest(out: &Path) -> Result<()> {
    if out.exists() {
        std::fs::remove_dir_all(out)?;
    }

    std::fs::create_dir_all(out)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::inject_livereload;

    #[test]
    fn livereload_is_injected_once_before_the_closing_body() {
        let script = r#"<script src="/livereload.js"></script>"#;
        for (html, expected) in [
            ("<body>hi</body>", format!("<body>hi{script}</body>")),
            ("hi", format!("hi{script}")),
            (
                &format!("<head>{script}</head>"),
                format!("<head>{script}</head>"),
            ),
        ] {
            assert_eq!(inject_livereload(html.to_string()), expected);
        }
    }
}
