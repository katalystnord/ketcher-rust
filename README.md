# Ketcher in Rust

A port of [Ketcher](https://github.com/epam/ketcher), the chemical structure
editor by EPAM Systems, to Rust and [egui](https://github.com/emilk/egui). It
is one native program: no browser, no server.

**This is young.** Small molecules and reactions work with Ketcher's tools,
shortcuts, dialogs and templates, and the Macromolecules mode has its layouts,
library, RNA builder and sequence typing. [PORTING.md](PORTING.md) goes through
it part by part. No release has been made yet.

## Running it

You need Rust 1.93 or newer, and Python 3 once, to download EPAM's Indigo
library:

    python3 scripts/fetch-engine.py
    cargo run --release -p ketcher

A file can be given as an argument. Without Indigo the program runs, but
SMILES, InChI, layout, checks and calculated values do not.

To pack it as an AppImage on Linux, after a release build:

    python3 scripts/appimage.py

## Testing

    KETCHER_DIR=/path/to/ketcher cargo test --release

Part of the tests read the files of Ketcher's own test suite, so they need a
Ketcher checkout. Without `KETCHER_DIR` they look for one in
`../Ketcher-Desktop/ketcher`.

## License

Apache License 2.0, as Ketcher. See [NOTICE](NOTICE) for the work this is
based on and what it includes.
