//! Command line entry point: arguments, dispatch and printing.

use chrono::{DateTime, Local};
use piglet::keychain::{self, Prompt};
use piglet::model::{KeyError, Order, SourceError, Stats};
use piglet::render::{self, Coverage, Status};
use piglet::store::{Store, StoreError};
use piglet::sync::{self, Outcome};
use piglet::{chrome, paths, search};
use std::env;
use std::ffi::OsString;
use std::io::{self, ErrorKind, IsTerminal, Write};
use std::path::{PathBuf, absolute};
use std::process::ExitCode;

const USAGE: &str = "Usage: piglet [--by-relevance] [--file <path>] <query...>";

const HELP: &str = "\
piglet searches your Chrome bookmarks (macOS)

Usage:
  piglet <query...>            Search bookmarks
  piglet search <query...>     Same, for a query that starts with a command name
  piglet status                Show the bookmarks file, whether it is readable, and the index
  piglet reindex               Rebuild the index from the bookmarks file
  piglet unlock                Let piglet decrypt the bookmarks, when the browser encrypts them

Options:
  --by-date                    Newest last (default)
  --by-relevance               Best match first
  --file <path>                Read another Bookmarks file, such as another profile's
  --db <path>                  Use this index file
  -v, --version                Print the version
  -h, --help                   Print this help
  --                           Treat everything after this as the query

Every search first picks up what changed in Chrome since the last one.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Search,
    Status,
    Reindex,
    Unlock,
    Version,
    Help,
}

struct Args {
    command: Command,
    query: String,
    order: Order,
    file: Option<PathBuf>,
    db: Option<PathBuf>,
}

fn parse_args(raw: impl IntoIterator<Item = OsString>) -> Result<Args, String> {
    let mut order = Order::Date;
    let (mut file, mut db, mut command) = (None, None, None);
    let mut words: Vec<String> = Vec::new();
    let mut only_words = false;
    let mut raw = raw.into_iter();

    while let Some(arg) = raw.next() {
        let arg = arg
            .into_string()
            .map_err(|arg| format!("not valid text: {}", arg.to_string_lossy()))?;
        if only_words || !arg.starts_with('-') || arg == "-" {
            let named = match arg.as_str() {
                "search" => Some(Command::Search),
                "status" => Some(Command::Status),
                "reindex" => Some(Command::Reindex),
                "unlock" => Some(Command::Unlock),
                _ => None,
            };
            if !only_words && command.is_none() && words.is_empty() && named.is_some() {
                command = named;
            } else {
                words.push(arg);
            }
            continue;
        }
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) => (flag, Some(OsString::from(value))),
            None => (arg.as_str(), None),
        };
        match (flag, inline) {
            ("--file" | "--db", inline) => {
                let value = inline
                    .or_else(|| raw.next())
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| format!("{flag} needs a path"))?;
                let target = if flag == "--file" { &mut file } else { &mut db };
                *target = Some(PathBuf::from(value));
            }
            ("--", None) => only_words = true,
            ("--by-date", None) => order = Order::Date,
            ("--by-relevance", None) => order = Order::Relevance,
            ("-v" | "-V" | "--version", None) => command = Some(Command::Version),
            ("-h" | "--help", None) => command = Some(Command::Help),
            _ => {
                return Err(format!(
                    "unknown option: {arg}\nTo search for it, put -- before the query."
                ));
            }
        }
        if matches!(command, Some(Command::Version | Command::Help)) {
            break;
        }
    }

    let command = command.unwrap_or(Command::Search);
    let query = words.join(" ");
    match command {
        Command::Search if query.trim().is_empty() => return Err(USAGE.to_owned()),
        Command::Status | Command::Reindex | Command::Unlock if !words.is_empty() => {
            let name = match command {
                Command::Status => "status",
                Command::Reindex => "reindex",
                _ => "unlock",
            };
            return Err(format!(
                "{name} takes no words. To search for them: piglet search {name} {query}"
            ));
        }
        _ => {}
    }
    Ok(Args {
        command,
        query,
        order,
        file,
        db,
    })
}

/// What `piglet unlock` says before macOS opens its dialog.
const UNLOCK_NOTICE: &str = "\
macOS will now ask whether piglet may read your browser's storage password.
That password decrypts the bookmarks, and also the browser's saved logins and cookies.
Piglet only uses it for the bookmarks, and never stores it.

