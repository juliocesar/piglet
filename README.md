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
piglet search status              # search for a word that is also a command
```

Results are line-oriented and easy to read (and to pipe):

```
  sindresorhus/css-extras: Useful CSS custom functions using the new @function rule
  https://github.com/sindresorhus/css-extras
  other/Dev  ·  added 7 months ago (Oct 27, 2025, 10:08:13 AM)
```

Each hit shows the bookmark name, its URL, the parent folder, and when you added it.
In a terminal, matches are highlighted. Set `NO_COLOR` to turn that off. Case and accents
do not matter.

## Other profiles and browsers

Piglet reads Chrome's default profile. Point it at any other Chromium `Bookmarks` file
with `--file`. Each file gets an index of its own.

```sh
piglet --file ~/Library/Application\ Support/Google/Chrome/Profile\ 1/Bookmarks react
piglet --file ~/Library/Application\ Support/Chromium/Default/Bookmarks react
```

## Encrypted bookmarks

Chromium browsers are moving bookmarks to an encrypted file, `EncryptedBookmarks2`, which
piglet cannot read. Versions that write both files work as normal, and Chrome 159 is one
of them. Once a browser only updates the encrypted one, as recent versions of Brave do,
piglet keeps searching what it has and warns you that newer bookmarks are missing.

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
index and does not need the watcher, so remove that by hand:

```sh
launchctl bootout gui/$(id -u)/com.juliocesar.piglet
rm ~/Library/LaunchAgents/com.juliocesar.piglet.plist
```

Its logs in `~/Library/Logs/Piglet/` are no longer written, and you can delete them.

## License

MIT
