mod asset;
mod build_mode;
mod cli;
mod compress;
mod content;
mod context;
mod events;
mod frontmatter;
mod minify;
mod render;
mod server;
mod site;
mod statisk_config;
mod templating;
mod typst;
mod utils;
mod watcher;

use std::{env::current_dir, fs, time::Instant};

use anyhow::{Result, bail};
use clap::{CommandFactory, Parser};
use time::UtcOffset;
use tokio::sync::broadcast;
use tracing_subscriber::{
    EnvFilter, fmt::time::OffsetTime, layer::SubscriberExt, util::SubscriberInitExt,
};

use crate::{
    asset::Asset,
    build_mode::BuildMode,
    cli::{Cmds, Options, print_completion},
    context::Context,
    events::Event,
    render::Renderer,
    statisk_config::StatiskConfig,
    templating::Templates,
    watcher::{ChangeKind, watcher},
};

#[tokio::main]
async fn main() -> Result<()> {
    let opts = Options::parse();

    let offset = UtcOffset::current_local_offset().map_or(UtcOffset::UTC, |o| o);
    let format = time::format_description::parse_borrowed::<3>("[hour]:[minute]:[second]")?;
    let timer = OffsetTime::new(offset, format);
    let fmt = tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_timer(timer);
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        format!("statisk={}", if opts.verbose { "debug" } else { "info" }).into()
    });

    tracing_subscriber::registry().with(filter).with(fmt).init();

    let root = match opts.dir {
        None => current_dir()?,
        Some(dir) => dir.canonicalize()?,
    };

    let mode = match opts.cmd {
        None | Some(Cmds::Dev | Cmds::Completion { .. }) => BuildMode::Normal,
        Some(Cmds::Build | Cmds::Serve) => BuildMode::Optimized,
    };

    let config = match StatiskConfig::from_path(&root, mode) {
        Ok(config) => config,
        Err(err) => bail!("could not read config: {:?}", err),
    };

    match opts.cmd {
        None | Some(Cmds::Dev) => {
            tracing::info!("dev mode engaged...");
        }
        Some(Cmds::Build) => {
            tracing::info!("building for production...");
        }
        Some(Cmds::Serve) => {
            tracing::info!("serving locally...");
        }
        Some(Cmds::Completion { shell }) => {
            let mut app = Options::command();
            print_completion(shell, &mut app);
            return Ok(());
        }
    }

    let now = Instant::now();

    let (tx, _) = broadcast::channel::<Event>(16);
    let templates = Templates::new(&config.paths.templates)?;
    let renderer = Renderer::new(&config.paths.out);
    let mut context = Context::new(templates, config.clone(), renderer, mode, tx.clone());
    context.collect(&config.paths)?;

    if matches!(opts.cmd, None | Some(Cmds::Dev | Cmds::Build)) {
        if config.paths.out.exists() {
            tracing::debug!("Removing out directory");
            fs::remove_dir_all(&config.paths.out)?;
        }

        context.build()?;

        let done = now.elapsed();
        tracing::info!(
            "Built {} pages in {:?}ms",
            context.pages.len(),
            done.as_millis()
        );
    }

    match opts.cmd {
        None | Some(Cmds::Dev) => {
            let root = config.paths.out.clone();
            let (_debouncer, mut rx) = watcher(&config.paths)?;

            tokio::spawn(async move {
                while let Some(changeset) = rx.recv().await {
                    if changeset.0.is_empty() {
                        continue;
                    }

                    tracing::info!("Updates...");
                    for change in changeset.0 {
                        let filename = change
                            .path
                            .file_name()
                            .unwrap()
                            .to_string_lossy()
                            .to_string();
                        match change.kind {
                            ChangeKind::CSS => context
                                .update_asset(
                                    filename,
                                    Asset::build_css(&change.path, mode).unwrap(),
                                )
                                .unwrap(),
                            ChangeKind::JS => context
                                .update_asset(
                                    filename,
                                    Asset::build_js(&change.path, mode).unwrap(),
                                )
                                .unwrap(),
                            ChangeKind::Template | ChangeKind::Content => {
                                for page in context.pages.iter() {
                                    context.update_page(page.filename(), page.clone()).unwrap();
                                }
                            }
                            ChangeKind::Public => context
                                .update_asset(filename, Asset::from_path(&change.path).unwrap())
                                .unwrap(),
                        }
                    }
                }
            });

            tracing::info!("serving site at http://localhost:3000/...");
            server::create(&root, tx).await?;
        }
        Some(Cmds::Build) => {
            let now = Instant::now();

            compress::folder(&config.paths.out)?;

            let done = now.elapsed();
            tracing::info!("Finished compressing output in {:?}ms", done.as_millis());
        }
        Some(Cmds::Serve) => {
            tracing::info!("serving site at http://localhost:3000/...");
            server::create(&config.paths.out, tx).await?;
        }
        Some(Cmds::Completion { .. }) => unreachable!(),
    }

    Ok(())
}
