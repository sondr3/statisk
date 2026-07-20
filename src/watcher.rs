use std::{path::PathBuf, time::Duration};

use ahash::HashSet;
use anyhow::Result;
use notify::{EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use tokio::sync::{mpsc, mpsc::Receiver};

use crate::statisk_config::SitePaths;

#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[allow(clippy::upper_case_acronyms)]
pub enum ChangeKind {
    CSS,
    JS,
    Template,
    Content,
    Public,
}

impl From<&str> for ChangeKind {
    fn from(value: &str) -> Self {
        match value {
            "css" => Self::CSS,
            "js" | "cjs" | "mjs" => Self::JS,
            "typ" => Self::Content,
            "html" => Self::Template,
            _ => Self::Public,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Ord, PartialOrd, Hash)]
pub struct Change {
    pub path: PathBuf,
    pub kind: ChangeKind,
}

impl From<&PathBuf> for Change {
    fn from(value: &PathBuf) -> Self {
        Self {
            path: value.to_owned(),
            kind: ChangeKind::from(value.extension().and_then(|x| x.to_str()).unwrap_or("")),
        }
    }
}

pub struct ChangeSet(pub HashSet<Change>);

pub fn watcher(
    paths: &SitePaths,
) -> Result<(
    Debouncer<RecommendedWatcher, RecommendedCache>,
    Receiver<ChangeSet>,
)> {
    let root = paths.root.clone();
    let paths = paths.clone();
    let (tx, rx) = mpsc::channel(16);
    let mut debouncer = new_debouncer(
        Duration::from_millis(250),
        None,
        move |res: DebounceEventResult| match res {
            Ok(events) => {
                let changes: HashSet<_> = events
                    .iter()
                    .filter_map(|f| match f.kind {
                        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_) => Some(
                            f.paths
                                .iter()
                                .filter(|p| paths.is_reloadable(p))
                                .map(Change::from),
                        ),
                        _ => None,
                    })
                    .flatten()
                    .collect();

                let _ = tx.blocking_send(ChangeSet(changes));
            }
            Err(errs) => tracing::error!("watcher error: {errs:?}"),
        },
    )?;
    debouncer.watch(&root, RecursiveMode::Recursive)?;
    Ok((debouncer, rx))
}