Enter your login password and choose \"Always Allow\". \"Allow\" only works once.
";

/// Where to read from, where the index is, and what time it is.
struct Context {
    /// The browser's plain Bookmarks file, whether or not it still updates that one.
    source: PathBuf,
    index: PathBuf,
    now: DateTime<Local>,
}

impl Context {
    fn new(args: &Args) -> Result<Context, String> {
        let home = env::home_dir().ok_or("could not find your home folder")?;
        let source = match &args.file {
            Some(file) => absolute(file).map_err(|err| format!("{}: {err}", file.display()))?,
            None => paths::default_source(&home),
        };
        let index = args.db.clone().unwrap_or_else(|| paths::index_for(&home, &source));
        Ok(Context {
            source,
            index,
            now: Local::now(),
        })
    }

    /// Fails when neither the file nor an index exists, before an index is created for a mistyped path.
    fn open(&self) -> Result<Store, String> {
        if !self.index.exists()
            && let Err(error) = chrome::fingerprint(&chrome::current_source(&self.source).path)
        {
            return Err(self.unreadable(&error, &Coverage::Empty));
        }
        Store::open(&self.index).map_err(|err| self.store_error(&err))
    }

    fn password(&self, prompt: Prompt) -> Result<Vec<u8>, KeyError> {
        let item = paths::keychain_item(&self.source).ok_or(KeyError::Unknown)?;
        keychain::password(item, prompt)
    }

    fn unreadable(&self, error: &SourceError, coverage: &Coverage) -> String {
        render::unreadable(error, coverage, &self.now)
    }

    fn store_error(&self, err: &StoreError) -> String {
        let damaged = matches!(
            err,
            StoreError::Sqlite(err) if matches!(
                err.sqlite_error_code(),
                Some(rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase)
            )
        );
        let advice = if damaged {
            "\nTry `piglet reindex`. If that fails, delete the file and search again."
        } else {
            ""
        };
        format!("could not use the index at {}: {err}{advice}", self.index.display())
    }
}

fn run_search(args: &Args) -> Result<ExitCode, String> {
    let context = Context::new(args)?;
    let mut store = context.open()?;
    let fail = |err: StoreError| context.store_error(&err);

    let outcome = sync::sync(&mut store, &context.source, context.now.timestamp_millis(), &|| {
        context.password(Prompt::Never)
    })
    .map_err(fail)?;
    let stats = store.stats().map_err(fail)?;
    if let Outcome::Failed { error, last_synced } = outcome {
        let coverage = coverage(&context, &store, last_synced, &stats).map_err(fail)?;
        let message = context.unreadable(&error, &coverage);
        if coverage == Coverage::Empty {
            return Err(message);
        }
        warn(&message);
    }

    let results = search::search(&store, &args.query, args.order).map_err(fail)?;
    if results.hits.is_empty() {
        return print(&format!("No bookmarks found for \"{}\"\n", args.query));
    }
    if results.similar {
        warn("No exact matches, showing similar:\n");
    }
    let color = io::stdout().is_terminal() && env::var_os("NO_COLOR").is_none();
    let mut out = String::new();
    for hit in &results.hits {
        out.push_str(&render::hit(hit, &context.now, color));
        out.push('\n');
    }
    out.push_str(&render::summary(results.hits.len(), stats.total));
    print(&out)
}

fn coverage(context: &Context, store: &Store, last_synced: Option<i64>, stats: &Stats) -> Result<Coverage, StoreError> {
    if stats.total == 0 {
        return Ok(Coverage::Empty);
    }
    // The index holds an abandoned plain file. When that was last synced says nothing about how old it is.
    let abandoned = chrome::current_source(&context.source).encrypted;
    if let Some(synced) = store.synced_source()?
        && abandoned
        && synced.path == context.source.to_string_lossy()
    {
        return Ok(Coverage::SavedAt(synced.mtime_ns / 1_000_000));
    }
    Ok(match last_synced {
        Some(at) => Coverage::SyncedAt(at),
        None => Coverage::Newest(stats.newest.clone().unwrap_or_default()),
    })
}

