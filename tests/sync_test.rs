//! Keeping an index in step with a file that changes, disappears or cannot be read.

mod common;

use common::{PASSWORD, TempDir, assert_fts_intact, encrypt, file, folder, fts_count, url, write_source};
use piglet::model::{KeyError, SourceError};
use piglet::paths;
use piglet::store::Store;
use piglet::sync::{Outcome, resync, sync};
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

/// Plain files, and files that did not change, must never lead to a password being read.
fn no_password() -> Result<Vec<u8>, KeyError> {
    panic!("asked for a password")
}

fn password() -> Result<Vec<u8>, KeyError> {
    Ok(PASSWORD.to_vec())
}

fn locked() -> Result<Vec<u8>, KeyError> {
    Err(KeyError::Locked)
}

struct Setup {
    dir: TempDir,
    source: PathBuf,
    store: Store,
}

fn setup(content: &Value) -> Setup {
    let dir = TempDir::new();
    let source = dir.join("Bookmarks");
    write_source(&source, content);
    let store = Store::open(&dir.join("index.db")).expect("open");
    Setup { dir, source, store }
}

impl Setup {
    fn sync(&mut self) -> Outcome {
        sync(&mut self.store, &self.source, 1000, &no_password).expect("sync")
    }

    fn change(&mut self, content: &Value) -> Outcome {
        write_source(&self.source, content);
        self.sync()
    }

    fn path_of(&self, guid: &str) -> String {
        let all = self.store.load().expect("load");
        all.into_iter().find(|b| b.guid == guid).expect("indexed").path
    }
}

fn synced(upserted: usize, removed: usize) -> Outcome {
    Outcome::Synced { upserted, removed }
}

#[test]
fn applies_only_what_changed() {
    let pig = || url("u1", "Pig", "https://pig.test", 1);
    let cow = || url("u2", "Cow", "https://cow.test", 2);
    let mut s = setup(&file(vec![pig()]));
    assert_eq!(s.sync(), synced(3, 0), "first sync");
    assert_eq!(s.change(&file(vec![pig(), cow()])), synced(1, 0), "add");
    let boar = url("u1", "Boar", "https://pig.test", 1);
    assert_eq!(s.change(&file(vec![boar.clone(), cow()])), synced(1, 0), "edit");
    assert_eq!(fts_count(&s.store, "\"pig\" AND name:\"pig\""), 0);
    let moved = file(vec![folder("f1", "Farm", vec![boar]), cow()]);
    assert_eq!(s.change(&moved), synced(2, 0), "move");
    assert_eq!(s.path_of("u1"), "other/Farm/Boar");
    assert_eq!(s.change(&file(vec![cow()])), synced(0, 2), "delete");
    assert_eq!(fts_count(&s.store, "boar"), 0);
    assert_fts_intact(&s.store);
}

#[test]
fn an_unchanged_file_writes_nothing() {
    let mut s = setup(&file(vec![url("u1", "Pig", "https://pig.test", 1)]));
    s.sync();
    s.store = Store::open(&s.dir.join("index.db")).expect("reopen");
    assert_eq!(s.sync(), Outcome::Unchanged);
    assert_eq!(s.store.connection().total_changes(), 0);
}

#[test]
fn renaming_a_folder_updates_everything_under_it() {
    let tree = |name: &str| {
        file(vec![folder(
            "f1",
            name,
            vec![folder("f2", "Inner", vec![url("u1", "Pig", "https://pig.test", 1)])],
        )])
    };
    let mut s = setup(&tree("Old"));
    s.sync();
    assert_eq!(s.change(&tree("New")), synced(3, 0));
    assert_eq!(s.path_of("u1"), "other/New/Inner/Pig");
    assert_eq!(fts_count(&s.store, "old"), 0);
    assert_fts_intact(&s.store);
}

#[test]
fn a_blocked_file_leaves_the_index_alone() {
    let mut s = setup(&file(vec![url("u1", "Pig", "https://pig.test", 1)]));
    s.sync();
    let before = s.store.synced_source().expect("source");
    write_source(&s.source, &file(vec![]));
    fs::set_permissions(&s.source, fs::Permissions::from_mode(0o000)).expect("chmod");

    let outcome = sync(&mut s.store, &s.source, 2000, &no_password).expect("sync");
    assert_eq!(
        outcome,
        Outcome::Failed {
            error: SourceError::Blocked(s.source.clone()),
            last_synced: Some(1000)
        }
    );
    assert_eq!(s.store.load().expect("load").len(), 3);
    assert_eq!(s.store.synced_source().expect("source"), before);

    fs::set_permissions(&s.source, fs::Permissions::from_mode(0o600)).expect("chmod");
    assert_eq!(s.sync(), synced(0, 1), "catches up once access is back");
}

