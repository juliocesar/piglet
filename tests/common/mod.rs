//! Invented bookmarks and temp folders for the tests. Never put real bookmarks here: this repo is public.
#![allow(dead_code)]

use piglet::model::{Bookmark, Kind};
use piglet::store::Store;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A folder that is deleted when the test ends.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> TempDir {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("piglet-test-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        TempDir(dir)
    }

    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Chrome's date text for a number of seconds after 2025-01-01 00:00:00 UTC.
pub fn date(seconds: i64) -> String {
    ((1_735_689_600 + 11_644_473_600 + seconds) * 1_000_000).to_string()
}

pub fn url(guid: &str, name: &str, url: &str, added: i64) -> Value {
    json!({ "guid": guid, "id": guid, "name": name, "type": "url", "url": url, "date_added": date(added),
            "date_last_used": "0" })
}

pub fn folder(guid: &str, name: &str, children: Vec<Value>) -> Value {
    json!({ "guid": guid, "id": guid, "name": name, "type": "folder", "children": children, "date_added": date(0),
            "date_modified": "0", "date_last_used": "0" })
}

/// A Bookmarks file with these children under "Other Bookmarks" and an empty bar. There is no `synced` root.
pub fn file(children: Vec<Value>) -> Value {
    json!({ "checksum": "x", "version": 1, "roots": {
        "bookmark_bar": folder("bar", "Bookmarks Bar", vec![]),
        "other": folder("other", "Other Bookmarks", children),
    }})
}

/// Writes a Bookmarks file, always with a modified time no earlier write to it had.
pub fn write_source(path: &Path, content: &Value) {
    fs::write(path, content.to_string()).expect("write source");
    let tick = COUNTER.fetch_add(1, Ordering::Relaxed);
    let handle = fs::OpenOptions::new().write(true).open(path).expect("open source");
    handle
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + tick))
        .expect("set modified time");
}

pub fn bookmark(guid: &str, name: &str, address: &str, added: i64) -> Bookmark {
    Bookmark {
        guid: guid.to_owned(),
        id: guid.to_owned(),
        name: name.to_owned(),
        kind: Kind::Url,
        url: Some(address.to_owned()),
        parent_guid: "other".to_owned(),
        path: format!("other/{name}"),
        date_added: date(added),
        date_modified: None,
        date_last_used: None,
    }
}

pub fn fts_count(store: &Store, query: &str) -> i64 {
    store
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM bookmarks_fts WHERE bookmarks_fts MATCH ?1",
            [query],
            |row| row.get(0),
        )
        .expect("count fts hits")
}

/// Fails when the full text index disagrees with the bookmarks table.
pub fn assert_fts_intact(store: &Store) {
    store
        .connection()
        .execute_batch("INSERT INTO bookmarks_fts(bookmarks_fts, rank) VALUES('integrity-check', 1)")
        .expect("fts integrity check");
}

pub const PASSWORD: &[u8] = b"oink oink";

/// Encrypts the way a Chromium browser does.
pub fn encrypt(content: &str, password: &[u8]) -> Vec<u8> {
    use cbc::cipher::block_padding::Pkcs7;
    use cbc::cipher::{BlockModeEncrypt, KeyIvInit};

    let mut key = [0; 16];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, b"saltysalt", 1003, &mut key);
    let body = cbc::Encryptor::<aes::Aes128>::new(&key.into(), &[b' '; 16].into())
        .encrypt_padded_vec::<Pkcs7>(content.as_bytes());
    [b"v10".as_slice(), &body].concat()
}
