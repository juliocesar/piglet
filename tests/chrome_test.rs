//! Reading Bookmarks files, whole, partial and broken.

mod common;

use common::{TempDir, file, folder, url, write_source};
use piglet::chrome;
use piglet::model::{Kind, SourceError};
use serde_json::json;
use std::fs;
use std::time::Duration;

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
    let all = chrome::read(&source).expect("read");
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
    assert_eq!(chrome::read(&source), Ok(vec![]));

    let mut odd = url("u1", "Odd", "https://a.test", 0);
    odd["type"] = json!("separator");
    write_source(&source, &file(vec![odd, url("u2", "Fine", "https://b.test", 0)]));
    let guids: Vec<String> = chrome::read(&source)
        .expect("read")
        .into_iter()
        .map(|b| b.guid)
        .collect();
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
    let all = chrome::read(&source).expect("read");
    let same: Vec<_> = all.iter().filter(|b| b.guid == "u1").collect();
    assert_eq!(same.len(), 1);
    assert_eq!(same[0].name, "Second");
    assert_eq!(same[0].path, "other/Second");
    assert_eq!(same[0].url.as_deref(), Some("https://b.test/"));
}

#[test]
fn notices_when_chrome_only_updates_the_encrypted_copy() {
    let dir = TempDir::new();
    let (source, encrypted) = (dir.join("Bookmarks"), dir.join("EncryptedBookmarks2"));
    write_source(&source, &file(vec![]));
    assert_eq!(chrome::check(&source), Ok(()), "no encrypted copy");

    let saved = fs::metadata(&source)
        .and_then(|meta| meta.modified())
        .expect("modified");
    fs::write(&encrypted, "v10").expect("write");
    let save_encrypted = |minutes: u64| {
        let handle = fs::OpenOptions::new().write(true).open(&encrypted).expect("open");
        handle
            .set_modified(saved + Duration::from_secs(minutes * 60))
            .expect("set modified time");
    };
    save_encrypted(1);
    assert_eq!(chrome::check(&source), Ok(()), "saved together");
    save_encrypted(61);
    assert_eq!(chrome::check(&source), Err(SourceError::Superseded(source.clone())));
    assert!(chrome::read(&source).is_ok(), "what is left is still readable");

    fs::remove_file(&source).expect("remove");
    assert_eq!(
        chrome::fingerprint(&source),
        Err(SourceError::Superseded(source.clone()))
    );
    let backup = dir.join("Bookmarks.bak");
    assert_eq!(chrome::fingerprint(&backup), Err(SourceError::Missing(backup.clone())));
}

#[test]
fn tells_missing_from_invalid() {
    let dir = TempDir::new();
    let source = dir.join("Bookmarks");
    assert_eq!(chrome::fingerprint(&source), Err(SourceError::Missing(source.clone())));
    assert_eq!(chrome::read(&source), Err(SourceError::Missing(source.clone())));
    fs::write(&source, "{ not json").expect("write");
    assert!(matches!(chrome::read(&source), Err(SourceError::Invalid(..))));
}
