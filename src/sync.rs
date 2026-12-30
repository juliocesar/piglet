//! Brings an index up to date with a Bookmarks file, doing nothing when the file has not changed.

use crate::chrome::{self, Source};
use crate::diff::diff;
use crate::model::{Bookmark, Changes, Fingerprint, KeyError, SourceError};
use crate::store::{Store, StoreError};
use std::path::Path;

/// Supplies the password of the browser's encrypted file. Only called when that file has to be read.
pub type Password<'a> = &'a dyn Fn() -> Result<Vec<u8>, KeyError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Unchanged,
    Synced {
        upserted: usize,
        removed: usize,
    },
    /// The newest bookmarks could not be read. The index has the last ones that could.
    Failed {
        error: SourceError,
        /// Unix milliseconds.
        last_synced: Option<i64>,
    },
}

/// Applies whatever changed since the last sync. `plain` is the browser's Bookmarks file, whether or not it still
/// updates that one.
pub fn sync(store: &mut Store, plain: &Path, now_ms: i64, password: Password) -> Result<Outcome, StoreError> {
    let source = chrome::current_source(plain);
    let outcome = sync_from(store, &source, now_ms, password)?;
    if source.encrypted && matches!(outcome, Outcome::Failed { .. }) {
        // An abandoned plain file is better than nothing, but older than an index that has seen the encrypted one.
        let encrypted = source.path.to_string_lossy();
        if store.synced_source()?.is_none_or(|synced| synced.path != encrypted) {
            let plain = Source {
                path: plain.to_owned(),
                encrypted: false,
            };
            sync_from(store, &plain, now_ms, password)?;
        }
    }
    Ok(outcome)
}

fn sync_from(store: &mut Store, source: &Source, now_ms: i64, password: Password) -> Result<Outcome, StoreError> {
    let current = match chrome::fingerprint(&source.path) {
        Ok(current) => current,
        Err(error) => return failed(store, error),
    };
    if store.synced_source()?.as_ref() == Some(&current) {
        return Ok(Outcome::Unchanged);
    }
    write_from(store, source, &current, now_ms, password, diff)
}

/// Rebuilds the full text index and writes every bookmark again, whether or not the file changed.
pub fn resync(store: &mut Store, plain: &Path, now_ms: i64, password: Password) -> Result<Outcome, StoreError> {
    let source = chrome::current_source(plain);
    let current = match chrome::fingerprint(&source.path) {
        Ok(current) => current,
        Err(error) => return failed(store, error),
    };
    // Comes first because writing a row updates the full text index, which fails when that index is damaged.
    store.rebuild_fts()?;
    write_from(store, &source, &current, now_ms, password, |old, new| Changes {
        upserted: new.to_vec(),
        removed: diff(old, new).removed,
    })
}

/// `current` must be taken before this reads the file. If Chrome replaces the file in between, the saved fingerprint
/// is then older than what was indexed, and the next sync looks again.
fn write_from(
    store: &mut Store,
    source: &Source,
    current: &Fingerprint,
    now_ms: i64,
    password: Password,
    plan: impl FnOnce(&[Bookmark], &[Bookmark]) -> Changes,
) -> Result<Outcome, StoreError> {
    let bookmarks = match chrome::read(source, password) {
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
