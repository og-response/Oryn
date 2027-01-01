# Oryn architecture

Oryn is a native Rust app. The window is drawn on the GPU with [Organza](https://github.com/og-response/organza), the same on macOS, Windows and Linux, with no WebView, HTML, CSS or JavaScript. The repository is one Cargo workspace with three crates, and a fourth beside it for the window.

```mermaid
graph TD
    App["crates/oryn-app: starts the window, finds and installs updates"]
    subgraph Ui ["crates/oryn-ui"]
        Host["host: lists folders, makes pictures, works on files"]
        Window["window: tabs, files, sidebar, dialogs"]
        Host --> Window
    end
    Core["crates/oryn-core: settings, favourites, updates, comparing, and the logic of the tools"]
    App --> Ui
    App --> Core
    Words["crates/oryn-words: the languages of the window"]
    Ui --> Words
    Core --> Words
```

## Crates

`crates/oryn-core` (edition 2021) has no UI code, so everything in it is unit tested:

- `services/` lists folders, copies and moves with progress, deletes or trashes, packs and unpacks archives, watches folders and talks to SFTP, FTPS and FTP servers. `services/remote/session.rs` hides which protocol a server uses behind one `RemoteSession`. Its `connect` never asks: for a server that is not known yet it gives a `ConnectError` with the fingerprint, and only that fingerprint in `expected_fingerprint` accepts the key. When a login fails, it says whether to ask for a password or a passphrase. `known_hosts.rs` reads the keys in `~/.ssh/known_hosts` as OpenSSH does.
- `batch` runs multi-item operations (copy, move, trash, delete, compress, extract) and reports progress through `Progress`.
- `git/folder.rs` asks the installed `git` for the state of one folder. `git/work.rs` lists the changes of a repository, stages, commits, changes branches, pulls and pushes, `git/diff.rs` reads what has changed in a file, and `git/history.rs` its commits and who wrote each line. `git/program.rs` finds `git` and starts it so that it changes nothing and runs nothing that a repository names. `family.rs` ends a program together with all that it started.
- `tools/` holds the logic behind each power tool: `find`, `checksum` and `tags`.
- `compare` says whether two files are the same (`same_content`), finds the programs that show how they differ (`Places`) and starts one, without a shell. `Comparer` is the choice of the user in the settings.
- `preview` sorts files into kinds, highlights code, parses Markdown and builds hex dumps for Quick View.
- `pdf`, `office` and `media` read PDFs, documents, sound and video for Quick View. `helper` runs them in a process of their own: the same program, started with `--oryn-helper`, which `helper::serve` answers before anything else in `main`. It has a limit on its memory and on its time, and ends when Quick View closes the file. `Helpers` implements the same traits as the readers (`PdfEngine`, `OfficeReader`, `MediaProbe`, `AudioOutput`), so nobody else has to know.
- `settings` stores preferences. Its file has more in it than the window knows, so a change goes through `json_store::set`, which reads the file again and changes one value. `update` checks GitHub for a newer release, plans how to install it on this platform (`Plan`, `Target`), checks both signatures of the release checksums and the download against them ([RELEASING.md](RELEASING.md)), and installs it through an `Installer`: the whole bundle on macOS, the portable `.exe` on Windows, and the binary from the `.tar.gz` on Linux.
- `explorer` puts Oryn into the Explorer of Windows, in the menu of folders or as what opens them, for one user, and takes it back. The installer and the uninstaller ask the program itself for it, with `--oryn-explorer`, so that one place knows the keys. Its tests work on keys in memory, and on Windows under a key of their own.
- `fs_safe` resolves every write inside a root directory, so archive entries and remote names cannot escape it.

The window uses `compare`, `favorites`, `settings`, `folder_compare`, `replace_text`, `git/folder`, `tools/tags`, `update` and `tools/find` of it so far, and `saved_searches` both to read what the user searches for and to keep it. All else waits there, tested, for the tools to come back.

`crates/oryn-app` (edition 2024) is the program. `start.rs` starts the window of `crates/oryn-ui` and gives it the saved favourites and settings, the last folder and the updates, and saves the favourites and settings that the user changes. It also compares two files for the window and opens them in a program. And it searches: the window gets a `find` with `host::Start`, which checks a search and gives back the work, and the host does that on a thread. `searches.rs` keeps the saved searches behind the trait `host::KeepSearches`, and each change reads their file again before it writes. `tags.rs` keeps the tags of files, which go through `Tags::change`, as that reads their file again before it writes. Which tags there are goes through `TagDefs::change` in the same way. `git.rs` looks at repositories. `update.rs` fetches the updates from GitHub.

`crates/oryn-ui` (edition 2024) is the window. It shows and orders folders, finds names, previews pictures, and copies, moves, renames and trashes files, with Undo, or deletes them for good. The crate stands apart from the workspace, with a `Cargo.lock` of its own, because it needs none of the packages of `oryn-app` and `oryn-core`, and nothing but Organza and `oryn-words`:

- `window.rs` owns the state, with the tabs and the files of a pane in `window/pane.rs`. `Window::pane` is always the active one, which all around the files belongs to. The other one swaps places with it when it gets active, and stays in memory while it is hidden. The path is a `PathBar` of `toolbar.rs`: the one at the top, or one in each pane, and `Window::path_bar` says which is in use. The parts send it a `Message` and are told what to show; no part knows another.
- The results of a search (`results.rs`, `window/search.rs`) stand in a tab as a folder does, but each file has a folder of its own. `Open::parent` tells it for every file. `Open::path` is empty for results, so nothing is put there, and `Open::selected` gives whole paths when the files are of several folders, so nothing happens to a file of the same name in another folder. Each `Outcome` says in `went` where files went, also on Undo. `Results::follow` keeps that, and `host/again.rs` follows the files and looks on a thread which of them are still there; the answer comes back through `Window::looked_again`. A file that is gone stays in `Results` unseen, so that Undo can bring it back. The host brings the results in batches, and stops the search when `Window::searching` does not name it any more.
- The files that have a tag stand in a tab in the same way. Their path is `tag:` with the name of the tag. These files can be changed: `Open::selected` gives those of several folders with their whole paths. `Open::is_folder` says whether all files are in one folder.
- Outside `host/` the library reads no disk. The host lists the folders and the files that have a tag, makes the pictures, looks for a folder or a file that the user typed the path of, and does the work on files that `Window` asks for.
- `src/host` is that host. `host::run` runs the window until the user quits. `oryn-app` calls it, and so does `src/bin/oryn-window.rs`, which is for development and is in no release. `browser.rs` answers the window, goes through an update, and asks before it quits while there is work. `work.rs` changes files on a thread of its own, one task at a time. What a task replaces or takes back goes to the Trash. Comparing two files is no such task: `browser.rs` runs it on a thread of its own, so that neither waits for the other. `repositories.rs` looks at the Git repository of each open folder, never twice at once, and rests nine times as long as a look took. `delete.rs` deletes for good, `past.rs` takes things back, and `unfinished.rs` clears up the copies of a program that was killed.
- `system.rs` has what differs between the systems in the window: the word for the Trash, how keys are written, and whether "a" and "A" are one name. All that differs below that is in Organza.
- `cd crates/oryn-ui && cargo run --release --bin oryn-window -- <folder>` opens the window, and `cargo run --release --example measure -- <folder>` times it without one. `cargo run --example picture -- <folder> <file.bmp>` draws it into a file, which CI does on the three systems. `cargo test` runs there too.

`crates/oryn-words` (no dependencies) has the texts of the window in other languages. The English text in the code is the key: `tr!` gives it back as it is, or finds the translation. `build.rs` turns the catalogues in `po/` into sorted tables in the program, so nothing is read or parsed at the start, and a text without holes needs no memory. The language is one value for the whole program. `oryn-app` takes it from the settings or the system, and when the user changes it, `Window::set_settings` builds the window again. The tests read the sources and find each text that cannot be translated.

## Packaging and releases

`scripts/package.sh` builds the release binary and wraps it for the platform it runs on: an `.app` inside a `.dmg` on macOS, an NSIS installer and a portable `.exe` on Windows, and a `.deb` and `.tar.gz` on Linux. `.github/workflows/release.yml` runs it on all three platforms and uploads the results to a draft GitHub release named after the version in `Cargo.toml`. Run the workflow with `publish` on, or push a `v*` tag, to publish it. The macOS app is signed ad hoc unless the Developer ID secrets are set: `MACOS_CERTIFICATE_P12` (base64 of the .p12), `MACOS_CERTIFICATE_PASSWORD` and `MACOS_SIGNING_IDENTITY` sign it, and `APPLE_API_KEY_P8`, `APPLE_API_KEY_ID` and `APPLE_API_ISSUER` (an App Store Connect API key) notarize and staple the app and the `.dmg`. The script stops if the binary links to a library under `/opt/homebrew` or `/usr/local`, because users do not have it. SFTP uses `ssh2` with OpenSSL built in on all three platforms, so that every copy has `mlkem768x25519-sha256`, the key exchange that quantum computers do not break, and links no library of the system. FTPS (`suppaftp`) and the updates (`ureq`) use rustls with `aws-lc-rs`, which asks for `X25519MLKEM768` first. A server that has neither gets the older key exchanges.
