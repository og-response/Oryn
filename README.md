<p align="center">
  <img src="assets/branding/app-icon.png" width="96" height="96" alt="Oryn app icon" />
</p>

<h1 align="center">Oryn</h1>

<p align="center">
  A file manager for macOS, Windows, and Linux.<br />
  Move files, browse projects, and work from the keyboard.
</p>

<p align="center">
  <a href="https://github.com/og-response/Oryn/actions/workflows/ci.yml"><img src="https://github.com/og-response/Oryn/actions/workflows/ci.yml/badge.svg" alt="CI status" /></a>
  <a href="https://codecov.io/gh/og-response/Oryn"><img src="https://codecov.io/gh/og-response/Oryn/branch/main/graph/badge.svg" alt="Codecov coverage" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-AGPL--3.0-blue.svg" alt="AGPL-3.0 license" /></a>
</p>

https://github.com/user-attachments/assets/e4cbcd2c-efbd-400e-9108-5d95ae87fe34

<p align="center">
  <sub>60-second showreel: two panes, copy and rename, search, Git, terminal, SFTP, and the app on macOS, Windows, and Linux. <a href="assets/showcase/oryn_showreel.mp4">Full-quality version</a> (1080p, 60 fps).</sub>
</p>

<p align="center">
  <video src="assets/showcase/oryn_promo.mp4" controls playsinline preload="metadata" width="100%"></video>
</p>

https://github.com/user-attachments/assets/342674fb-085d-4427-b835-71c7cf2768bb

## See it in use

Each panorama blends two steps of the same task. The original screenshots are linked below each image.

### Move files, then rename a batch

Select files in one pane and copy them to the folder in the other. The transfer stays visible while you continue browsing. The rename dialog shows the selected filenames before you apply a change.

![Panorama of files being copied from Downloads to Press Kit and selected in the multi-rename dialog](assets/showcase/flow_transfer_rename.png)

[Transfer screenshot](assets/showcase/03_dual_pane_transfer.png) · [Rename screenshot](assets/showcase/06_multi_rename_tool.png)

### Browse a project, then open a terminal there

The file list shows the current path and Git branch. Open the terminal drawer to run a command in that directory.

![Panorama of Rust source files in the services folder and a terminal opened in that directory](assets/showcase/flow_project_terminal.png)

[Project screenshot](assets/showcase/10_code_navigation.png) · [Terminal screenshot](assets/showcase/09_integrated_terminal.png)

### Check a change, then read its diff

Git status appears beside files and folders. Open the Git panel to inspect the changed lines.

![Panorama of a modified Git folder badge and the related source diff in Oryn](assets/showcase/flow_git_diff.png)

[Status screenshot](assets/showcase/07_git_status_badges.png) · [Diff screenshot](assets/showcase/08_git_diff_viewer.png)

## What you can do

On Windows and Linux:

- Work in two independent panes with tabs and list, grid, or column views. Copy or move a selection between panes; rename several files with a preview.
- Preview files, edit text, search by name or content, and browse ZIP and TAR archives.
- See Git status in the file list, inspect diffs, and use a terminal in the current directory.
- Connect to remote directories over SFTP, FTPS or FTP.

On macOS Oryn has a new window with tabs, a list and a grid, search by name, picture previews, and copy, move, rename and Trash with Undo. It has one pane, and the terminal, servers, Git and the other tools are not in it yet. The pictures and videos above show Oryn on Windows and Linux.

See [the feature guide](docs/FEATURES.md) for the full list and [keyboard shortcuts](docs/SHORTCUTS.md) for the keymap. For a quick start on Windows and Linux: `Tab` switches panes, `F5` copies to the other pane, `F6` moves, and `F9` toggles the terminal.

## Install

Download the latest build from [Releases](https://github.com/og-response/Oryn/releases/latest):

- macOS 14 or newer (Apple silicon): `Oryn_<version>_aarch64.dmg`
- Windows: `Oryn_<version>_x64-setup.exe`, or the portable `.exe`
- Linux: `oryn_<version>_amd64.deb`, or the `.tar.gz`

Oryn checks GitHub for a newer release when it starts.

- On Windows and Linux an Update button appears in the header. Click it to download, verify and install the update, and Oryn restarts on the new version. The `.deb` is updated through your package manager instead. You can turn the check off in Settings.
- On macOS the button is at the bottom of the window. Click Update to get, verify and install the new version, then Restart to update to open it. The new window has no Settings yet. If you had turned the check off before, it stays off.

## Run from source

Oryn is a native Rust app with no WebView, built on [GPUI Kit](https://crates.io/crates/gpui-kit) on Windows and Linux and on [Organza](https://github.com/og-response/organza) on macOS. You need a recent stable Rust toolchain. On Linux, install the GPU and windowing libraries first:

```sh
sudo apt-get install libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev \
  libx11-xcb-dev libxcb1-dev libfontconfig-dev libfreetype-dev libzstd-dev libssl-dev
```

Then:

```sh
git clone https://github.com/og-response/Oryn.git
cd Oryn
cargo run -p oryn-app --release
```

To check a local change:

```sh
cargo fmt -p oryn-app -p oryn-core --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

`scripts/package.sh` builds the installers for the platform it runs on into `dist/`. The interface lives in `crates/oryn-app`, and for macOS in `crates/oryn-ui`; file services, the VFS and the logic behind every tool live in `crates/oryn-core`. See [architecture](docs/ARCHITECTURE.md) and [contributing](CONTRIBUTING.md) for the repository layout and development conventions.

## License

Oryn is licensed under [AGPL-3.0](LICENSE).
