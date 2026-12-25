# Rebuild WordCraft-local 0.22.0 with paragraph settings and selective style guides on Apple silicon

This recipe creates a locally signed macOS installer. It leaves installed applications, profiles, and the default handler for .docx files alone. It uses a new directory for the source, Cargo cache, and compiled objects.

This version includes choosing which styles to load or save and applying paragraph formatting from a style guide. It needs no private style guides or local source bundles. The [previous build recipe](https://github.com/peterstev/wordcraft/tree/d00831646cd2a49f2c48ff773534b1476cdb19f9/packaging/macos/local) still builds the earlier 0.22.0 package.

## Prerequisites

Use Apple silicon macOS with Xcode Command Line Tools, Git, Python 3.9 or newer, Cargo and Rust 1.95.0. Make sure both `rustc --version` and `cargo --version` report 1.95.0. If you use rustup, select this toolchain for the current shell with `export RUSTUP_TOOLCHAIN=1.95.0` after installing it. Start in the directory containing this file. Choose a destination that does not exist.

```sh
python3 rebuild.py "$HOME/WordCraft-recovery-022-styles" --jobs 6
```

For a staged build, run the steps in order with the same directory. Only the fetch step needs network access.

```sh
work="$HOME/WordCraft-recovery-022-styles"
python3 rebuild.py "$work" --step fetch
python3 rebuild.py "$work" --step build --jobs 6
python3 rebuild.py "$work" --step package
```

The installer appears in `packages/` under the chosen directory. The packaging check expands the installer, verifies the signature, version, four Git revisions, launcher and 13 font notices, and checks the document declarations. It never installs or launches a document window. `--step verify` rechecks the pinned source and shared dependency checkout. A second package run refuses to replace a previous installer.

## Sources

| Input | Pinned commit |
| --- | --- |
| [WordCraft fork](https://github.com/peterstev/wordcraft/tree/local/styles-0.22.0) | [7988363a0](https://github.com/peterstev/wordcraft/commit/7988363a052201c406f801dffae0a45eb50c49fe) |
| [craft-libs fork](https://github.com/peterstev/craft-libs/tree/local/styles-0.22.0) | [8173df513](https://github.com/peterstev/craft-libs/commit/8173df5134a9706c48148be52b90af118d234233) |
| [craft-fonts](https://github.com/storytold/craft-fonts/tree/b076417b5880bd4154bd22f00695b1d28c6bea83) | `b076417b5880bd4154bd22f00695b1d28c6bea83` |
| [craft-i18n](https://github.com/storytold/craft-i18n/tree/02f5956811881daad9ea25c87501671b1e140a97) | `02f5956811881daad9ea25c87501671b1e140a97` |

The fork commits capture a local installation. Upstream pull requests are reviewed separately. The app manifest identifies craft-libs by its upstream URL and the local revision. During `cargo fetch --locked` only, Git redirects that URL to the fork. This leaves the project manifests, lockfile and global Git configuration unchanged. The build runs offline with `--frozen`. The release profile uses optimization level 2, 32 codegen units, LTO off and stripped symbols.

The app and launcher are ad hoc signed for local use. The installer is unsigned and unnotarized. Output hashes can vary with compiler paths, signing and package metadata. Compare the source revisions and checks when repeating this build.
