mod asset;
mod build_mode;
mod cli;
mod compress;
mod content;
mod events;
mod frontmatter;
mod ignorer;
mod lua;
mod minify;
mod render;
mod server;
mod site;
mod templating;
mod typst;
mod utils;
mod watcher;

use std::{env::current_dir, time::Instant};

use anyhow::Result;
use clap::{CommandFactory, Parser};
use time::UtcOffset;
use tokio::sync::broadcast;
use tracing_subscriber::{
    EnvFilter, fmt::time::OffsetTime, layer::SubscriberExt, util::SubscriberInitExt,
};

use crate::{
    build_mode::BuildMode,
    cli::{Cmds, Options, print_completion},
    events::Event,
    lua::{LuaStatisk, create_lua_context},
    render::{render_pages, render_site},
    site::{Render, Site},
    templating::Templates,
    watcher::{ChangeKind, ChangeSet, watcher},
};

fn rebuild_and_render(
    config: &LuaStatisk,
    templates: &mut Templates,
    mode: BuildMode,
    site: &mut Site,
    changeset: &ChangeSet,
) -> Result<Site> {
    if changeset.has(ChangeKind::Template) || changeset.has(ChangeKind::Layout) {
        templates.reload(&config.config.templates)?;
    }

    let (mut next, render) = site.rebuild(config, mode, changeset)?;
    match render {
        Render::Everything => {
            tracing::debug!("rendering everything");
            render_site(config, templates, mode, &mut next)?;
        }
        Render::Pages { out_paths, stale } => {
            tracing::debug!("rendering {out_paths:?}, removing {stale:?}");
            render_pages(config, templates, mode, &mut next, &out_paths, &stale)?;
        }
    }
    Ok(next)
}

#[tokio::main]
async fn main() -> Result<()> {
    let opts = Options::parse();

    let offset = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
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

    let lua = create_lua_context(&root)?;
    let config = LuaStatisk::load(&lua, &root)?;
    dbg!(&config);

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
    let templates = Templates::new(&config.config.templates)?;
    let mut site = Site::new();

    if matches!(opts.cmd, None | Some(Cmds::Dev | Cmds::Build)) {
        site = Site::build(&config, mode)?;
        render_site(&config, &templates, mode, &mut site)?;

        let done = now.elapsed();
        tracing::info!(
            "Built {} pages in {:?}ms",
            site.pages.len(),
            done.as_millis()
        );
    }

    match opts.cmd {
        None | Some(Cmds::Dev) => {
            let root = config.config.out_dir.clone();
            let (_debouncer, mut rx) = watcher(&config)?;

            let mut templates = templates;

            tracing::info!("serving site at http://localhost:3000/...");
            let sender = tx.clone();
            let mut server = tokio::spawn(async move { server::create(&root, sender).await });

            loop {
                let changeset = tokio::select! {
                    res = &mut server => return res?,
                    changeset = rx.recv() => match changeset {
                        Some(changeset) => changeset,
                        None => break,
                    },
                };

                if changeset.0.is_empty() {
                    continue;
                }

                tracing::info!("Rebuilding...");
                match rebuild_and_render(&config, &mut templates, mode, &mut site, &changeset) {
                    Ok(next) => {
                        let _ = tx.send(Event::Reload);
                        site = next;
                    }
                    Err(err) => {
                        tracing::debug!("build error: {err:?}");
                        tracing::error!("build failed, ignoring...")
                    }
                }
            }
        }
        Some(Cmds::Build) => {
            let now = Instant::now();

            compress::folder(&config.config.out_dir)?;

            let done = now.elapsed();
            tracing::info!("Finished compressing output in {:?}ms", done.as_millis());
        }
        Some(Cmds::Serve) => {
            tracing::info!("serving site at http://localhost:3000/...");
            server::create(&config.config.out_dir, tx).await?;
        }
        Some(Cmds::Completion { .. }) => unreachable!(),
    }

    Ok(())
}
