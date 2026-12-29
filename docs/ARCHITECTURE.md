# Oryn architecture

Oryn is a native Rust app. The interface is drawn on the GPU, with no WebView, HTML, CSS or JavaScript: with [GPUI Kit](https://crates.io/crates/gpui-kit) on Windows and Linux, and with [Organza](https://github.com/og-response/organza) on macOS. The repository is one Cargo workspace with two crates, and a third beside it for the window on macOS.

```mermaid
graph TD
    subgraph App ["crates/oryn-app (GPUI, Windows and Linux)"]
        Workspace["Workspace: sidebar, header, tabs, dialogs, jobs"]
        Panes["FilePane: list, grid and column views"]
        Tools["Tool sheets: search, Git, compare, duplicates, checksums, disk, tags, replace, SFTP"]
        Quick["Quick View and the terminal drawer"]
        Workspace --> Panes
        Workspace --> Tools
        Workspace --> Quick
    end

    subgraph Core ["crates/oryn-core"]
        Services["services: listing, transfer, delete, archives, watcher, SFTP and FTP"]
        Vfs["vfs: local disk and archives"]
        Logic["tools, search, compare, git, preview, settings, update"]
        Safe["fs_safe: path-safe writes"]
    end

    App --> Core
    Services --> Safe
```

## Crates

`crates/oryn-core` (edition 2021) has no UI code, so everything in it is unit tested:

- `services/` lists folders, copies and moves with progress, deletes or trashes, packs and unpacks archives, watches folders and talks to SFTP, FTPS and FTP servers. `services/remote/session.rs` hides which protocol a server uses behind one `RemoteSession`.
- `batch` runs multi-item operations (copy, move, trash, delete, compress, extract) and reports progress through `Progress`.
- `tools/` holds the logic behind each power tool: `find`, `repo` (Git), `dircmp`, `checksum`, `tags` and `textreplace`.
- `preview` sorts files into kinds, highlights code, parses Markdown and builds hex dumps for Quick View.
- `settings` stores preferences. `update` checks GitHub for a newer release, plans how to install it on this platform (`Plan`, `Target`), checks the signature of the release checksums and the download against them ([RELEASING.md](RELEASING.md)), and installs it through an `Installer`: the whole bundle on macOS, the portable `.exe` on Windows, and the binary from the `.tar.gz` on Linux.
- `fs_safe` resolves every write inside a root directory, so archive entries and remote names cannot escape it.

`crates/oryn-app` (edition 2024) is the program. `update.rs` is the same everywhere. On macOS `mac.rs` starts the window of `crates/oryn-ui` and gives it the saved favourites, the last folder and the updates. All else is the GPUI interface, which is built for Windows and Linux only:

- `workspace.rs` owns the window: the two pane stacks, tabs, the header and toolbar, settings, the command palette, the context menu, the job bar, the folder watcher and the update check. Its submodules under `workspace/` split these parts out.
- `pane.rs` is one file list with its cursor, selection, sorting, filter and the three views.
- `tools/` has one entity per power tool, hosted in a sheet by `workspace/tool_sheet.rs`. Slow work runs off the UI thread through `tools::run_bg`.
- `quick_view.rs` and `terminal.rs` (alacritty_terminal and portable-pty) are the overlays.
- `theme.rs` holds the six accent trays and the palette; `icons.rs` maps file types to Lucide and Oryn icons.

`crates/oryn-ui` (edition 2024) is the window on macOS, on [Organza](https://github.com/og-response/organza). It shows and orders folders, finds names, previews pictures, and copies, moves, renames and trashes files, with Undo. The crate stands apart from the workspace, with a `Cargo.lock` of its own, because it needs none of the packages of the other two crates:

- `window.rs` owns the state. The parts send it a `Message` and are told what to show; no part knows another.
- Outside `host/` the library reads no disk. The host lists the folders, makes the pictures and does the work on files that `Window` asks for.
- `src/host` is that host on macOS. `host::run` runs the window until the user quits. `oryn-app` calls it, and so does `src/bin/oryn-window.rs`, which is for development and is in no release. `browser.rs` answers the window, goes through an update, and asks before Cmd+Q while there is work. `work.rs` changes files on a thread of its own, one task at a time. What a task replaces or takes back goes to the Trash. `past.rs` takes things back, and `unfinished.rs` clears up the copies of a program that was killed.
- `cd crates/oryn-ui && cargo run --release --bin oryn-window -- <folder>` opens the window, and `cargo run --release --example measure -- <folder>` times it without one. `cargo test` runs there too.

## Packaging and releases

`scripts/package.sh` builds the release binary and wraps it for the platform it runs on: an `.app` inside a `.dmg` on macOS, an NSIS installer and a portable `.exe` on Windows, and a `.deb` and `.tar.gz` on Linux. `.github/workflows/release.yml` runs it on all three platforms and uploads the results to a draft GitHub release named after the version in `Cargo.toml`. Run the workflow with `publish` on, or push a `v*` tag, to publish it. The macOS app is signed ad hoc unless the Developer ID secrets are set: `MACOS_CERTIFICATE_P12` (base64 of the .p12), `MACOS_CERTIFICATE_PASSWORD` and `MACOS_SIGNING_IDENTITY` sign it, and `APPLE_API_KEY_P8`, `APPLE_API_KEY_ID` and `APPLE_API_ISSUER` (an App Store Connect API key) notarize and staple the app and the `.dmg`. The script stops if the binary links to a library under `/opt/homebrew` or `/usr/local`, because users do not have it. SFTP uses `ssh2` with OpenSSL built in on macOS for the same reason, and FTPS uses `suppaftp` with rustls, so it links no system TLS library.

## Performance (Linux, 2026-11-22)

Measured on a 4-core cloud VM under Xvfb with Mesa lavapipe (CPU Vulkan), release build.

| Check | Result |
| --- | --- |
| Builds against `gpui-kit = "=0.10.0"` | Yes, with Rust 1.100 |
| 100,050-row folder, listing time | 180 ms (3 runs: 182, 182, 179) |
| Scroll frame time, 100k rows vs 2k rows | 47.9 ms vs 46.7 ms; flat with list size |
| Idle memory (PSS), demo folders, 3 runs | 152 MiB (155,617 to 156,041 kB) |
| Idle memory (PSS), 100k-row folder | 180 to 189 MiB |
| Terminal (alacritty_terminal + portable-pty) | Shell, colours, cursor, resize |
| Accent trays from DESIGN.md | All six |

Frame times and memory include CPU rasterisation by lavapipe, which a real GPU does not pay. The same software-rendering setup measured Tauri at about 336 MiB PSS in HeyVasily/rust-desktop-comparison.
