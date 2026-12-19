use std::path::{Path, PathBuf};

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
    site: &Site,
) -> Result<()> {
    create_dest(&config.config.out_dir)?;

    copy_public_files(&config.config.out_dir, &site.public_files)?;
    write_assets(&config.config.out_dir, &site.assets)?;
    write_content(config, mode, templates, site)?;

    Ok(())
}

pub fn write_content(
    config: &LuaStatisk,
    mode: BuildMode,
    templates: &Templates,
    site: &Site,
) -> Result<()> {
    site.pages
        .iter()
        .try_for_each(|page| write_page(config, mode, templates, site, page))
}

pub fn render_pages(
    config: &LuaStatisk,
    templates: &Templates,
    mode: BuildMode,
    site: &Site,
    out_paths: &[PathBuf],
    stale: &[PathBuf],
) -> Result<()> {
    site.pages
        .iter()
        .filter(|page| out_paths.contains(&page.out_path))
        .try_for_each(|page| write_page(config, mode, templates, site, page))?;

    for path in stale {
        let file = config.config.out_dir.join(path);
        if file.exists() {
            std::fs::remove_file(file)?;
        }
    }

    Ok(())
}

fn write_page(
    config: &LuaStatisk,
    mode: BuildMode,
    templates: &Templates,
    site: &Site,
    page: &Content,
) -> Result<()> {
    write_file(
        &config.config.out_dir.join(&page.out_path),
        match (mode, page.kind) {
            (BuildMode::Optimized, ContentType::XML | ContentType::Unknown) => {
                page.render(mode, templates, site, config)?.into()
            }
            (BuildMode::Optimized, ContentType::HTML | ContentType::Typst) => {
                minify::html(&page.render(mode, templates, site, config)?)?
            }
            (BuildMode::Normal, _) => page.render(mode, templates, site, config)?.into(),
        },
    )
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
