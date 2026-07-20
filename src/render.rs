use std::path::Path;

use anyhow::Result;

use crate::{
    asset::{Asset, PublicFile},
    build_mode::BuildMode,
    content::ContentType,
    minify::{self},
    site::Site,
    statisk_config::StatiskConfig,
    templating::Templates,
    utils::{copy_file, write_file},
};

pub fn render_site(
    config: &StatiskConfig,
    templates: &Templates,
    mode: BuildMode,
    site: &Site,
) -> Result<()> {
    create_dest(&config.paths.out)?;

    copy_public_files(&config.paths.out, &site.public_files)?;
    write_assets(&config.paths.out, &site.assets)?;
    write_content(config, mode, templates, site)?;

    Ok(())
}

pub fn write_content(
    config: &StatiskConfig,
    mode: BuildMode,
    templates: &Templates,
    site: &Site,
) -> Result<()> {
    for page in site.pages.iter() {
        write_file(
            &config.paths.out.join(&page.out_path),
            match (mode, page.kind) {
                (BuildMode::Optimized, ContentType::XML | ContentType::Unknown) => {
                    page.render(mode, templates, site, config)?.into()
                }
                (BuildMode::Optimized, ContentType::HTML | ContentType::Typst) => {
                    minify::html(&page.render(mode, templates, site, config)?)?
                }
                (BuildMode::Normal, _) => page.render(mode, templates, site, config)?.into(),
            },
        )?;
    }

    Ok(())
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
