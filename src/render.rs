//! Turns hits, dates, status and warnings into text. Told the time and whether to use color.

use crate::model::{Hit, MARK_END, MARK_START, SourceError, Stats};
use chrono::{DateTime, TimeZone};
use std::fmt::Display;
use std::path::Path;

const YELLOW: &str = "\x1b[33m";
const DIM: &str = "\x1b[2m";
const RESET: &str = "\x1b[0m";

/// Chrome counts from 1601-01-01, Unix from 1970-01-01.
const CHROME_EPOCH_OFFSET_MS: i64 = 11_644_473_600_000;

/// How far the index can be trusted when its file cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Coverage {
    /// Synced at this time, in Unix milliseconds.
    SyncedAt(i64),
    /// Never synced by this version. The `date_added` of the newest bookmark says how old it is.
    Newest(String),
    /// In sync with a file last saved at this time, in Unix milliseconds, that the browser no longer updates.
    SavedAt(i64),
    Empty,
}

pub struct Status<'a> {
    pub source: &'a Path,
    pub readable: Result<(), SourceError>,
    pub index: &'a Path,
    pub synced_at: Option<i64>,
    /// The file is the version that was last synced.
    pub current: bool,
    pub stats: Stats,
}

/// Name, url, then folder and date. Ends with a newline.
pub fn hit<Tz>(hit: &Hit, now: &DateTime<Tz>, color: bool) -> String
where
    Tz: TimeZone<Offset: Display>,
{
    let mut out = format!("  {}\n", marked(&hit.name_marked, color));
    if let Some(url) = &hit.url_marked {
        out.push_str(&format!("  {}\n", marked(url, color)));
    }
    let folder = marked(folder_of(hit), false);
    let added = unix_ms(&hit.date_added).and_then(|ms| {
        let absolute = local(ms, now)?.format("%b %-d, %Y, %-I:%M:%S %p").to_string();
        Some(format!("added {} ({absolute})", ago(ms, now.timestamp_millis())))
    });
    let details: Vec<String> = [Some(folder), added]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect();
    if !details.is_empty() {
        let details = details.join("  ·  ");
        out.push_str(&if color {
            format!("  {DIM}{details}{RESET}\n")
        } else {
            format!("  {details}\n")
        });
    }
    out
}

pub fn summary(shown: usize, indexed: i64) -> String {
    format!("Found {shown} bookmarks ({indexed} indexed)\n")
}

pub fn status<Tz>(status: &Status, now: &DateTime<Tz>) -> String
where
    Tz: TimeZone<Offset: Display>,
{
    let readable = match &status.readable {
        Ok(()) => "yes".to_owned(),
        Err(SourceError::Blocked(_)) => "no, macOS is blocking it".to_owned(),
        Err(SourceError::Locked(_)) => "no, it is encrypted and locked".to_owned(),
        Err(SourceError::Unsupported(_)) => "no, it is encrypted".to_owned(),
        Err(SourceError::Missing(_)) => "no, there is no such file".to_owned(),
        Err(err) => format!("no, {err}"),
    };
    let synced = match status.synced_at.and_then(|ms| Some((ms, local(ms, now)?))) {
        Some((ms, at)) => {
            let pending = if status.current { "" } else { ", the file changed since" };
            let at = at.format("%b %-d, %Y, %-I:%M:%S %p");
            format!("{} ({at}){pending}", ago(ms, now.timestamp_millis()))
        }
        None => "never".to_owned(),
    };
    let Stats {
        total, urls, folders, ..
    } = status.stats;
    let mut out = format!(
        "Bookmarks file  {}\nReadable        {readable}\nIndex           {}\nLast sync       {synced}\n\
         Indexed         {total} ({urls} bookmarks, {folders} folders)\n",
        status.source.display(),
        status.index.display(),
    );
    if let Err(error) = &status.readable
        && let Some(help) = help(error)
    {
        out.push_str(&format!("\n{help}\n"));
    }
    out
}

