//! Reading Bookmarks files, whole, partial and broken.

mod common;

use common::{PASSWORD, TempDir, encrypt, file, folder, url, write_source};
use piglet::chrome::{self, Source};
use piglet::model::{Bookmark, KeyError, Kind, SourceError};
use serde_json::json;
use std::fs;
use std::path::Path;
use std::time::Duration;

/// Reads a plain file, which must never ask for a password.
fn read(path: &Path) -> Result<Vec<Bookmark>, SourceError> {
    let source = Source {
        path: path.to_owned(),
        encrypted: false,
    };
    chrome::read(&source, || panic!("asked for a password"))
}

#[test]
fn flattens_with_paths_and_parents() {
    let dir = TempDir::new();
    let source = dir.join("Bookmarks");
    write_source(
        &source,
        &file(vec![folder(
            "f1",
            "Dev/Web",
            vec![url("u1", "Grid / Flex", "https://a.test", 5)],
        )]),
    );
    let all = read(&source).expect("read");
    let find = |guid: &str| all.iter().find(|b| b.guid == guid).expect("present");

    assert_eq!(all.len(), 4);
    assert_eq!(find("other").path, "other");
    assert_eq!(find("other").parent_guid, "other");
    assert_eq!(find("f1").kind, Kind::Folder);
    assert_eq!(find("u1").path, "other/Dev/Web/Grid / Flex");
    assert_eq!(find("u1").parent_guid, "f1");
    assert_eq!(find("u1").url.as_deref(), Some("https://a.test"));
    assert_eq!(find("u1").date_modified, None);
}

#[test]
fn accepts_missing_roots_and_unknown_fields_and_kinds() {
    let dir = TempDir::new();
    let source = dir.join("Bookmarks");
    write_source(&source, &json!({ "roots": {}, "sync_metadata": "x" }));
    assert_eq!(read(&source), Ok(vec![]));

    let mut odd = url("u1", "Odd", "https://a.test", 0);
    odd["type"] = json!("separator");
    write_source(&source, &file(vec![odd, url("u2", "Fine", "https://b.test", 0)]));
    let guids: Vec<String> = read(&source).expect("read").into_iter().map(|b| b.guid).collect();
    assert_eq!(guids, ["bar", "other", "u2"]);
}

#[test]
fn strips_highlight_markers_and_keeps_the_last_of_a_repeated_guid() {
    let dir = TempDir::new();
    let source = dir.join("Bookmarks");
    write_source(
        &source,
        &file(vec![
            url("u1", "First", "https://a.test", 0),
            url("u1", "Se\u{2}cond\u{3}", "https://b.test/\u{2}", 0),
        ]),
    );
    let all = read(&source).expect("read");
    let same: Vec<_> = all.iter().filter(|b| b.guid == "u1").collect();
    assert_eq!(same.len(), 1);
    assert_eq!(same[0].name, "Second");
    assert_eq!(same[0].path, "other/Second");
    assert_eq!(same[0].url.as_deref(), Some("https://b.test/"));
}

/// Sets a file's saved time to some seconds after the source's.
fn save_after(source: &Path, path: &Path, seconds: u64) {
    let saved = fs::metadata(source).and_then(|meta| meta.modified()).expect("modified");
    let handle = fs::OpenOptions::new().write(true).open(path).expect("open");
    handle
        .set_modified(saved + Duration::from_secs(seconds))
        .expect("set modified time");
}

#[test]
fn uses_the_plain_file_until_the_browser_abandons_it() {
    let dir = TempDir::new();
    let (plain, encrypted) = (dir.join("Bookmarks"), dir.join("EncryptedBookmarks2"));
    write_source(&plain, &file(vec![]));
    let uses_encrypted = || {
        let source = chrome::current_source(&plain);
        assert_eq!(source.path, if source.encrypted { &encrypted } else { &plain }.clone());
        source.encrypted
    };
    assert!(!uses_encrypted(), "no encrypted copy");

    fs::write(&encrypted, encrypt("{}", PASSWORD)).expect("write");
    save_after(&plain, &encrypted, 2);
    assert!(!uses_encrypted(), "saved together");
    save_after(&plain, &encrypted, 61);
    assert!(uses_encrypted(), "plain file left behind");
    fs::remove_file(&plain).expect("remove");
    assert!(uses_encrypted(), "plain file deleted");

    let backup = chrome::current_source(&dir.join("Bookmarks.bak"));
    assert!(!backup.encrypted, "only a file named Bookmarks has an encrypted copy");
}

#[test]
fn reads_the_same_bookmarks_from_either_file() {
    let dir = TempDir::new();
    let (plain, encrypted) = (dir.join("Bookmarks"), dir.join("EncryptedBookmarks2"));
    let content = file(vec![url("u1", "Eleição", "https://a.test", 0)]);
    write_source(&plain, &content);
    fs::write(&encrypted, encrypt(&content.to_string(), PASSWORD)).expect("write");
    let source = chrome::encrypted_source(&plain).expect("encrypted copy");

    assert_eq!(chrome::read(&source, || Ok(PASSWORD.to_vec())), read(&plain));
    for (password, expected) in [
        (Err(KeyError::Locked), SourceError::Locked(encrypted.clone())),
        (Err(KeyError::Unknown), SourceError::Unsupported(encrypted.clone())),
        (Ok(b"wrong".to_vec()), SourceError::Undecryptable(encrypted.clone())),
    ] {
        assert_eq!(chrome::read(&source, || password), Err(expected));
    }
}

#[test]
fn tells_missing_from_invalid() {
    let dir = TempDir::new();
    let source = dir.join("Bookmarks");
    assert_eq!(chrome::fingerprint(&source), Err(SourceError::Missing(source.clone())));
    assert_eq!(read(&source), Err(SourceError::Missing(source.clone())));
    fs::write(&source, "{ not json").expect("write");
    assert!(matches!(read(&source), Err(SourceError::Invalid(..))));
}
