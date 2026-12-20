use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use ahash::{HashMap, HashSet};
use anyhow::Result;
use globset::GlobSet;
use notify::{EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use tokio::sync::{mpsc, mpsc::Receiver};

use crate::{
    ignorer::StatiskIgnore,
    lua::{LuaConfig, LuaStatisk},
    templating::is_page,
    utils::find_files,
};

#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[allow(clippy::upper_case_acronyms)]
pub enum ChangeKind {
    CSS,
    JS,
    Template,
    Layout,
    Content,
    Public,
    Watched,
    Config,
}

#[derive(Debug, PartialEq, Eq, Ord, PartialOrd, Hash)]
pub struct Change {
    pub path: PathBuf,
    pub kind: ChangeKind,
}

pub struct ChangeSet(pub HashSet<Change>);

impl ChangeSet {
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.0.iter().map(|c| c.path.as_path())
    }

    pub fn has(&self, kind: ChangeKind) -> bool {
        self.0.iter().any(|c| c.kind == kind)
    }
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.contains(&e))
}

fn is_content_asset(path: &Path) -> bool {
    let is_temporary = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_none_or(|name| name.starts_with('.') || name.ends_with('~'));
    !is_temporary && path.is_file()
}

fn hardcoded_kind(config: &LuaConfig, path: &Path) -> Option<ChangeKind> {
    if path.starts_with(&config.content) {
        (has_extension(path, &["typ"]) || is_content_asset(path)).then_some(ChangeKind::Content)
    } else if path.starts_with(&config.templates) {
        has_extension(path, &["html"]).then(|| {
            if is_page(path) {
                ChangeKind::Template
            } else {
                ChangeKind::Layout
            }
        })
    } else if path.starts_with(&config.css) {
        has_extension(path, &["css"]).then_some(ChangeKind::CSS)
    } else if path.starts_with(&config.js) {
        has_extension(path, &["js", "cjs", "mjs"]).then_some(ChangeKind::JS)
    } else if path.starts_with(&config.public) {
        Some(ChangeKind::Public)
    } else {
        None
    }
}

pub fn classify(
    config: &LuaConfig,
    ignore: &StatiskIgnore,
    watched: &[GlobSet],
    modules: &[PathBuf],
    path: &Path,
) -> Option<Change> {
    if path.starts_with(&config.out_dir) {
        return None;
    }

    let relative = path.strip_prefix(&config.root).ok()?;
    if ignore.is_ignored(path) {
        return None;
    }

    if relative == Path::new("statisk.lua") || modules.iter().any(|module| module == path) {
        return Some(Change {
            path: relative.to_path_buf(),
            kind: ChangeKind::Config,
        });
    }

    let kind = hardcoded_kind(config, path).or_else(|| {
        watched
            .iter()
            .any(|w| w.is_match(relative))
            .then_some(ChangeKind::Watched)
    })?;

    Some(Change {
        path: relative.to_path_buf(),
        kind,
    })
}

#[derive(Default)]
struct Fingerprints(HashMap<PathBuf, Option<(SystemTime, u64)>>);

impl Fingerprints {
    fn changed(&mut self, path: &Path) -> bool {
        let current = std::fs::metadata(path)
            .ok()
            .and_then(|m| Some((m.modified().ok()?, m.len())));
        self.0.insert(path.to_path_buf(), current) != Some(current)
    }

    fn seed(&mut self, config: &LuaConfig) {
        let directories = [
            &config.content,
            &config.templates,
            &config.css,
            &config.js,
            &config.public,
        ];
        for directory in directories {
            for path in find_files(directory, |_| true) {
                self.changed(&path);
            }
        }
    }
}

pub fn watch_roots(config: &LuaStatisk) -> Vec<PathBuf> {
    let paths = &config.config;
    let directories = [
        &paths.content,
        &paths.templates,
        &paths.css,
        &paths.js,
        &paths.public,
    ];
    let bases = config
        .outputs
        .iter()
        .flat_map(|o| o.watch_bases.iter().map(|base| paths.root.join(base)));

    let mut roots: Vec<PathBuf> = directories
        .into_iter()
        .cloned()
        .chain(bases)
        .filter(|path| path.is_dir())
        .collect();
    roots.sort();
    roots.dedup();

    let all = roots.clone();
    roots.retain(|root| {
        !all.iter()
            .any(|other| other != root && root.starts_with(other))
    });
    roots
}

