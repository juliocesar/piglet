//! What counts as a change.

mod common;

use common::bookmark;
use piglet::diff::diff;
use piglet::model::{Bookmark, Changes};

#[test]
fn finds_additions_and_removals() {
    let (a, b) = (
        bookmark("a", "A", "https://a.test", 0),
        bookmark("b", "B", "https://b.test", 0),
    );
    let changes = diff(std::slice::from_ref(&a), std::slice::from_ref(&b));
    assert_eq!(changes.upserted, [b]);
    assert_eq!(changes.removed, ["a"]);
}

#[test]
fn every_field_but_date_last_used_counts() {
    let old = bookmark("a", "A", "https://a.test", 0);
    let edits: [fn(&mut Bookmark); 7] = [
        |b| b.id.push('x'),
        |b| b.name.push('x'),
        |b| b.url = None,
        |b| b.parent_guid.push('x'),
        |b| b.path.push('x'),
        |b| b.date_added.push('1'),
        |b| b.date_modified = Some("1".to_owned()),
    ];
    for edit in edits {
        let mut new = old.clone();
        edit(&mut new);
        assert_eq!(
            diff(std::slice::from_ref(&old), std::slice::from_ref(&new)).upserted,
            [new]
        );
    }

    let mut visited = old.clone();
    visited.date_last_used = Some("9".to_owned());
    assert_eq!(diff(&[old], &[visited]), Changes::default());
}