#[test]
fn an_invalid_or_missing_file_leaves_the_index_alone() {
    let mut s = setup(&file(vec![url("u1", "Pig", "https://pig.test", 1)]));
    s.sync();
    fs::write(&s.source, "{\"roots\": {").expect("write");
    assert!(matches!(
        s.sync(),
        Outcome::Failed {
            error: SourceError::Invalid(..),
            ..
        }
    ));
    fs::remove_file(&s.source).expect("remove");
    assert!(matches!(
        s.sync(),
        Outcome::Failed {
            error: SourceError::Missing(..),
            ..
        }
    ));
    assert_eq!(s.store.load().expect("load").len(), 3);
}

#[test]
fn resync_repairs_an_index_that_claims_to_be_current() {
    let mut s = setup(&file(vec![url("u1", "Pig", "https://pig.test", 1)]));
    s.sync();
    s.store
        .connection()
        .execute_batch("UPDATE bookmarks SET name = 'Wrong' WHERE guid = 'u1'; DELETE FROM bookmarks_fts_data")
        .expect("damage");
    assert_eq!(s.sync(), Outcome::Unchanged);
    assert_eq!(
        resync(&mut s.store, &s.source, 2000, &no_password).expect("resync"),
        synced(3, 0)
    );
    assert_eq!(fts_count(&s.store, "name:pig"), 1);
    assert_fts_intact(&s.store);
}

#[test]
fn two_files_use_two_indexes() {
    let dir = TempDir::new();
    for name in ["One", "Two"] {
        let source = dir.join(name);
        write_source(&source, &file(vec![url("u1", name, "https://a.test", 1)]));
        let mut store = Store::open(&paths::index_for(dir.path(), &source)).expect("open");
        assert_eq!(
            sync(&mut store, &source, 1000, &no_password).expect("sync"),
            synced(3, 0)
        );
    }
    let store = Store::open(&paths::index_for(dir.path(), &dir.join("One"))).expect("open");
    assert_eq!((fts_count(&store, "one"), fts_count(&store, "two")), (1, 0));
}

impl Setup {
    /// Saves only the encrypted file, as if the browser stopped updating the plain one years ago.
    fn save_encrypted(&self, content: &Value) -> PathBuf {
        let path = self.dir.join("EncryptedBookmarks2");
        fs::write(&path, encrypt(&content.to_string(), PASSWORD)).expect("write");
        path
    }

    fn sync_with(&mut self, password: &dyn Fn() -> Result<Vec<u8>, KeyError>) -> Outcome {
        sync(&mut self.store, &self.source, 2000, password).expect("sync")
    }

    fn names(&self) -> Vec<String> {
        let all = self.store.load().expect("load");
        let mut names: Vec<String> = all.into_iter().filter(|b| b.url.is_some()).map(|b| b.name).collect();
        names.sort();
        names
    }
}

fn pigs(names: &[&str]) -> Value {
    file(
        names
            .iter()
            .map(|name| url(name, name, "https://pig.test", 1))
            .collect(),
    )
}

#[test]
fn switches_to_the_encrypted_file_without_rewriting_the_index() {
    let mut s = setup(&pigs(&["Pig"]));
    s.sync();
    s.save_encrypted(&pigs(&["Pig"]));
    assert_eq!(s.sync_with(&password), synced(0, 0), "same bookmarks");
    s.save_encrypted(&pigs(&["Pig", "Boar"]));
    assert_eq!(s.sync_with(&password), synced(1, 0));
    assert_eq!(s.sync_with(&no_password), Outcome::Unchanged);
    fs::remove_file(&s.source).expect("remove");
    assert_eq!(s.sync_with(&no_password), Outcome::Unchanged, "plain file deleted");
    assert_eq!(
        resync(&mut s.store, &s.source, 3000, &password).expect("resync"),
        synced(4, 0)
    );
}

#[test]
fn a_locked_file_never_brings_back_an_older_plain_one() {
    let mut s = setup(&pigs(&["Old pig"]));
    let encrypted = s.save_encrypted(&pigs(&["Old pig", "New pig"]));
    s.sync_with(&password);
    s.save_encrypted(&pigs(&["Old pig", "New pig", "Newest pig"]));
    let outcome = s.sync_with(&locked);
    assert_eq!(
        outcome,
        Outcome::Failed {
            error: SourceError::Locked(encrypted),
            last_synced: Some(2000)
        }
    );
    assert_eq!(s.names(), ["New pig", "Old pig"]);
    s.sync_with(&password);
    assert_eq!(
        s.names(),
        ["New pig", "Newest pig", "Old pig"],
        "catches up once unlocked"
    );
}

#[test]
fn a_locked_file_falls_back_to_the_plain_one_when_nothing_newer_was_indexed() {
    let mut s = setup(&pigs(&["Old pig"]));
    s.save_encrypted(&pigs(&["Old pig", "New pig"]));
    for password in [&locked as &dyn Fn() -> _, &|| Err(KeyError::Unknown), &|| {
        Ok(b"wrong".to_vec())
    }] {
        assert!(matches!(s.sync_with(password), Outcome::Failed { .. }));
        assert_eq!(s.names(), ["Old pig"]);
    }
}
