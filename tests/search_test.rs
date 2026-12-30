//! Which bookmarks a query finds, and in what order.

mod common;

use common::{TempDir, bookmark};
use piglet::model::{Bookmark, Changes, Fingerprint, Order};
use piglet::search::{Results, search};
use piglet::store::Store;

struct Index {
    store: Store,
    _dir: TempDir,
}

fn index(bookmarks: &[Bookmark]) -> Index {
    let dir = TempDir::new();
    let mut store = Store::open(&dir.join("index.db")).expect("open");
    let source = Fingerprint {
        path: "/x".to_owned(),
        mtime_ns: 1,
        size: 1,
    };
    store
        .update(&source, 1, |_| Changes {
            upserted: bookmarks.to_vec(),
            removed: vec![],
        })
        .expect("update");
    Index { store, _dir: dir }
}

impl Index {
    fn search(&self, query: &str, order: Order) -> Results {
        search(&self.store, query, order).expect("search")
    }

    fn guids(&self, query: &str) -> Vec<String> {
        self.search(query, Order::Date)
            .hits
            .into_iter()
            .map(|h| h.guid)
            .collect()
    }
}

#[test]
fn an_exact_match_suppresses_newer_similar_ones() {
    let index = index(&[
        bookmark("exact", "Learn react", "https://a.test", 1),
        bookmark("similar", "Learn reach", "https://b.test", 2),
    ]);
    let results = index.search("react", Order::Date);
    assert!(!results.similar);
    assert_eq!(index.guids("react"), ["exact"]);
}

#[test]
fn similar_matches_prefer_fewer_edits_then_newer() {
    let index = index(&[
        bookmark("old", "React one", "https://a.test", 1),
        bookmark("new", "React two", "https://b.test", 2),
        bookmark("noise", "Real things", "https://c.test", 3),
        bookmark("none", "Unrelated", "https://d.test", 4),
    ]);
    let results = index.search("reakt", Order::Relevance);
    assert!(results.similar);
    let guids: Vec<&str> = results.hits.iter().map(|h| h.guid.as_str()).collect();
    assert_eq!(guids, ["new", "old", "noise"]);
    assert_eq!(results.hits[0].name_marked, "\u{2}React\u{3} two");
    assert_eq!(
        index.guids("reakt"),
        ["old", "new", "noise"],
        "by date prints newest last"
    );
}

#[test]
fn close_similar_matches_are_not_pushed_out_by_newer_noise() {
    let mut all: Vec<Bookmark> = (0..30)
        .map(|n| bookmark(&format!("noise{n}"), "Real things", "https://c.test", 100 + n))
        .collect();
    all.push(bookmark("react", "React", "https://a.test", 1));
    let guids = index(&all).guids("reakt");
    assert_eq!(guids.len(), 20);
    assert_eq!(guids[0], "react");
}

#[test]
fn every_query_word_must_match_even_when_misspelled() {
    let index = index(&[
        bookmark("both", "Postgres pooling in Go", "https://a.test", 1),
        bookmark("one", "Postgres backups", "https://b.test", 2),
    ]);
    assert_eq!(index.guids("postgers poolling"), ["both"]);
    assert_eq!(index.guids("postgers go"), ["both"], "short words match as they are");
}

#[test]
fn hyphenated_words_are_phrases() {
    let index = index(&[
        bookmark("hyphen", "An open-source pig", "https://a.test", 1),
        bookmark("space", "Open source cows", "https://b.test", 2),
        bookmark("apart", "The source is open", "https://c.test", 3),
    ]);
    assert_eq!(index.guids("open-source"), ["hyphen", "space"]);
}

#[test]
fn accents_do_not_matter() {
    let index = index(&[
        bookmark("accented", "Eleição de 2022", "https://a.test", 1),
        bookmark("plain", "eleicao municipal", "https://b.test", 2),
    ]);
    for query in ["eleição", "eleicao", "ELEIÇÃO", "eleisão", "eleisao"] {
        assert_eq!(index.guids(query), ["accented", "plain"], "{query}");
    }
}

#[test]
fn punctuation_and_quotes_are_never_syntax() {
    let index = index(&[bookmark("a", "Say \"hello\" OR leave", "https://a.test", 1)]);
    for query in ["", "   ", "--", "\"", "()", "* ^ :", "🐷"] {
        assert_eq!(index.search(query, Order::Date), Results::default(), "{query:?}");
    }
    for query in ["\"hello\"", "hel\"lo hello\"", "say:", "(leave)", "hello *", "OR"] {
        let results = index.search(query, Order::Relevance);
        assert!(results.hits.len() <= 1, "{query:?}");
    }
    assert_eq!(index.guids("\"hello\""), ["a"]);
    assert_eq!(index.guids("OR"), ["a"]);
}

#[test]
fn exact_order_is_by_date_or_relevance() {
    let index = index(&[
        bookmark("strong", "pig pig pig", "https://pig.test", 1),
        bookmark(
            "weak",
            "A long title about many animals and one pig",
            "https://a.test",
            2,
        ),
        bookmark(
            "tie",
            "A long title about many animals and one pig",
            "https://a.test",
            2,
        ),
    ]);
    assert_eq!(index.guids("pig"), ["strong", "weak", "tie"]);
    assert_eq!(index.search("pig", Order::Relevance).hits[0].guid, "strong");
}
