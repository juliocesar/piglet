//! The printed text, at a fixed time and time zone.

mod common;

use chrono::{DateTime, FixedOffset, TimeDelta, TimeZone};
use common::date;
use piglet::model::{Hit, SourceError};
use piglet::render::{Coverage, hit, unreadable};

/// 30 seconds after `date(0)`, in a zone 3 hours behind UTC.
fn now() -> DateTime<FixedOffset> {
    let zone = FixedOffset::west_opt(3 * 3600).expect("zone");
    zone.with_ymd_and_hms(2024, 12, 31, 21, 0, 30).unwrap()
}

fn sample(name_marked: &str) -> Hit {
    let name = name_marked.replace(['\u{2}', '\u{3}'], "");
    Hit {
        guid: "a".to_owned(),
        path: format!("other/Dev/{name}"),
        name,
        date_added: date(0),
        name_marked: name_marked.to_owned(),
        url_marked: Some("https://a.test".to_owned()),
    }
}

#[test]
fn prints_three_lines() {
    let expected = "  A [draft] pig\n  https://a.test\n  other/Dev  ·  added just now (Dec 31, 2024, 9:00:00 PM)\n";
    assert_eq!(hit(&sample("A [draft] \u{2}pig\u{3}"), &now(), false), expected);
}

#[test]
fn colors_matches_only_when_asked() {
    let out = hit(&sample("A [draft] \u{2}pig\u{3}"), &now(), true);
    assert!(out.starts_with("  A [draft] \x1b[33mpig\x1b[0m\n"), "{out:?}");
    assert!(out.contains("\n  \x1b[2mother/Dev  ·  added"), "{out:?}");
}

#[test]
fn control_characters_never_reach_the_terminal() {
    for color in [false, true] {
        let mut evil = sample("evil");
        evil.name_marked = "ev\x1b]0;il\x07\n\u{9b}31m".to_owned();
        evil.url_marked = Some("https://a.test/\x1b[2J".to_owned());
        evil.path = "other/\x1b[31mDev/evil".to_owned();
        let out = hit(&evil, &now(), color)
            .replace("\x1b[2mother", "other")
            .replace("Dec 31, 2024, 9:00:00 PM)\x1b[0m", "");
        assert!(!out.chars().any(|c| c.is_control() && c != '\n'), "{out:?}");
        assert_eq!(out.lines().count(), 3, "{out:?}");
    }
}

#[test]
fn keeps_names_with_slashes_out_of_the_folder() {
    assert!(hit(&sample("TCP/IP"), &now(), false).contains("\n  other/Dev  ·"));
    let mut root = sample("Other Bookmarks");
    root.path = "other".to_owned();
    root.url_marked = None;
    root.date_added = "0".to_owned();
    assert_eq!(hit(&root, &now(), false), "  Other Bookmarks\n  other\n");
}

#[test]
fn ages_use_30_day_months_and_12_month_years() {
    let day = 86_400;
    for (seconds, expected) in [
        (-500, "just now"),
        (59, "just now"),
        (60, "1 minute ago"),
        (3599, "59 minutes ago"),
        (3600, "1 hour ago"),
        (day - 1, "23 hours ago"),
        (29 * day, "29 days ago"),
        (30 * day, "1 month ago"),
        (359 * day, "11 months ago"),
        (360 * day, "1 year ago"),
        (720 * day, "2 years ago"),
    ] {
        let later = now() + TimeDelta::seconds(seconds - 30);
        let out = hit(&sample("x"), &later, false);
        assert!(out.contains(&format!("added {expected} (")), "{seconds}: {out}");
    }
}

#[test]
fn explains_a_blocked_file() {
    let blocked = SourceError::Blocked("/x".into());
    let synced = now().timestamp_millis();
    let expected = "\
warning: macOS is blocking piglet from reading Chrome's bookmarks.
         Results are from the last sync on Dec 31, 2024 and may be missing newer ones.
         Allow your terminal app (or the app hosting your sessions, such as Herdr Core)
         in System Settings > Privacy & Security > Full Disk Access, then restart it.
";
    assert_eq!(unreadable(&blocked, &Coverage::SyncedAt(synced), &now()), expected);
    let adopted = unreadable(&blocked, &Coverage::Newest(date(0)), &now());
    assert!(
        adopted.contains("the newest indexed bookmark is from Dec 31, 2024."),
        "{adopted}"
    );
    let empty = unreadable(&blocked, &Coverage::Empty, &now());
    assert!(empty.starts_with("error: macOS"), "{empty}");
    assert!(empty.contains("\n       Allow your terminal"), "{empty}");
}

#[test]
fn a_missing_file_is_named() {
    let out = unreadable(&SourceError::Missing("/no/Bookmarks".into()), &Coverage::Empty, &now());
    assert!(out.contains("/no/Bookmarks") && out.contains("--file <path>"), "{out}");
}

#[test]
fn a_locked_file_says_how_to_unlock_it() {
    let locked = SourceError::Locked("/x".into());
    let expected = "\
warning: your browser now encrypts its bookmarks, and piglet is not allowed to decrypt them.
         Results are from the last sync on Dec 31, 2024 and may be missing newer ones.
         Run `piglet unlock` to allow it. macOS asks for this again after each upgrade of piglet.
";
    let synced = Coverage::SyncedAt(now().timestamp_millis());
    assert_eq!(unreadable(&locked, &synced, &now()), expected);
}
