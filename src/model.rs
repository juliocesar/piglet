//! Types shared by the other modules. No behavior beyond small conversions.

use std::fmt;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Url,
    Folder,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Url => "url",
            Kind::Folder => "folder",
        }
    }

    pub fn parse(text: &str) -> Option<Kind> {
        match text {
            "url" => Some(Kind::Url),
            "folder" => Some(Kind::Folder),
            _ => None,
        }
    }
}

/// One bookmark or folder. Dates are Chrome's own text: microseconds since 1601-01-01 UTC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    pub guid: String,
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub url: Option<String>,
    pub parent_guid: String,
    /// Names from the root down, joined with `/`. Names may contain `/` too, so never split this.
    pub path: String,
    pub date_added: String,
    pub date_modified: Option<String>,
    pub date_last_used: Option<String>,
}

/// What to write to make an index match a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    pub upserted: Vec<Bookmark>,
    /// Guids.
    pub removed: Vec<String>,
}

/// Identifies one version of a Bookmarks file without reading it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    pub path: String,
    pub mtime_ns: i64,
    pub size: u64,
}

/// Mark the start and end of a matched stretch in `Hit::name_marked` and `Hit::url_marked`.
/// Never present in indexed text, because `chrome::read` strips them.
pub const MARK_START: char = '\u{2}';
pub const MARK_END: char = '\u{3}';

/// A search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub guid: String,
    pub name: String,
    pub path: String,
    pub date_added: String,
    pub name_marked: String,
    pub url_marked: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Date,
    Relevance,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    pub total: i64,
    pub urls: i64,
    pub folders: i64,
    /// `date_added` of the newest bookmark.
    pub newest: Option<String>,
}

/// Why the password for an encrypted file is not available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyError {
    /// The OS has not allowed piglet to read it.
    Locked,
    /// There is none for this browser, or piglet does not know its name.
    Unknown,
}

/// Why a Bookmarks file could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    Missing(PathBuf),
    /// The OS refused access. On macOS this is usually the missing Full Disk Access permission.
    Blocked(PathBuf),
    /// Encrypted, and the OS has not allowed piglet to read the password yet.
    Locked(PathBuf),
    /// Encrypted by a browser whose password piglet does not know how to find.
    Unsupported(PathBuf),
    /// Encrypted, and the password does not open it.
    Undecryptable(PathBuf),
    Invalid(PathBuf, String),
    Io(PathBuf, String),
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourceError::Missing(path) => write!(f, "no bookmarks file at {}", path.display()),
            SourceError::Blocked(path) => write!(f, "not allowed to read {}", path.display()),
            SourceError::Locked(path) => write!(f, "not allowed to decrypt {}", path.display()),
            SourceError::Unsupported(path) => write!(f, "no known password for {}", path.display()),
            SourceError::Undecryptable(path) => write!(f, "could not decrypt {}", path.display()),
            SourceError::Invalid(path, why) => write!(f, "{} is not a Chrome bookmarks file: {why}", path.display()),
            SourceError::Io(path, why) => write!(f, "could not read {}: {why}", path.display()),
        }
    }
}

impl std::error::Error for SourceError {}
