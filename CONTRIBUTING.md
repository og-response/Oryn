# Contributing to Oryn

Thanks for your interest in contributing! This guide will help you get started.

## Quick Start

```bash
git clone https://github.com/og-response/Oryn.git
cd Oryn
cargo run -p oryn-app
```

See [README.md](README.md#run-from-source) for the Linux system libraries.

## Development Workflow

1. **Fork** the repository and create a feature branch from `main`.
2. Make your changes — keep commits focused and descriptive.
3. Run the quality checks locally before pushing:

   ```bash
   cargo fmt -p oryn-app -p oryn-core -p oryn-words --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   (cd crates/oryn-ui && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test)
   cargo deny check # when the dependencies change
   ```

4. Open a **Pull Request** against `main`. A draft is checked on Linux and Windows only, and on macOS once it is ready for review.

## Code Style & Architecture

### Rust

- Run `cargo fmt -p oryn-app -p oryn-core -p oryn-words`, and `cargo fmt` in `crates/oryn-ui`, before committing.
- All Clippy warnings are treated as errors in CI (`-D warnings`).
- Prefer `?` and error values over `.unwrap()`, because a panic closes the app.
- Layering:
  - `crates/oryn-core` holds file services, the VFS, safe file operations and the logic behind search, Git, compare, find and replace, checksums, tags, previews and updates. Put testable logic here.
  - `crates/oryn-ui` holds the window, on [Organza](https://github.com/og-response/organza). Outside `src/host` it reads no disk.
  - `crates/oryn-app` is the program: it starts the window and updates Oryn.
  - `crates/oryn-words` holds the languages of the window.
- Run slow work off the UI thread (see `Outbox::start` in `crates/oryn-ui/src/host/browser.rs`).
- Give every interactive element a role and an accessible label.
- A test never touches the Trash of the user. In the unit tests of `oryn-core` and `oryn-ui` what goes to the Trash goes to a temporary folder instead. On macOS a test in `oryn-core` asks for that folder with `trash_view::tests::lock`.

### Texts and languages

- Write every text that a person sees in English in `tr!`: `tr!("New folder")`, `tr!("Search in {folder}", folder = name)`, or with a count `tr!("{count} item", "{count} items", count = files)`. In a constant, use `later!("…")`, and `translated(…)` where it is shown. Do not put a sentence together from pieces, because other languages order them in another way.
- Then run `ORYN_UPDATE_WORDS=1 cargo test -p oryn-words`. It puts the new texts into the catalogues in `crates/oryn-words/po`, where you can fill in the translations you know. A text without a translation is shown in English, so leave it empty rather than guess.
- `cargo test -p oryn-words` fails on a text that is not in `tr!` and on a translation that lacks a value or a plural form. A string that nobody sees goes into `crates/oryn-words/tests/texts/not_words.txt`.
- For a new language, copy `po/ru.po`, set `Language` and `Plural-Forms` in its head, empty the translations, and add the language to `GRAMMARS` in `crates/oryn-words/src/language.rs` and its code to `CFBundleLocalizations` in `crates/oryn-app/packaging/macos/Info.plist`.

## What to Work On

- Check the [Issues](https://github.com/og-response/Oryn/issues) tab for bugs and feature requests.
- Issues labeled **`good first issue`** are great starting points.
- If you want to tackle something larger, open an issue first to discuss the approach.

## Reporting Bugs

Please use the [Bug Report](https://github.com/og-response/Oryn/issues/new?template=bug_report.yml) template and include:

- Steps to reproduce
- Expected vs. actual behavior
- OS and Oryn version

## Suggesting Features

Use the [Feature Request](https://github.com/og-response/Oryn/issues/new?template=feature_request.yml) template.

## License

By contributing, you agree that your contributions will be licensed under the [GNU Affero General Public License v3.0 (AGPL-3.0)](LICENSE).
