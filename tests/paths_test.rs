//! Which index belongs to which Bookmarks file.

use piglet::paths::{default_source, index_for};
use std::path::Path;

#[test]
fn the_default_file_keeps_the_original_index_name() {
    let home = Path::new("/home/pig");
    let index = index_for(home, &default_source(home));
    assert_eq!(index, home.join("Library/Application Support/Piglet/bookmarks.db"));
}

#[test]
fn other_files_get_stable_indexes_of_their_own() {
    let home = Path::new("/home/pig");
    let one = index_for(home, Path::new("/a/Bookmarks"));
    let two = index_for(home, Path::new("/b/Bookmarks"));
    assert_ne!(one, two);
    assert_ne!(one, index_for(home, &default_source(home)));
    assert_eq!(one, index_for(home, Path::new("/a/Bookmarks")));
}
