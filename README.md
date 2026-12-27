# Ketcher in Rust

A port of [Ketcher](https://github.com/epam/ketcher), the chemical structure
editor by EPAM Systems, to Rust and [egui](https://github.com/emilk/egui).

**This is early work.** So far only the headless core exists:

- the molecule model: atoms, bonds, S-groups, R-groups, reactions, shapes, text
- rings, valence and implicit hydrogens
- reading and writing KET, molfile V2000, RXN V2000 and SDF

There is no editor window yet.

## Testing

The tests read the files of Ketcher's own test suite, so they need a Ketcher
checkout:

    KETCHER_DIR=/path/to/ketcher cargo test --release

Without `KETCHER_DIR` they look for one in `../Ketcher-Desktop/ketcher`.

## License

Apache License 2.0, as Ketcher. See [NOTICE](NOTICE) for the work this is
based on and the fonts it includes.
