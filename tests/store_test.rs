//! The index file: creation, adoption of older ones, and full text entries that follow the rows.

mod common;

use common::{TempDir, assert_fts_intact, bookmark, date, fts_count};
use piglet::model::{Bookmark, Changes, Fingerprint};
use piglet::store::{Store, StoreError};
use rusqlite::Connection;

/// The schema exactly as piglet 0.1 created it.
const NODE_SCHEMA: &str = include_str!("node_schema.sql");

fn upsert(store: &mut Store, bookmarks: &[Bookmark]) {
    let source = Fingerprint {
        path: "/x".to_owned(),
        mtime_ns: 1,
        size: 2,
    };
    store
        .update(&source, 1000, |_| Changes {
            upserted: bookmarks.to_vec(),
            removed: vec![],
        })
        .expect("update");
}

#[test]
fn stores_rows_and_where_they_came_from() {
    let dir = TempDir::new();
    let mut store = Store::open(&dir.join("deep/er/index.db")).expect("open");
    assert_eq!(store.synced_source().expect("source"), None);
    assert_eq!(store.synced_at().expect("synced at"), None);

    let pig = bookmark("a", "Pig facts", "https://pig.test", 7);
    upsert(&mut store, std::slice::from_ref(&pig));
    assert_eq!(store.load().expect("load"), [pig]);
    assert_eq!(store.synced_at().expect("synced at"), Some(1000));
    assert_eq!(
        store.synced_source().expect("source").map(|s| (s.mtime_ns, s.size)),
        Some((1, 2))
    );
    let stats = store.stats().expect("stats");
    assert_eq!((stats.total, stats.urls, stats.folders), (1, 1, 0));
    assert_eq!(stats.newest, Some(date(7)));
}

#[test]
fn a_rename_leaves_no_trace_of_the_old_name() {
    let dir = TempDir::new();
    let mut store = Store::open(&dir.join("index.db")).expect("open");
    upsert(&mut store, &[bookmark("a", "Walrus", "https://a.test", 0)]);
    upsert(&mut store, &[bookmark("a", "Penguin", "https://a.test", 0)]);
    assert_eq!(fts_count(&store, "walrus"), 0);
    assert_eq!(fts_count(&store, "penguin"), 1);
    assert_fts_intact(&store);
}

#[test]
fn adopts_a_node_index_and_clears_its_stale_entries() {
    let dir = TempDir::new();
    let path = dir.join("index.db");
    let old = Connection::open(&path).expect("open");
    old.execute_batch(NODE_SCHEMA).expect("schema");
    for name in ["Walrus", "Penguin"] {
        old.execute(
            "INSERT OR REPLACE INTO bookmarks VALUES ('a', '1', ?1, 'url', 'https://a.test', 'other', 'other/' || ?1,
             '1', NULL, NULL)",
            [name],
        )
        .expect("insert");
    }
    let stale = |conn: &Connection| -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM bookmarks_fts WHERE bookmarks_fts MATCH 'walrus'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(-1)
    };
    assert_ne!(stale(&old), 0, "the stale entry this test is about is missing");
    drop(old);

    let store = Store::open(&path).expect("adopt");
    let names: Vec<String> = store.load().expect("load").into_iter().map(|b| b.name).collect();
    assert_eq!(names, ["Penguin"]);
    assert_eq!(fts_count(&store, "walrus"), 0);
    assert_fts_intact(&store);
}

#[test]
fn recreates_an_index_with_an_unknown_version() {
    let dir = TempDir::new();
    let path = dir.join("index.db");
    let mut store = Store::open(&path).expect("open");
    upsert(&mut store, &[bookmark("a", "Walrus", "https://a.test", 0)]);
    store
        .connection()
        .execute_batch("PRAGMA user_version = 99")
        .expect("set version");
    drop(store);

    let store = Store::open(&path).expect("reopen");
    assert_eq!(store.load().expect("load"), []);
    assert_eq!(store.synced_source().expect("source"), None);
    assert_fts_intact(&store);
}

#[test]
fn refuses_a_database_that_is_not_an_index() {
    let dir = TempDir::new();
    let path = dir.join("other.db");
    let other = Connection::open(&path).expect("open");
    other
        .execute_batch("CREATE TABLE bookmarks (x); PRAGMA user_version = 7")
        .expect("create");
    assert!(matches!(Store::open(&path), Err(StoreError::NotAnIndex)));
    other
        .execute_batch("INSERT INTO bookmarks VALUES (1)")
        .expect("table is still there");
}
