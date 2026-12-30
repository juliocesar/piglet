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
