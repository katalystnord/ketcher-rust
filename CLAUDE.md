# Ketch

Called ketcher-rust until January 2027. A port of EPAM's Ketcher to Rust and egui.

- `core/`: headless. Model, topology, file formats, drawing (`scene.rs`) and
  every tool's behavior (`editor.rs`). No UI and no I/O here.
- `indigo/`: loads EPAM's Indigo library and calls it as Ketcher does.
- `app/`: the egui window. It draws the scene, passes the pointer on and holds
  the dialogs. `cargo run -p ketch --example screenshots -- FOLDER` takes
  pictures of it without a screen; look at them after changing the layout.
- Test clicks must hold the button for some frames, as `click` in
  `app/tests/window.rs` does. Shorter ones hide bugs.
- `vendor/`: a crate that had to be changed; see the README there.
- `tools/gen_tables.py`: regenerates `core/src/elements.rs` and
  `core/data/rings.sdf` from a Ketcher checkout. Do not edit those by hand.
- Behavior follows upstream. When unsure, read the TypeScript source, not
  memory, and test against upstream's own files.
- File formats must keep everything they read, including what the program
  does not understand.
- Credits go in README and NOTICE, never in an About dialog.
