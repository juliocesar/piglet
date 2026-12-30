//! Reads Chrome's Bookmarks file into a flat list of bookmarks. Knows nothing about the index.
//!
//! Chrome also writes an encrypted copy, `EncryptedBookmarks2`, and has a mode that deletes the plain file and keeps
//! only that one (`BookmarkEncryptionStage` in Chromium). Both hold the same JSON.

use crate::decrypt::decrypt_json;
use crate::model::{Bookmark, Fingerprint, KeyError, Kind, MARK_END, MARK_START, SourceError};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

/// Chrome saves both files together, so a gap this long means it stopped writing the plain one.
const ABANDONED_AFTER: Duration = Duration::from_secs(60);

/// The file that holds a browser's newest bookmarks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub path: PathBuf,
    pub encrypted: bool,
}

#[derive(Deserialize)]
struct File {
    roots: Roots,
}

#[derive(Deserialize)]
struct Roots {
    bookmark_bar: Option<Node>,
    other: Option<Node>,
    synced: Option<Node>,
}

#[derive(Deserialize)]
struct Node {
    guid: String,
    id: String,
    name: String,
    #[serde(rename = "type")]
    kind: String,
    url: Option<String>,
    #[serde(default)]
    children: Vec<Node>,
    #[serde(default)]
    date_added: String,
    date_modified: Option<String>,
    date_last_used: Option<String>,
}

/// Needs no permission to read the file itself, so it works even when macOS blocks `read`.
pub fn fingerprint(path: &Path) -> Result<Fingerprint, SourceError> {
    let meta = fs::metadata(path).map_err(|err| source_error(path, &err))?;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .and_then(|elapsed| i64::try_from(elapsed.as_nanos()).ok())
        .unwrap_or(0);
    Ok(Fingerprint {
        path: path.to_string_lossy().into_owned(),
        mtime_ns,
        size: meta.len(),
    })
}

impl Source {
    /// Why the file cannot be read when its password is not available.
    pub fn locked_by(&self, err: KeyError) -> SourceError {
        match err {
            KeyError::Locked => SourceError::Locked(self.path.clone()),
            KeyError::Unknown => SourceError::Unsupported(self.path.clone()),
        }
    }
}

/// The encrypted file, when there is one, whether or not the plain one is still updated.
pub fn encrypted_source(plain: &Path) -> Option<Source> {
    let path = encrypted_copy(plain).filter(|path| path.exists())?;
    Some(Source { path, encrypted: true })
}

/// The plain file for as long as the browser updates it, because reading that one needs no password.
pub fn current_source(plain: &Path) -> Source {
    let saved = |path: &Path| fs::metadata(path).and_then(|meta| meta.modified());
    if let Some(encrypted) = encrypted_source(plain)
        && let Ok(encrypted_saved) = saved(&encrypted.path)
    {
        let abandoned = match saved(plain) {
            Ok(plain_saved) => encrypted_saved
                .duration_since(plain_saved)
                .is_ok_and(|gap| gap > ABANDONED_AFTER),
            Err(err) => err.kind() == ErrorKind::NotFound,
        };
        if abandoned {
            return encrypted;
        }
    }
    Source {
        path: plain.to_owned(),
        encrypted: false,
    }
}

/// Whether the file can be opened, without reading it.
pub fn check_readable(path: &Path) -> Result<(), SourceError> {
    fs::File::open(path).map(drop).map_err(|err| source_error(path, &err))
}

/// `None` for files Chrome does not pair with an encrypted one, such as a backup passed by hand.
fn encrypted_copy(path: &Path) -> Option<PathBuf> {
    (path.file_name()? == "Bookmarks").then(|| path.with_file_name("EncryptedBookmarks2"))
}

/// Every bookmark and folder in the file, parents before children, with one entry per guid.
/// Asks for the password only when the file is encrypted and could be read.
pub fn read(
    source: &Source,
    password: impl FnOnce() -> Result<Vec<u8>, KeyError>,
) -> Result<Vec<Bookmark>, SourceError> {
    let path = || source.path.clone();
    let mut json = fs::read(&source.path).map_err(|err| source_error(&source.path, &err))?;
    if source.encrypted {
        let password = password().map_err(|err| source.locked_by(err))?;
        json = decrypt_json(&json, &password).ok_or_else(|| SourceError::Undecryptable(path()))?;
    }
    let file: File = serde_json::from_slice(&json).map_err(|err| SourceError::Invalid(path(), err.to_string()))?;

    let mut flat = Vec::new();
    let roots = [
        ("bookmark_bar", file.roots.bookmark_bar),
        ("other", file.roots.other),
        ("synced", file.roots.synced),
    ];
    for (key, root) in roots {
        if let Some(root) = root {
            let own_guid = root.guid.clone();
            flatten(root, key.to_owned(), own_guid, &mut flat);
        }
    }
    Ok(last_per_guid(flat))
}

fn flatten(node: Node, path: String, parent_guid: String, out: &mut Vec<Bookmark>) {
    // The index only holds urls and folders. Skip kinds Chrome may add rather than fail the whole file.
    let Some(kind) = Kind::parse(&node.kind) else { return };
    out.push(Bookmark {
        guid: node.guid.clone(),
        id: node.id,
        name: without_marks(node.name),
        kind,
        url: node.url.map(without_marks),
        parent_guid,
        path: path.clone(),
        date_added: node.date_added,
        date_modified: node.date_modified,
        date_last_used: node.date_last_used,
    });
    for child in node.children {
        let child_path = format!("{path}/{}", without_marks(child.name.clone()));
        flatten(child, child_path, node.guid.clone(), out);
    }
}

fn without_marks(mut text: String) -> String {
    text.retain(|c| c != MARK_START && c != MARK_END);
    text
}

/// A repeated guid would otherwise look like a change on every sync.
fn last_per_guid(bookmarks: Vec<Bookmark>) -> Vec<Bookmark> {
    let mut slots: HashMap<String, usize> = HashMap::with_capacity(bookmarks.len());
    let mut unique: Vec<Bookmark> = Vec::with_capacity(bookmarks.len());
    for bookmark in bookmarks {
        if let Some(&slot) = slots.get(&bookmark.guid) {
            unique[slot] = bookmark;
        } else {
            slots.insert(bookmark.guid.clone(), unique.len());
            unique.push(bookmark);
        }
    }
    unique
}

fn source_error(path: &Path, err: &io::Error) -> SourceError {
    match err.kind() {
        ErrorKind::NotFound => SourceError::Missing(path.to_owned()),
        // Covers both EPERM, which macOS privacy controls return, and EACCES, which file modes return.
        ErrorKind::PermissionDenied => SourceError::Blocked(path.to_owned()),
        _ => SourceError::Io(path.to_owned(), err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::source_error;
    use crate::model::SourceError;
    use std::io;
    use std::path::Path;

    #[test]
    fn both_permission_errors_mean_blocked() {
        let (eperm, eacces) = (1, 13);
        for code in [eperm, eacces] {
            let err = source_error(Path::new("/x"), &io::Error::from_raw_os_error(code));
            assert_eq!(err, SourceError::Blocked("/x".into()));
        }
    }
}
