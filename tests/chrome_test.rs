//! Reading Bookmarks files, whole, partial and broken.

mod common;

use common::{TempDir, file, folder, url, write_source};
use piglet::chrome;
use piglet::model::{Kind, SourceError};
use serde_json::json;
use std::fs;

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
fn tells_missing_from_invalid() {
    let dir = TempDir::new();
    let source = dir.join("Bookmarks");
    assert_eq!(chrome::fingerprint(&source), Err(SourceError::Missing(source.clone())));
    assert_eq!(chrome::read(&source), Err(SourceError::Missing(source.clone())));
    fs::write(&source, "{ not json").expect("write");
    assert!(matches!(chrome::read(&source), Err(SourceError::Invalid(..))));
}
