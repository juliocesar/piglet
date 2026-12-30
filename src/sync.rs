//! Brings an index up to date with a Bookmarks file, doing nothing when the file has not changed.

use crate::chrome;
use crate::diff::diff;
use crate::model::{Bookmark, Changes, Fingerprint, SourceError};
use crate::store::{Store, StoreError};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Unchanged,
    Synced {
        upserted: usize,
        removed: usize,
    },
    /// The file could not be read. The index is as the last sync left it.
    Failed {
        error: SourceError,
        /// Unix milliseconds.
        last_synced: Option<i64>,
    },
}

/// Applies whatever changed in the file since the last sync.
pub fn sync(store: &mut Store, source: &Path, now_ms: i64) -> Result<Outcome, StoreError> {
    let current = match chrome::fingerprint(source) {
        Ok(current) => current,
        Err(error) => return failed(store, error),
    };
    if store.synced_source()?.as_ref() == Some(&current) {
        return Ok(Outcome::Unchanged);
    }
    write_from(store, source, &current, now_ms, diff)
}

/// Rebuilds the full text index and writes every bookmark again, whether or not the file changed.
pub fn resync(store: &mut Store, source: &Path, now_ms: i64) -> Result<Outcome, StoreError> {
    let current = match chrome::fingerprint(source) {
        Ok(current) => current,
        Err(error) => return failed(store, error),
    };
    // Comes first because writing a row updates the full text index, which fails when that index is damaged.
    store.rebuild_fts()?;
    write_from(store, source, &current, now_ms, |old, new| Changes {
        upserted: new.to_vec(),
        removed: diff(old, new).removed,
    })
}

/// `current` must be taken before this reads the file. If Chrome replaces the file in between, the saved fingerprint
/// is then older than what was indexed, and the next sync looks again.
fn write_from(
    store: &mut Store,
    source: &Path,
    current: &Fingerprint,
    now_ms: i64,
    plan: impl FnOnce(&[Bookmark], &[Bookmark]) -> Changes,
) -> Result<Outcome, StoreError> {
    let bookmarks = match chrome::read(source) {
        Ok(bookmarks) => bookmarks,
        Err(error) => return failed(store, error),
    };
    let changes = store.update(current, now_ms, |old| plan(old, &bookmarks))?;
    Ok(Outcome::Synced {
        upserted: changes.upserted.len(),
        removed: changes.removed.len(),
    })
}

fn failed(store: &Store, error: SourceError) -> Result<Outcome, StoreError> {
    Ok(Outcome::Failed {
        error,
        last_synced: store.synced_at()?,
    })
}
