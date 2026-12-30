//! The binary itself: arguments, streams and exit codes, with a temp folder as home.

mod common;

use common::{PASSWORD, TempDir, encrypt, file, url, write_source};
use piglet::paths;
use rusqlite::Connection;
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

struct Home(TempDir);

impl Home {
    /// Chrome's default profile holds these bookmarks.
    fn with(children: Vec<serde_json::Value>) -> Home {
        let home = Home(TempDir::new());
        fs::create_dir_all(home.source().parent().expect("parent")).expect("create profile");
        write_source(&home.source(), &file(children));
        home
    }

    fn pigs() -> Home {
        Home::with(vec![
            url("u1", "Pig facts", "https://pig.test", 1),
            url("u2", "Cow facts", "https://cow.test", 2),
        ])
    }

    fn source(&self) -> PathBuf {
        paths::default_source(self.0.path())
    }

    fn index(&self) -> PathBuf {
        paths::index_for(self.0.path(), &self.source())
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_piglet"));
        command.args(args).env("HOME", self.0.path()).env("TZ", "UTC");
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("run piglet")
    }

    fn chmod(&self, mode: u32) {
        fs::set_permissions(self.source(), fs::Permissions::from_mode(mode)).expect("chmod");
    }
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn searches_and_picks_up_changes() {
    let home = Home::pigs();
    let first = home.run(&["pig"]);
    assert!(first.status.success());
    assert!(
        out(&first).starts_with("  Pig facts\n  https://pig.test\n  other  ·  added "),
        "{}",
        out(&first)
    );
    assert!(
        out(&first).ends_with("\n\nFound 1 bookmarks (4 indexed)\n"),
        "{}",
        out(&first)
    );
    assert!(!out(&first).contains('\x1b'), "piped output has no color");
    assert_eq!(err(&first), "");

    write_source(
        &home.source(),
        &file(vec![url("u3", "Goat facts", "https://goat.test", 3)]),
    );
    assert!(out(&home.run(&["goat"])).contains("Goat facts"));
    assert_eq!(out(&home.run(&["zebra"])), "No bookmarks found for \"zebra\"\n");
}

#[test]
fn says_when_results_are_only_similar() {
    let output = Home::pigs().run(&["fcats"]);
    assert_eq!(err(&output), "No exact matches, showing similar:\n");
    assert!(out(&output).ends_with("Found 2 bookmarks (4 indexed)\n"));
}

#[test]
fn a_blocked_file_warns_and_still_prints_results() {
    let home = Home::pigs();
    home.run(&["pig"]);
    write_source(&home.source(), &file(vec![]));
    home.chmod(0o000);
    let output = home.run(&["pig"]);
    assert!(output.status.success());
    assert!(out(&output).contains("Pig facts"));
    assert!(
        err(&output).starts_with("warning: macOS is blocking piglet"),
        "{}",
        err(&output)
    );
    assert!(out(&home.run(&["status"])).contains("Readable        no, macOS is blocking it"));
}

#[test]
fn a_blocked_file_with_nothing_indexed_is_an_error() {
    let home = Home::pigs();
    home.chmod(0o000);
    for args in [["pig"], ["reindex"]] {
        let output = home.run(&args);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(out(&output), "");
        assert!(
            err(&output).starts_with("error: macOS is blocking piglet"),
            "{}",
            err(&output)
        );
        assert!(err(&output).contains("Full Disk Access"));
    }
}

/// Uses a browser piglet does not know. A known one would make the test read the real Keychain.
#[test]
fn an_encrypted_file_it_cannot_open_warns_and_searches_the_plain_one() {
    let home = Home::pigs();
    let plain = home.0.join("Bookmarks");
    write_source(&plain, &file(vec![url("u1", "Pig facts", "https://pig.test", 1)]));
    // Saved now, while the plain file's modified time is years ago.
    let encrypted = home.0.join("EncryptedBookmarks2");
    fs::write(&encrypted, encrypt("{}", PASSWORD)).expect("write");
    let flag = format!("--file={}", plain.display());

    for attempt in ["first", "again"] {
        let output = home.run(&[&flag, "pig"]);
        assert!(output.status.success(), "{attempt}");
        assert!(out(&output).contains("Pig facts"), "{attempt}");
        assert!(
            err(&output).starts_with("warning: this browser now encrypts its bookmarks"),
            "{}",
            err(&output)
        );
        assert!(err(&output).contains("saved on Nov 14, 2023."), "{}", err(&output));
    }
    let status = out(&home.run(&["status", &flag]));
    assert!(
        status.contains("EncryptedBookmarks2\nReadable        no, it is encrypted\n"),
        "{status}"
    );
    for args in [["unlock", &flag], ["reindex", &flag]] {
        let output = home.run(&args);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            err(&output).starts_with("error: this browser now encrypts"),
            "{}",
            err(&output)
        );
    }

