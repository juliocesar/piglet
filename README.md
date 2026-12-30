# 🐷 Piglet

A tiny pig that lets you grep your Chrome bookmarks.

Piglet keeps a local SQLite FTS5 index of Chrome's `Bookmarks` file and gives you
instant full-text search over every bookmark from the terminal. Each search first picks
up whatever changed in Chrome since the last one, so nothing has to run in the
background. Zero cloud, all local, one small Rust binary.

## Why

Browser bookmark UIs are bad at search. If you have thousands of bookmarks, finding
the one you saved months ago is hopeless. Piglet makes them queryable in
milliseconds, and when nothing matches it looks for near misses, so a typo still finds
what you meant.

## Requirements

- macOS
- Google Chrome, or another Chromium browser through `--file`
- Permission for your terminal to read Chrome's files (see [below](#let-your-terminal-read-the-bookmarks))

## Install

With Homebrew:

```sh
brew install juliocesar/tap/piglet
```

Or with the install script, which downloads the latest release, checks it against the
release's `checksums.txt` and puts it in `~/.local/bin`:

```sh
curl -fsSL https://raw.githubusercontent.com/juliocesar/piglet/main/install.sh | sh
```

Set `PIGLET_INSTALL_DIR` to install somewhere else, or `PIGLET_VERSION` (such as
`v0.2.0`) to pick a release.

Or with Cargo. The crate is `piglet-cli`, and the command it installs is `piglet`:

```sh
cargo binstall piglet-cli         # downloads the prebuilt binary
cargo install piglet-cli --locked # compiles it
```

