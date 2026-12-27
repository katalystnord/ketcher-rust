# Ketcher in Rust

A port of EPAM's Ketcher to Rust and egui.

- `core/`: headless. Model, topology, file formats. No UI and no I/O here.
- `tools/gen_tables.py`: regenerates `core/src/elements.rs` and
  `core/data/rings.sdf` from a Ketcher checkout. Do not edit those by hand.
- Behavior follows upstream. When unsure, read the TypeScript source, not
  memory, and test against upstream's own files.
- File formats must keep everything they read, including what the program
  does not understand.
- Credits go in README and NOTICE, never in an About dialog.
