mod asset;
mod build_mode;
mod cli;
mod compress;
mod content;
mod events;
mod frontmatter;
mod highlight;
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

use std::{env::current_dir, path::Path, process::Command, time::Instant};

use anyhow::Result;
use clap::{CommandFactory, Parser};
use mlua::Lua;
use notify::RecommendedWatcher;
use notify_debouncer_full::{Debouncer, RecommendedCache};
use time::UtcOffset;
use tokio::sync::{mpsc::Receiver, watch};
use tracing_subscriber::{
    EnvFilter, fmt::time::OffsetTime, layer::SubscriberExt, util::SubscriberInitExt,
};

use crate::{
    build_mode::BuildMode,
    cli::{Cmds, Options, print_completion},
    events::Status,
    lua::{LuaConfig, LuaStatisk, create_lua_context},
    render::{check_site, render_rebuild, render_site},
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

    let (mut next, rebuild) = site.rebuild(config, mode, changeset)?;
    match &rebuild.pages {
        Render::Everything => tracing::debug!("rendering everything"),
        Render::Pages(out_paths) => tracing::debug!("rendering {out_paths:?}"),
    }
    tracing::debug!("removing {:?}", rebuild.stale);
    render_rebuild(config, templates, mode, &mut next, &rebuild)?;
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

fn clean(config: &LuaConfig) -> Result<()> {
    let out_dir = &config.out_dir;
    if !out_dir.exists() {
        tracing::info!("nothing to clean, {} does not exist", out_dir.display());
        return Ok(());
    }

    let resolved = out_dir.canonicalize()?;
    if config.root.canonicalize()?.starts_with(&resolved) {
        anyhow::bail!(
            "refusing to remove {}, it contains the site itself",
            resolved.display()
        );
    }

    std::fs::remove_dir_all(&resolved)?;
    tracing::info!("removed {}", resolved.display());
    Ok(())
}

fn open_browser(url: &str) {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(target_os = "windows") {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]);
        command
    } else {
        Command::new("xdg-open")
    };

    if let Err(err) = command.arg(url).spawn() {
        tracing::warn!("could not open {url} in a browser: {err}");
    }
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
        Some(Cmds::Build | Cmds::Serve | Cmds::Check | Cmds::Clean) => BuildMode::Optimized,
    };

    let mut lua = create_lua_context(&root)?;
    let mut config = LuaStatisk::load(&lua, &root)?;

    match opts.cmd {
        None | Some(Cmds::Dev) => tracing::info!("dev mode engaged..."),
        Some(Cmds::Build | Cmds::Serve) => tracing::info!("building for production..."),
        Some(Cmds::Check) => tracing::info!("checking the production build..."),
        Some(Cmds::Clean) => return clean(&config.config),
        Some(Cmds::Completion { .. }) => unreachable!(),
    }

    let now = Instant::now();

    let (tx, _) = watch::channel(Status::default());
    let mut templates = Templates::new(&config.config.templates)?;
    let mut site = Site::build(&config, mode)?;
    if matches!(opts.cmd, Some(Cmds::Check)) {
        check_site(&config, &templates, mode, &site)?;
        tracing::info!(
            "Checked {} pages in {:?}ms",
            site.pages.len(),
            now.elapsed().as_millis()
        );
        return Ok(());
    }
    render_site(&config, &templates, mode, &mut site)?;
    tracing::info!(
        "Built {} pages in {:?}ms",
        site.pages.len(),
        now.elapsed().as_millis()
    );

    if mode == BuildMode::Optimized {
        let now = Instant::now();
        compress::folder(&config.config.out_dir)?;
        tracing::info!(
            "Finished compressing output in {:?}ms",
            now.elapsed().as_millis()
        );
    }

    if matches!(opts.cmd, Some(Cmds::Build)) {
        return Ok(());
    }

    let out_dir = config.config.out_dir.clone();
    let listener = server::bind(opts.port).await?;
    let url = format!("http://localhost:{}/", opts.port);
    tracing::info!("serving site at {url}...");
    if opts.open {
        open_browser(&url);
    }

    if matches!(opts.cmd, Some(Cmds::Serve)) {
        return server::serve(listener, &out_dir, tx, true).await;
    }

    let mut watch = watcher(&config)?;
    let sender = tx.clone();
    let served = out_dir.clone();
    let mut server =
        tokio::spawn(async move { server::serve(listener, &served, sender, false).await });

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
                    tx.send_replace(Status::default());
                }
                Err(err) => {
                    tracing::error!("failed to reload configuration: {err:?}");
                    tx.send_replace(Status {
                        error: Some(format!("{err:?}")),
                    });
                }
            }
            continue;
        }

        tracing::info!("Rebuilding...");
        match rebuild_and_render(&config, &mut templates, mode, &mut site, &changeset) {
            Ok(next) => {
                site = next;
                tx.send_replace(Status::default());
            }
            Err(err) => {
                tracing::error!("build failed: {err:?}");
                tx.send_replace(Status {
                    error: Some(format!("{err:?}")),
                });
            }
        }
    }

    Ok(())
}