fn run_reindex(args: &Args) -> Result<ExitCode, String> {
    let context = Context::new(args)?;
    let mut store = context.open()?;
    let outcome = sync::resync(&mut store, &context.source, context.now.timestamp_millis(), &|| {
        context.password(Prompt::Never)
    })
    .map_err(|err| context.store_error(&err))?;
    match outcome {
        Outcome::Failed { error, .. } => Err(context.unreadable(&error, &Coverage::Empty)),
        Outcome::Synced { upserted, .. } => print(&format!("Reindexed {upserted} bookmarks.\n")),
        Outcome::Unchanged => Ok(ExitCode::SUCCESS),
    }
}

fn run_status(args: &Args) -> Result<ExitCode, String> {
    let context = Context::new(args)?;
    let (mut synced_at, mut synced_source, mut stats) = (None, None, Stats::default());
    if context.index.exists() {
        let fail = |err: StoreError| context.store_error(&err);
        let store = Store::open(&context.index).map_err(fail)?;
        synced_at = store.synced_at().map_err(fail)?;
        synced_source = store.synced_source().map_err(fail)?;
        stats = store.stats().map_err(fail)?;
    }
    let source = chrome::current_source(&context.source);
    let readable = chrome::check_readable(&source.path).and_then(|()| match source.encrypted {
        true => context
            .password(Prompt::Never)
            .map(drop)
            .map_err(|err| source.locked_by(err)),
        false => Ok(()),
    });
    print(&render::status(
        &Status {
            source: &source.path,
            readable,
            index: &context.index,
            synced_at,
            current: synced_source.is_some() && synced_source == chrome::fingerprint(&source.path).ok(),
            stats,
        },
        &context.now,
    ))
}

/// The only command that lets macOS open a dialog. A search must never wait for one, since scripts and agents run it.
fn run_unlock(args: &Args) -> Result<ExitCode, String> {
    let context = Context::new(args)?;
    let source = chrome::encrypted_source(&context.source)
        .ok_or("this browser does not encrypt its bookmarks yet, so there is nothing to unlock")?;
    let explain = |error: SourceError| context.unreadable(&error, &Coverage::Empty);
    let check = |prompt| chrome::read(&source, || context.password(prompt)).map(|bookmarks| bookmarks.len());

    if let Ok(count) = check(Prompt::Never) {
        return print(&format!(
            "Already unlocked. Piglet can read {count} encrypted bookmarks.\n"
        ));
    }
    if paths::keychain_item(&context.source).is_none() {
        return Err(explain(source.locked_by(KeyError::Unknown)));
    }
    print(UNLOCK_NOTICE)?;
    let count = match check(Prompt::Allowed) {
        Err(SourceError::Locked(_)) => return Err("macOS did not give piglet access".to_owned()),
        result => result.map_err(explain)?,
    };
    if check(Prompt::Never).is_err() {
        return Err("that only worked once. Run `piglet unlock` again and choose \"Always Allow\"".to_owned());
    }
    print(&format!("\nUnlocked. Piglet can read {count} encrypted bookmarks.\n"))
}

/// A reader that stops early, such as `head`, is not a failure.
fn print(text: &str) -> Result<ExitCode, String> {
    let mut stdout = io::stdout().lock();
    match stdout.write_all(text.as_bytes()).and_then(|()| stdout.flush()) {
        Err(err) if err.kind() != ErrorKind::BrokenPipe => Err(format!("could not print: {err}")),
        _ => Ok(ExitCode::SUCCESS),
    }
}

/// Ignores failures, since there is nowhere left to report them.
fn warn(text: &str) {
    let _ = io::stderr().write_all(text.as_bytes());
}

fn main() -> ExitCode {
    let result = parse_args(env::args_os().skip(1)).and_then(|args| match args.command {
        Command::Search => run_search(&args),
        Command::Status => run_status(&args),
        Command::Reindex => run_reindex(&args),
        Command::Unlock => run_unlock(&args),
        Command::Version => print(concat!("piglet ", env!("CARGO_PKG_VERSION"), "\n")),
        Command::Help => print(&format!("{HELP}\n")),
    });
    result.unwrap_or_else(|message| {
        let labelled = message.starts_with("error: ") || message == USAGE;
        warn(&format!(
            "{}{}\n",
            if labelled { "" } else { "error: " },
            message.trim_end()
        ));
        ExitCode::FAILURE
    })
}