/// Why the file could not be read, what that means for the results, and what to do about it. An error rather than a
/// warning when there is nothing to search.
pub fn unreadable<Tz>(error: &SourceError, coverage: &Coverage, now: &DateTime<Tz>) -> String
where
    Tz: TimeZone<Offset: Display>,
{
    let label = if *coverage == Coverage::Empty {
        "error"
    } else {
        "warning"
    };
    let problem = match error {
        SourceError::Blocked(_) => "macOS is blocking piglet from reading Chrome's bookmarks".to_owned(),
        SourceError::Locked(_) => {
            "your browser now encrypts its bookmarks, and piglet is not allowed to decrypt them".to_owned()
        }
        SourceError::Unsupported(_) => {
            "this browser now encrypts its bookmarks, and piglet cannot decrypt them".to_owned()
        }
        other => other.to_string(),
    };
    let day = |ms: i64| local(ms, now).map(|at| at.format("%b %-d, %Y").to_string());
    let consequence = match coverage {
        Coverage::SyncedAt(ms) => {
            day(*ms).map(|day| format!("Results are from the last sync on {day} and may be missing newer ones."))
        }
        Coverage::Newest(date) => unix_ms(date)
            .and_then(day)
            .map(|day| format!("Results may be out of date: the newest indexed bookmark is from {day}.")),
        Coverage::SavedAt(ms) => day(*ms).map(|day| {
            format!("Results are from the last readable copy, saved on {day}. Newer bookmarks are missing.")
        }),
        Coverage::Empty => None,
    };
    let lines: Vec<String> = [Some(format!("{problem}.")), consequence, help(error).map(str::to_owned)]
        .into_iter()
        .flatten()
        .collect();
    let indent = format!("\n{}", " ".repeat(label.len() + 2));
    format!("{label}: {}\n", lines.join("\n").replace('\n', &indent))
}

fn help(error: &SourceError) -> Option<&'static str> {
    match error {
        SourceError::Blocked(_) => Some(
            "Allow your terminal app (or the app hosting your sessions, such as Herdr Core)\n\
             in System Settings > Privacy & Security > Full Disk Access, then restart it.",
        ),
        SourceError::Missing(_) => Some("For another Chrome profile or browser, pass its file with --file <path>."),
        SourceError::Locked(_) => {
            Some("Run `piglet unlock` to allow it. macOS asks for this again after each upgrade of piglet.")
        }
        SourceError::Unsupported(_) => Some("It can do so for Chrome, Chromium and Brave."),
        SourceError::Undecryptable(_) | SourceError::Invalid(..) | SourceError::Io(..) => None,
    }
}

/// The path without the bookmark's own name. A root's path does not contain its name, so it is kept whole.
fn folder_of(hit: &Hit) -> &str {
    hit.path
        .strip_suffix(hit.name.as_str())
        .and_then(|rest| rest.strip_suffix('/'))
        .unwrap_or(&hit.path)
}

/// Titles come from web pages, so control characters are replaced to keep escape codes away from the terminal.
fn marked(text: &str, color: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            MARK_START if color => out.push_str(YELLOW),
            MARK_END if color => out.push_str(RESET),
            MARK_START | MARK_END => {}
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn unix_ms(chrome_date: &str) -> Option<i64> {
    let ms = chrome_date.parse::<i64>().ok()? / 1000 - CHROME_EPOCH_OFFSET_MS;
    (ms > 0).then_some(ms)
}

fn local<Tz: TimeZone>(ms: i64, now: &DateTime<Tz>) -> Option<DateTime<Tz>> {
    Some(DateTime::from_timestamp_millis(ms)?.with_timezone(&now.timezone()))
}

/// Counts 30 days to a month and 12 months to a year.
fn ago(ms: i64, now_ms: i64) -> String {
    let seconds = (now_ms - ms + 500).div_euclid(1000);
    if seconds < 60 {
        return "just now".to_owned();
    }
    let mut value = seconds;
    let mut unit = "second";
    for (size, name) in [(60, "minute"), (60, "hour"), (24, "day"), (30, "month"), (12, "year")] {
        if value < size {
            break;
        }
        value /= size;
        unit = name;
    }
    format!("{value} {unit}{} ago", if value == 1 { "" } else { "s" })
}