    fs::remove_file(&plain).expect("remove");
    let gone = home.run(&[&flag, "pig"]);
    assert!(gone.status.success() && out(&gone).contains("Pig facts"));
}

#[test]
fn unlock_needs_something_to_unlock() {
    let output = Home::pigs().run(&["unlock"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        err(&output).contains("does not encrypt its bookmarks yet"),
        "{}",
        err(&output)
    );
}

#[test]
fn a_mistyped_file_is_an_error_and_creates_no_index() {
    let home = Home::pigs();
    let output = home.run(&["--file", "/no/such/Bookmarks", "pig"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        err(&output).starts_with("error: no bookmarks file at /no/such/Bookmarks."),
        "{}",
        err(&output)
    );
    assert!(!home.index().parent().expect("parent").exists());
}

#[test]
fn file_and_db_choose_what_to_read_and_where_to_index() {
    let home = Home::pigs();
    let other = home.0.join("Brave");
    write_source(&other, &file(vec![url("u9", "Brave pig", "https://brave.test", 1)]));
    let flag = format!("--file={}", other.display());
    assert!(out(&home.run(&[&flag, "pig"])).contains("Brave pig"));
    assert!(!out(&home.run(&["pig"])).contains("Brave pig"));

    let db = home.0.join("elsewhere.db");
    assert!(out(&home.run(&["--db", db.to_str().expect("utf-8"), "pig"])).contains("Pig facts"));
    assert!(db.exists());
}

#[test]
fn command_names_can_be_searched() {
    let home = Home::with(vec![url("u1", "HTTP status codes", "https://a.test", 1)]);
    for args in [&["search", "status"][..], &["--", "status"], &["http", "status"]] {
        assert!(out(&home.run(args)).contains("HTTP status codes"), "{args:?}");
    }
    let output = home.run(&["status", "codes"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(err(&output).contains("piglet search status codes"));
}

#[test]
fn rejects_bad_arguments() {
    let home = Home::pigs();
    for (args, message) in [
        (&["--by-size", "pig"][..], "error: unknown option: --by-size"),
        (&["--by-date=x", "pig"], "error: unknown option: --by-date=x"),
        (&["--file"], "error: --file needs a path"),
        (&[], "Usage: piglet"),
        (&["  "], "Usage: piglet"),
    ] {
        let output = home.run(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(err(&output).starts_with(message), "{args:?}: {}", err(&output));
    }
}

#[test]
fn prints_version_and_help() {
    let home = Home::pigs();
    for flag in ["-v", "-V", "--version"] {
        assert_eq!(
            out(&home.run(&[flag])),
            concat!("piglet ", env!("CARGO_PKG_VERSION"), "\n")
        );
    }
    for flag in ["-h", "--help"] {
        assert!(out(&home.run(&[flag])).starts_with("piglet searches"));
    }
}

#[test]
fn status_and_reindex_report_the_index() {
    let home = Home::pigs();
    let fresh = out(&home.run(&["status"]));
    assert!(fresh.contains("Last sync       never"), "{fresh}");
    assert!(!home.index().exists(), "status creates nothing");

    assert_eq!(out(&home.run(&["reindex"])), "Reindexed 4 bookmarks.\n");
    let after = out(&home.run(&["status"]));
    assert!(
        after.contains("Readable        yes") && after.contains("Last sync       just now"),
        "{after}"
    );
    assert!(after.contains("Indexed         4 (2 bookmarks, 2 folders)"), "{after}");
    write_source(&home.source(), &file(vec![]));
    assert!(out(&home.run(&["status"])).contains("the file changed since"));
}

#[test]
fn a_damaged_index_says_how_to_recover() {
    let home = Home::pigs();
    home.run(&["pig"]);
    let damage = Connection::open(home.index()).expect("open");
    damage.execute_batch("DELETE FROM bookmarks_fts_data").expect("damage");
    drop(damage);
    let output = home.run(&["pig"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(err(&output).contains("Try `piglet reindex`"), "{}", err(&output));
    assert!(home.run(&["reindex"]).status.success());
    assert!(out(&home.run(&["pig"])).contains("Pig facts"));
}

#[test]
fn a_reader_that_stops_early_is_not_an_error() {
    let many = (0..20)
        .map(|n| {
            url(
                &format!("u{n}"),
                &format!("Pig {}", "oink ".repeat(3000)),
                "https://pig.test",
                n,
            )
        })
        .collect();
    let home = Home::with(many);
    let mut child = home
        .command(&["pig"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    drop(child.stdout.take());
    let mut errors = String::new();
    child
        .stderr
        .take()
        .expect("stderr")
        .read_to_string(&mut errors)
        .expect("read stderr");
    assert!(child.wait().expect("wait").success());
    assert_eq!(errors, "");
}
