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

fn hardcoded_kind(config: &LuaConfig, path: &Path) -> Option<ChangeKind> {
    if path.starts_with(&config.content) {
        has_extension(path, &["typ"]).then_some(ChangeKind::Content)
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
    path: &Path,
) -> Option<Change> {
    if path.starts_with(&config.out_dir) {
        return None;
    }

    let relative = path.strip_prefix(&config.root).ok()?;
    if ignore.is_ignored(path) {
        return None;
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

pub fn watcher(
    config: &LuaStatisk,
) -> Result<(
    Debouncer<RecommendedWatcher, RecommendedCache>,
    Receiver<ChangeSet>,
)> {
    let root = config.config.root.clone();
    let paths = config.config.clone();
    let watched: Vec<GlobSet> = config.outputs.iter().map(|o| o.globs.clone()).collect();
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
                for event in events.iter() {
                    if !matches!(
                        event.kind,
                        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
                    ) {
                        continue;
                    }

                    for path in &event.paths {
                        if let Some(change) = classify(&paths, &ignore, &watched, path)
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
    debouncer.watch(&root, RecursiveMode::Recursive)?;
    Ok((debouncer, rx))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use globset::{Glob, GlobSet, GlobSetBuilder};

    use super::{ChangeKind, Fingerprints, classify};
    use crate::{ignorer::StatiskIgnore, lua::LuaConfig};

    fn config() -> LuaConfig {
        let root = Path::new("/site");
        LuaConfig {
            root: root.to_path_buf(),
            out_dir: root.join("_dist"),
            templates: root.join("templates"),
            public: root.join("public"),
            css: root.join("css"),
            js: root.join("js"),
            content: root.join("content"),
        }
    }

    fn globs(globs: &[&str]) -> Vec<GlobSet> {
        let mut builder = GlobSetBuilder::new();
        for glob in globs {
            builder.add(Glob::new(glob).unwrap());
        }
        vec![builder.build().unwrap()]
    }

    fn kind(watched: &[GlobSet], path: &str) -> Option<ChangeKind> {
        let ignore = StatiskIgnore::new(Path::new("/site")).unwrap();
        classify(&config(), &ignore, watched, Path::new(path)).map(|c| c.kind)
    }

    #[test]
    fn hardcoded_directories() {
        assert_eq!(
            kind(&[], "/site/content/pages/a.typ"),
            Some(ChangeKind::Content)
        );
        assert_eq!(
            kind(&[], "/site/templates/index.html"),
            Some(ChangeKind::Template)
        );
        assert_eq!(
            kind(&[], "/site/templates/_base.html"),
            Some(ChangeKind::Layout)
        );
        assert_eq!(
            kind(&[], "/site/templates/pages/[page].html"),
            Some(ChangeKind::Layout)
        );
        assert_eq!(kind(&[], "/site/css/styles.css"), Some(ChangeKind::CSS));
        assert_eq!(kind(&[], "/site/js/app.mjs"), Some(ChangeKind::JS));
        assert_eq!(
            kind(&[], "/site/public/robots.txt"),
            Some(ChangeKind::Public)
        );
    }

    #[test]
    fn unrelated_paths_are_ignored() {
        assert_eq!(kind(&[], "/site/templates/sitemap.xml"), None);
        assert_eq!(kind(&[], "/site/statisk.lua"), None);
        assert_eq!(kind(&[], "/elsewhere/css/styles.css"), None);
    }

    #[test]
    fn output_watch_sets_make_paths_reloadable() {
        let watched = globs(&["templates/sitemap.xml", "data/*.json"]);
        assert_eq!(
            kind(&watched, "/site/templates/sitemap.xml"),
            Some(ChangeKind::Watched)
        );
        assert_eq!(
            kind(&watched, "/site/data/posts.json"),
            Some(ChangeKind::Watched)
        );
    }

    #[test]
    fn out_dir_is_never_reloadable() {
        let watched = globs(&["**"]);
        assert_eq!(kind(&watched, "/site/_dist/index.html"), None);
    }

    #[test]
    fn repeated_events_for_an_untouched_file_are_dropped() {
        let file = std::env::temp_dir().join(format!("statisk-{}-fingerprint", std::process::id()));
        std::fs::write(&file, "one").unwrap();
        let mut fingerprints = Fingerprints::default();

        assert!(fingerprints.changed(&file));
        assert!(!fingerprints.changed(&file));

        std::fs::write(&file, "longer").unwrap();
        assert!(fingerprints.changed(&file));
        assert!(!fingerprints.changed(&file));

        std::fs::remove_file(&file).unwrap();
        assert!(fingerprints.changed(&file));
        assert!(!fingerprints.changed(&file));
    }

    #[test]
    fn seeded_files_only_count_once_they_change() {
        let root = std::env::temp_dir().join(format!("statisk-{}-seed", std::process::id()));
        let public = root.join("public");
        std::fs::create_dir_all(&public).unwrap();
        let file = public.join("robots.txt");
        std::fs::write(&file, "one").unwrap();

        let config = LuaConfig {
            root: root.clone(),
            out_dir: root.join("_dist"),
            templates: root.join("templates"),
            public: public.clone(),
            css: root.join("css"),
            js: root.join("js"),
            content: root.join("content"),
        };
        let mut fingerprints = Fingerprints::default();
        fingerprints.seed(&config);

        assert!(!fingerprints.changed(&file));
        assert!(!fingerprints.changed(&public));
        std::fs::write(&file, "longer").unwrap();
        assert!(fingerprints.changed(&file));

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn ignored_paths_are_not_reloadable() {
        let root = std::env::temp_dir().join(format!("statisk-{}-ignore", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(".gitignore"), "*.draft.typ\n").unwrap();
        std::fs::write(root.join(".statiskignore"), "!keep.draft.typ\nprivate/\n").unwrap();

        let config = LuaConfig {
            root: root.clone(),
            out_dir: root.join("_dist"),
            templates: root.join("templates"),
            public: root.join("public"),
            css: root.join("css"),
            js: root.join("js"),
            content: root.join("content"),
        };
        let ignore = StatiskIgnore::new(&root).unwrap();
        let kind = |path: &str| classify(&config, &ignore, &[], &root.join(path)).map(|c| c.kind);

        assert_eq!(kind("content/post.typ"), Some(ChangeKind::Content));
        assert_eq!(kind("content/post.draft.typ"), None);
        assert_eq!(kind("content/keep.draft.typ"), Some(ChangeKind::Content));
        assert_eq!(kind("public/private/notes.txt"), None);
        assert_eq!(kind("public/robots.txt"), Some(ChangeKind::Public));

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn paths_are_root_relative() {
        let ignore = StatiskIgnore::new(Path::new("/site")).unwrap();
        let change = classify(&config(), &ignore, &[], Path::new("/site/css/styles.css")).unwrap();
        assert_eq!(change.path, PathBuf::from("css/styles.css"));
    }
}
