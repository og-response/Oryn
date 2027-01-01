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

<p align="center">
  <img src="assets/window.png" width="900" alt="A folder with pictures in Oryn: tabs at the top, places at the left, a preview at the right" />
</p>

## What you can do

Oryn looks and works the same on macOS, Windows, and Linux:

- Open folders in tabs and in two panes, as a list, a grid or columns, sort them, and search by name. Search all folders below by name, text, size and date.
- See pictures in the grid, and the picture, size and dates of the selected file beside it.
- Look into a file without opening it: text, code, Markdown, pictures, or its bytes.
- See how large a folder is, and change the permissions of files, or their attributes on Windows.
- Copy, move and rename files, one or many, make folders, and put files in the Trash. Undo takes each of these back.
- Work in a terminal under the files, which goes along to the folder that is open.
- Nothing is replaced without asking, and a replaced file goes to the Trash.

This window is new, and it is the only one now. It does not have all that the earlier one had: changing files on servers and some of the tools are not in it yet. See [the feature guide](docs/FEATURES.md) for what it has and what it lacks, and [keyboard shortcuts](docs/SHORTCUTS.md) for the keys.

## Install

Download the latest build from [Releases](https://github.com/og-response/Oryn/releases/latest):

- macOS 14 or newer (Apple silicon): `Oryn_<version>_aarch64.dmg`
- Windows: `Oryn_<version>_x64-setup.exe`, or the portable `.exe`
- Linux: `oryn_<version>_amd64.deb`, or the `.tar.gz`

Oryn checks GitHub for a newer release when it starts and every four hours while it is open, and shows an Update button at the bottom of the window. Click it to download, verify and install the update, and then Restart to update. The `.deb` is updated through your package manager instead. Turn the check off with Look for updates in Settings, or start Oryn with the environment variable `ORYN_NO_UPDATE_CHECK` set.

## Run from source

Oryn is a native Rust app with no WebView, built on [Organza](https://github.com/og-response/organza). You need a recent stable Rust toolchain. On Linux, install what it builds and draws with first:

```sh
sudo apt-get install build-essential perl pkg-config libasound2-dev libvulkan1 libharfbuzz0b libfreetype6 libfontconfig1 \
  libwayland-client0 libxcb1 libxkbcommon0 libxkbcommon-x11-0 libgdk-pixbuf-2.0-0
```

On Windows, install [Strawberry Perl](https://strawberryperl.com) as well. OpenSSL is built from source, and that needs Perl.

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
cd crates/oryn-ui && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

`scripts/package.sh` builds the installers for the platform it runs on into `dist/`. The window lives in `crates/oryn-ui`, and `crates/oryn-app` is the program that starts it and updates itself; file services, the VFS and the logic behind every tool live in `crates/oryn-core`. See [architecture](docs/ARCHITECTURE.md) and [contributing](CONTRIBUTING.md) for the repository layout and development conventions.

## License

Oryn is licensed under [AGPL-3.0](LICENSE).
