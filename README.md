# Ketch

Ketch is a port of [Ketcher](https://github.com/epam/ketcher), the chemical
structure editor by EPAM Systems, to Rust and
[egui](https://github.com/emilk/egui). It is one native program: no browser, no
server. The name is a nod to Ketcher, to sketching, and to *kemi*, Swedish for
chemistry. Until version 0.3.1 it was called ketcher-rust.

**This is young.** Small molecules and reactions work with Ketcher's tools,
shortcuts, dialogs and templates, and the Macromolecules mode has its layouts,
library, RNA builder and sequence typing. [PORTING.md](PORTING.md) goes through
it part by part.

Repeating units of polymers can be drawn by clicking two bonds with the S-Group
tool, and written out as a whole chain. Other additions to Ketcher are the
weights of polymer chains, keys that grow rings or go from atom to atom, typed
groups such as Boc, turning a molecule until a bond is level, curved arrows that
stay at their atoms and bonds, aligning, journal styles, PDF, a button that gives
a drawing its shape in space, Haworth and Fischer projections of sugars, structures
from chemical names and names for structures, and opening ChemSketch files (`.sk2`).

## Installing

The [releases](https://github.com/katalystnord/ketch/releases) have an
AppImage for Linux, which runs once it is made executable, a `.deb` for Debian 12
and Ubuntu 22.04 or newer, and archives for Windows and Intel Macs. Those two are
not signed, so the system warns about them. The `.deb` installs with

    sudo apt install ./ketch_0.4.0_amd64.deb

and starts from the menu, or as `ketch`.

## Building it

You need Rust 1.93 or newer, and Python 3 once, to download EPAM's Indigo
library:

    python3 scripts/fetch-engine.py
    cargo run --release -p ketch

A file can be given as an argument. Without Indigo the program runs, but
SMILES, InChI, names, layout, checks and calculated values do not.

To pack it as an AppImage or a `.deb` on Linux, after a release build:

    python3 scripts/appimage.py
    python3 scripts/deb.py

## Testing

    KETCHER_DIR=/path/to/ketcher cargo test --release

Part of the tests read the files of Ketcher's own test suite, so they need a
Ketcher checkout. Without `KETCHER_DIR` they look for one in
`../Ketcher-Desktop/ketcher`.

## License

Apache License 2.0, as Ketcher. See [NOTICE](NOTICE) for the work this is
based on and what it includes.

The chemical names come from [nazuchem](https://crates.io/crates/nazuchem) by
Ameyanagi, out of the drawing program
[ReShiki](https://github.com/Ameyanagi/ReShiki). It is a port to Rust of OPSIN by
Daniel Lowe and of openclatura. The structures of some everyday names are from
[PubChem](https://pubchem.ncbi.nlm.nih.gov).
