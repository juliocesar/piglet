//! Works out what changed between two lists of bookmarks.

use crate::model::{Bookmark, Changes};
use std::collections::{HashMap, HashSet};

pub fn diff(old: &[Bookmark], new: &[Bookmark]) -> Changes {
    let before: HashMap<&str, &Bookmark> = old.iter().map(|b| (b.guid.as_str(), b)).collect();
    let after: HashSet<&str> = new.iter().map(|b| b.guid.as_str()).collect();
    Changes {
        upserted: new
            .iter()
            .filter(|b| before.get(b.guid.as_str()).is_none_or(|old| changed(old, b)))
            .cloned()
            .collect(),
        removed: old
            .iter()
            .filter(|b| !after.contains(b.guid.as_str()))
            .map(|b| b.guid.clone())
            .collect(),
    }
}

/// Leaves out `date_last_used`: Chrome updates it on every visit, and nothing reads it.
fn changed(old: &Bookmark, new: &Bookmark) -> bool {
    old.id != new.id
        || old.name != new.name
        || old.url != new.url
        || old.parent_guid != new.parent_guid
        || old.path != new.path
        || old.date_added != new.date_added
        || old.date_modified != new.date_modified
}
