//! Which index belongs to which Bookmarks file.

use piglet::paths::{default_source, index_for, keychain_item};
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

#[test]
fn the_folder_tells_which_browser_encrypted_a_file() {
    let service = |path: &str| keychain_item(Path::new(path)).map(|item| item.service);
    let support = "/home/pig/Library/Application Support";
    for (folder, expected) in [
        ("Google/Chrome/Default", Some("Chrome Safe Storage")),
        ("Google/Chrome/Profile 1", Some("Chrome Safe Storage")),
        ("Google/Chrome Beta/Default", Some("Chrome Safe Storage")),
        ("BraveSoftware/Brave-Browser/Default", Some("Brave Safe Storage")),
        ("Chromium/Default", Some("Chromium Safe Storage")),
        ("Vivaldi/Default", None),
        ("Google/ChromeLike/Default", None),
    ] {
        assert_eq!(service(&format!("{support}/{folder}/Bookmarks")), expected, "{folder}");
    }
}
