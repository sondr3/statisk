use std::path::{Path, PathBuf};

use ahash::HashSet;
use anyhow::Result;

use crate::{
    asset::{Asset, PublicFile},
    build_mode::BuildMode,
    content::{Content, ContentType},
    lua::LuaStatisk,
    minify::{self},
    site::Site,
    templating::Templates,
    utils::{copy_file, write_file},
};

pub fn render_site(
    config: &LuaStatisk,
    templates: &Templates,
    mode: BuildMode,
    site: &mut Site,
) -> Result<()> {
    create_dest(&config.config.out_dir)?;

    copy_public_files(&config.config.out_dir, &site.public_files)?;
    write_assets(&config.config.out_dir, &site.assets)?;

    let mut uses_pages = HashSet::default();
    for page in &site.pages {
        if write_page(config, mode, templates, site, page)? {
            uses_pages.insert(page.out_path.clone());
        }
    }
    site.uses_pages = Some(uses_pages);

    Ok(())
}

pub fn render_pages(
    config: &LuaStatisk,
    templates: &Templates,
    mode: BuildMode,
    site: &mut Site,
    out_paths: &[PathBuf],
    stale: &[PathBuf],
) -> Result<()> {
    let mut uses_pages = site.uses_pages.take().unwrap_or_default();
    uses_pages.retain(|path| !out_paths.contains(path) && !stale.contains(path));

    for page in site
        .pages
        .iter()
        .filter(|p| out_paths.contains(&p.out_path))
    {
        if write_page(config, mode, templates, site, page)? {
            uses_pages.insert(page.out_path.clone());
        }
    }

    for path in stale {
        let file = config.config.out_dir.join(path);
        if file.exists() {
            std::fs::remove_file(file)?;
        }
    }
    site.uses_pages = Some(uses_pages);

    Ok(())
}

fn write_page(
    config: &LuaStatisk,
    mode: BuildMode,
    templates: &Templates,
    site: &Site,
    page: &Content,
) -> Result<bool> {
    let rendered = page.render(mode, templates, site, config)?;
    write_file(
        &config.config.out_dir.join(&page.out_path),
        match (mode, page.kind) {
            (BuildMode::Optimized, ContentType::HTML | ContentType::Typst) => {
                minify::html(&rendered.output)?
            }
            _ => rendered.output.into(),
        },
    )?;

    Ok(rendered.uses_pages)
}

pub fn copy_public_files(out: &Path, files: &[PublicFile]) -> Result<()> {
    files
        .iter()
        .try_for_each(|f| copy_file(out, &f.prefix, &f.path))
}

pub fn write_assets(out: &Path, assets: &[Asset]) -> Result<()> {
    for asset in assets.iter() {
        write_file(
            &out.join(asset.build_path.file_name().unwrap()),
            &asset.content,
        )?;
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
