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

use std::{env::current_dir, path::Path, time::Instant};

use anyhow::Result;
use clap::{CommandFactory, Parser};
use mlua::Lua;
use notify::RecommendedWatcher;
use notify_debouncer_full::{Debouncer, RecommendedCache};
use time::UtcOffset;
use tokio::sync::{broadcast, mpsc::Receiver};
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

struct Reloaded {
    lua: Lua,
    config: LuaStatisk,
    templates: Templates,
    site: Site,
    watch: (
        Debouncer<RecommendedWatcher, RecommendedCache>,
        Receiver<ChangeSet>,
    ),
}

fn reload(root: &Path, mode: BuildMode) -> Result<Reloaded> {
    let lua = create_lua_context(root)?;
    let config = LuaStatisk::load(&lua, root)?;
    let templates = Templates::new(&config.config.templates)?;
    let mut site = Site::build(&config, mode)?;
    render_site(&config, &templates, mode, &mut site)?;
    let watch = watcher(&config)?;

    Ok(Reloaded {
        lua,
        config,
        templates,
        site,
        watch,
    })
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

    if let Some(Cmds::Completion { shell }) = &opts.cmd {
        let mut app = Options::command();
        print_completion(*shell, &mut app);
        return Ok(());
    }

    let root = match opts.dir {
        None => current_dir()?,
        Some(dir) => dir.canonicalize()?,
    };

    let mode = match opts.cmd {
        None | Some(Cmds::Dev | Cmds::Completion { .. }) => BuildMode::Normal,
        Some(Cmds::Build | Cmds::Serve) => BuildMode::Optimized,
    };

    let mut lua = create_lua_context(&root)?;
    let mut config = LuaStatisk::load(&lua, &root)?;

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
        Some(Cmds::Completion { .. }) => unreachable!(),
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
            let out_dir = config.config.out_dir.clone();
            let mut watch = watcher(&config)?;

            let mut templates = templates;

            tracing::info!("serving site at http://localhost:3000/...");
            let sender = tx.clone();
            let served = out_dir.clone();
            let mut server = tokio::spawn(async move { server::create(&served, sender).await });

            loop {
                let changeset = tokio::select! {
                    res = &mut server => return res?,
                    changeset = watch.1.recv() => match changeset {
                        Some(changeset) => changeset,
                        None => break,
                    },
                };

                if changeset.0.is_empty() {
                    continue;
                }

                if changeset.has(ChangeKind::Config) {
                    tracing::info!("Configuration changed, reloading...");
                    match reload(&root, mode) {
                        Ok(next) => {
                            if next.config.config.out_dir != out_dir {
                                tracing::warn!(
                                    "out_dir changed, restart statisk to serve the new directory"
                                );
                            }
                            watch = next.watch;
                            config = next.config;
                            drop(std::mem::replace(&mut lua, next.lua));
                            templates = next.templates;
                            site = next.site;
                            let _ = tx.send(Event::Reload);
                        }
                        Err(err) => {
                            tracing::error!("failed to reload configuration: {err:?}");
                        }
                    }
                    continue;
                }

                tracing::info!("Rebuilding...");
                match rebuild_and_render(&config, &mut templates, mode, &mut site, &changeset) {
                    Ok(next) => {
                        let _ = tx.send(Event::Reload);
                        site = next;
                    }
                    Err(err) => {
                        tracing::error!("build failed: {err:?}");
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