Or from source, which needs [rustup](https://rustup.rs) and the Xcode Command Line Tools:

```sh
git clone https://github.com/juliocesar/piglet.git
cd piglet
cargo install --path . --locked
```

## Let your terminal read the bookmarks

macOS protects other apps' files, Chrome's included. If piglet prints a warning that
macOS is blocking it, allow your terminal app in **System Settings > Privacy & Security >
Full Disk Access**, then restart the terminal. If your sessions are hosted by another
app, such as a terminal multiplexer with its own app bundle, that is the one to allow.

**Full Disk Access applies to everything you run in that terminal, not only to piglet.**
Every command, script and coding agent started there will be able to read your protected
files, such as mail, messages and browser data.

Without it, piglet still searches what it indexed before and tells you how old that is.

## Quick start

```sh
piglet react                      # full-text search
piglet github typescript          # every word must match
piglet open-source                # finds "open-source" and "open source"
piglet reakt                      # no exact match, so it shows "react"
piglet --by-relevance postgres    # best match first instead of newest last
piglet status                     # which file, is it readable, how many indexed?
piglet reindex                    # rebuild the index from scratch
piglet unlock                     # let piglet decrypt bookmarks, when it asks for it
piglet search status              # search for a word that is also a command
```

Results are line-oriented and easy to read (and to pipe):

```
  sindresorhus/css-extras: Useful CSS custom functions using the new @function rule
  https://github.com/sindresorhus/css-extras
  other/Dev  ·  added 7 months ago (Oct 27, 2025, 10:08:13 AM)
```

Each hit shows the bookmark name, its URL, the parent folder, and when you added it.
A search shows up to 20 hits: the newest ones, or the best matches with `--by-relevance`.
In a terminal, matches are highlighted. Set `NO_COLOR` to turn that off. Case and accents
do not matter.

## Other profiles and browsers

Piglet reads Chrome's default profile. Point it at any other Chromium `Bookmarks` file
with `--file`. Each file gets an index of its own.

```sh
piglet --file ~/Library/Application\ Support/Google/Chrome/Profile\ 1/Bookmarks react
piglet --file ~/Library/Application\ Support/BraveSoftware/Brave-Browser/Default/Bookmarks react
```

## Encrypted bookmarks

Chromium browsers are moving bookmarks to an encrypted file. Chrome 159 still writes the
plain one too, and piglet uses that for as long as the browser updates it. Once it stops,
as Brave already has, piglet tells you to run this once:

```sh
piglet unlock
```

macOS asks whether piglet may read the browser's storage password from your Keychain.
Enter your login password and choose **Always Allow**, because **Allow** only works once.

Each browser has its own password, so unlock another one by passing its file:

```sh
piglet unlock --file ~/Library/Application\ Support/BraveSoftware/Brave-Browser/Default/Bookmarks
```

**That password also protects the logins and cookies saved in the browser.** Piglet only
uses it to decrypt the bookmarks, and never prints or stores it. What it decrypts goes into
the same local index as before, which is not encrypted.

- Only `piglet unlock` opens that dialog. A search never does, so scripts and agents do not
  get stuck on it. While locked, searches use what was indexed before and print a warning.
- macOS remembers the exact build you approved, so run `piglet unlock` again after an
  upgrade.
- To take the permission back, open Keychain Access, find `Chrome Safe Storage` (or
  `Brave Safe Storage`, `Chromium Safe Storage`), and remove piglet under Access Control.
- This works for Chrome, Chromium and Brave. For any other browser, piglet can only read
  the plain file.
- Bookmarks that Chrome keeps in a separate account file (`AccountBookmarks`) are not
  searched.

## Why a CLI is LLM-friendly

Piglet exposes your bookmarks as a composable command, which is exactly the interface
coding agents and LLM tools already know how to drive.

- **Agents already run shell commands.** Tools like Claude Code, Cursor, and any
  function-calling setup can call `piglet <query>` directly. No API keys, no MCP
  server to stand up, no auth dance. If the model can run a terminal command, it can
  reach your bookmarks.
- **Plain-text in, plain-text out.** Results are line-oriented stdout that an LLM
  parses trivially and that pipes into `grep`, `head`, `fzf`, or anything else. The
  model can compose Piglet with the rest of the shell.
- **Fast, with nothing to keep running.** Each query is one short process. An agent
  can fire many `piglet` calls in a loop while researching, with no session state to
  manage.
- **Local and private.** The index lives on-device, so an agent can search your
  bookmark history without anything leaving the machine.

A real example: ask your coding agent "find the postgres connection-pool article I
bookmarked" and it runs `piglet postgres connection pool`, reads the URL from stdout,
and fetches it. That round trip is the whole pitch: bookmarks become a queryable tool
surface for an LLM, not a GUI a model cannot click.

## Where it stores things

| What | Where |
|------|-------|
| Index for Chrome's default profile | `~/Library/Application Support/Piglet/bookmarks.db` |
| Index for a `--file` | `~/Library/Application Support/Piglet/bookmarks-<hash>.db` |

Indexes only hold copies of what is in the bookmarks files, so they are safe to delete.

## Upgrading from 0.1

Version 0.1 was a Node package with a background watcher. The new version picks up its
index and does not need the watcher, so remove that and the old package by hand:

```sh
launchctl bootout gui/$(id -u)/com.juliocesar.piglet
rm ~/Library/LaunchAgents/com.juliocesar.piglet.plist
npm uninstall -g @julio_ody/piglet
```

Its logs in `~/Library/Logs/Piglet/` are no longer written, and you can delete them.

## Development

```sh
cargo run --release -- react                # try a build
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Pass `--db <path>` to try something without touching your real index, and `--file <path>`
to read an invented bookmarks file.

- **Never commit real bookmarks**, or anything taken from them. Test fixtures are invented.
- Each source file opens with a comment that says what it is for. Every path piglet uses is
  in `src/paths.rs`, and only `src/keychain.rs` touches the Keychain.
- Tests must not put an encrypted file in a known browser's folder, because piglet would
  then read your real Keychain.
- To release, raise the version in `Cargo.toml` and push a matching tag, such as `v0.2.1`.
  That publishes to GitHub Releases, Homebrew and crates.io.

## License

MIT
