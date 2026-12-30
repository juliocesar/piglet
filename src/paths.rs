//! Every path piglet uses. The only file to change to support another OS.

use std::path::{Path, PathBuf};

/// The Bookmarks file of Chrome's default profile.
pub fn default_source(home: &Path) -> PathBuf {
    home.join("Library/Application Support/Google/Chrome/Default/Bookmarks")
}

/// The index for a Bookmarks file. Each file gets its own, so that switching between files does not rewrite one index.
/// `source` must be absolute, or the same file would get a different index from each folder.
pub fn index_for(home: &Path, source: &Path) -> PathBuf {
    let dir = home.join("Library/Application Support/Piglet");
    if source == default_source(home) {
        dir.join("bookmarks.db")
    } else {
        dir.join(format!(
            "bookmarks-{:016x}.db",
            fnv1a(source.as_os_str().as_encoded_bytes())
        ))
    }
}

/// Where a browser keeps the password of its encrypted files in the macOS Keychain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeychainItem {
    pub service: &'static str,
    pub account: &'static str,
}

/// The item for the browser that owns this Bookmarks file, going by its folder. All of Chrome's channels share one.
pub fn keychain_item(source: &Path) -> Option<KeychainItem> {
    let folders: Vec<&str> = source.iter().filter_map(|part| part.to_str()).collect();
    let inside =
        |vendor: &str, matches: fn(&str) -> bool| folders.windows(2).any(|pair| pair[0] == vendor && matches(pair[1]));
    let (service, account) = if inside("Google", |app| app == "Chrome" || app.starts_with("Chrome ")) {
        ("Chrome Safe Storage", "Chrome")
    } else if inside("BraveSoftware", |app| app == "Brave-Browser") {
        ("Brave Safe Storage", "Brave")
    } else if inside("Application Support", |app| app == "Chromium") {
        ("Chromium Safe Storage", "Chromium")
    } else {
        return None;
    };
    Some(KeychainItem { service, account })
}

/// FNV-1a. The result names files on disk, so it must never change, which `DefaultHasher` does not promise.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::fnv1a;

    #[test]
    fn hash_matches_the_published_fnv1a_vectors() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    }
}