pub fn module_directories(config: &LuaStatisk, roots: &[PathBuf]) -> Vec<PathBuf> {
    let root = &config.config.root;
    let mut directories: Vec<PathBuf> = config
        .modules
        .iter()
        .filter_map(|module| module.parent())
        .filter(|directory| directory != root && directory.starts_with(root))
        .filter(|directory| !roots.iter().any(|root| directory.starts_with(root)))
        .map(Path::to_path_buf)
        .collect();
    directories.sort();
    directories.dedup();
    directories
}

pub fn watcher(
    config: &LuaStatisk,
) -> Result<(
    Debouncer<RecommendedWatcher, RecommendedCache>,
    Receiver<ChangeSet>,
)> {
    let root = config.config.root.clone();
    let paths = config.config.clone();
    let watched: Vec<GlobSet> = config.outputs.iter().map(|o| o.globs.clone()).collect();
    let modules = config.modules.clone();
    let ignore = StatiskIgnore::new(&root)?;
    let mut fingerprints = Fingerprints::default();
    fingerprints.seed(&paths);
    let (tx, rx) = mpsc::channel(16);
    let mut debouncer = new_debouncer(
        Duration::from_millis(250),
        None,
        move |res: DebounceEventResult| match res {
            Ok(events) => {
                let mut changes = HashSet::default();
                for event in &events {
                    if !matches!(
                        event.kind,
                        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
                    ) {
                        continue;
                    }

                    for path in &event.paths {
                        if let Some(change) = classify(&paths, &ignore, &watched, &modules, path)
                            && fingerprints.changed(path)
                        {
                            changes.insert(change);
                        }
                    }
                }

                let _ = tx.blocking_send(ChangeSet(changes));
            }
            Err(errs) => tracing::error!("watcher error: {errs:?}"),
        },
    )?;
    let roots = watch_roots(config);
    if !roots.contains(&root) {
        debouncer.watch(&root, RecursiveMode::NonRecursive)?;
    }
    for directory in &roots {
        debouncer.watch(directory, RecursiveMode::Recursive)?;
    }
    for directory in &module_directories(config, &roots) {
        debouncer.watch(directory, RecursiveMode::NonRecursive)?;
    }
    Ok((debouncer, rx))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use globset::{Glob, GlobSet, GlobSetBuilder};

    use super::{ChangeKind, Fingerprints, classify, module_directories, watch_roots};
    use crate::{
        ignorer::StatiskIgnore,
        lua::{LuaConfig, LuaStatisk, create_lua_context},
    };

    fn config(root: &Path) -> LuaConfig {
        LuaConfig {
            root: root.to_path_buf(),
            out_dir: root.join("_dist"),
            templates: root.join("templates"),
            public: root.join("public"),
            css: root.join("css"),
            js: root.join("js"),
            content: root.join("content"),
            ..LuaConfig::default()
        }
    }

    fn globs(globs: &[&str]) -> Vec<GlobSet> {
        let mut builder = GlobSetBuilder::new();
        for glob in globs {
            builder.add(Glob::new(glob).unwrap());
        }
        vec![builder.build().unwrap()]
    }

    fn kind(root: &Path, watched: &[GlobSet], path: &str) -> Option<ChangeKind> {
        let ignore = StatiskIgnore::new(root).unwrap();
        classify(&config(root), &ignore, watched, &[], &root.join(path)).map(|c| c.kind)
    }

    #[test]
    fn paths_are_classified_by_directory_and_extension() {
        for (path, expected) in [
            ("content/pages/a.typ", Some(ChangeKind::Content)),
            ("templates/index.html", Some(ChangeKind::Template)),
            ("templates/_base.html", Some(ChangeKind::Layout)),
            ("templates/pages/[page].html", Some(ChangeKind::Layout)),
            ("css/styles.css", Some(ChangeKind::CSS)),
            ("js/app.mjs", Some(ChangeKind::JS)),
            ("public/robots.txt", Some(ChangeKind::Public)),
            ("templates/sitemap.xml", None),
            ("statisk.lua", Some(ChangeKind::Config)),
            ("content/statisk.lua", None),
            ("content/pages/missing.png", None),
            ("/elsewhere/css/styles.css", None),
        ] {
            assert_eq!(kind(Path::new("/site"), &[], path), expected, "{path}");
        }
    }

    #[test]
    fn output_watch_globs_make_paths_reloadable_outside_the_out_dir() {
        let watched = globs(&["templates/sitemap.xml", "data/*.json", "_dist/**"]);
        for (path, expected) in [
            ("templates/sitemap.xml", Some(ChangeKind::Watched)),
            ("data/posts.json", Some(ChangeKind::Watched)),
            ("_dist/index.html", None),
        ] {
            assert_eq!(kind(Path::new("/site"), &watched, path), expected, "{path}");
        }
    }

    #[test]
    fn only_source_directories_and_glob_bases_are_watched() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for directory in ["templates", "content/pages", "data/posts", "node_modules"] {
            std::fs::create_dir_all(root.join(directory)).unwrap();
        }

        let roots = |outputs: &str| {
            let lua = create_lua_context(root).unwrap();
            let config: LuaStatisk = lua
                .load(format!(
                    r#"
                    local statisk = require("statisk")
                    return {{
                        site = {{ url = "https://www.example.org", title = "Example" }},
                        outputs = {{ {outputs} }},
                    }}"#
                ))
                .eval()
                .unwrap();
            watch_roots(&config)
        };

        assert_eq!(
            roots(
                r#"statisk.template("index.html"):watch("data/posts/*.json"), statisk.copy("CNAME")"#
            ),
            [
                root.join("content"),
                root.join("data/posts"),
                root.join("templates")
            ]
        );
        assert_eq!(roots(r#"statisk.copy("**/*.pdf")"#), [root.to_path_buf()]);
    }

    #[test]
    fn changes_carry_root_relative_paths() {
        let root = Path::new("/site");
        let ignore = StatiskIgnore::new(root).unwrap();
        let change = classify(
            &config(root),
            &ignore,
            &[],
            &[],
            &root.join("css/styles.css"),
        )
        .unwrap();
        assert_eq!(change.path, Path::new("css/styles.css"));
    }

    #[test]
    fn required_lua_modules_reload_the_config() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (module, body) in [
            ("links.lua", "return {}"),
            ("data/projects.lua", "return {}"),
            ("templates/nav.lua", "return {}"),
            ("data/unused.lua", "return {}"),
        ] {
            std::fs::create_dir_all(root.join(module).parent().unwrap()).unwrap();
            std::fs::write(root.join(module), body).unwrap();
        }

        let lua = create_lua_context(root).unwrap();
        let config: LuaStatisk = lua
            .load(
                r#"
                return {
                    site = { url = "https://www.example.org", title = "Example" },
                    data = {
                        links = require("links"),
                        projects = require("data.projects"),
                        nav = require("templates.nav"),
                    },
                }"#,
            )
            .eval()
            .unwrap();

        let ignore = StatiskIgnore::new(root).unwrap();
        for (path, expected) in [
            ("links.lua", Some(ChangeKind::Config)),
            ("data/projects.lua", Some(ChangeKind::Config)),
            ("templates/nav.lua", Some(ChangeKind::Config)),
            ("data/unused.lua", None),
        ] {
            let change = classify(
                &config.config,
                &ignore,
                &[],
                &config.modules,
                &root.join(path),
            );
            assert_eq!(change.map(|c| c.kind), expected, "{path}");
        }

        assert_eq!(
            module_directories(&config, &watch_roots(&config)),
            [root.join("data")]
        );
    }

    #[test]
    fn ignored_paths_are_not_reloadable() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join(".gitignore"), "*.draft.typ\n").unwrap();
        std::fs::write(root.join(".statiskignore"), "!keep.draft.typ\nprivate/\n").unwrap();

        for (path, expected) in [
            ("content/post.typ", Some(ChangeKind::Content)),
            ("content/post.draft.typ", None),
            ("content/keep.draft.typ", Some(ChangeKind::Content)),
            ("public/private/notes.txt", None),
            ("public/robots.txt", Some(ChangeKind::Public)),
        ] {
            assert_eq!(kind(root, &[], path), expected, "{path}");
        }
    }

    #[test]
    fn fingerprints_only_report_files_that_changed() {
        let dir = tempfile::tempdir().unwrap();
        let public = dir.path().join("public");
        let seeded = public.join("robots.txt");
        let unseeded = dir.path().join("notes.txt");
        std::fs::create_dir(&public).unwrap();
        std::fs::write(&seeded, "one").unwrap();
        std::fs::write(&unseeded, "one").unwrap();

        let mut fingerprints = Fingerprints::default();
        fingerprints.seed(&config(dir.path()));

        assert!(!fingerprints.changed(&seeded));
        assert!(!fingerprints.changed(&public));
        assert!(fingerprints.changed(&unseeded));
        assert!(!fingerprints.changed(&unseeded));

        std::fs::write(&seeded, "longer").unwrap();
        assert!(fingerprints.changed(&seeded));
        assert!(!fingerprints.changed(&seeded));

        std::fs::remove_file(&seeded).unwrap();
        assert!(fingerprints.changed(&seeded));
        assert!(!fingerprints.changed(&seeded));
    }
}
