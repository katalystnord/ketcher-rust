# nazuchem-kernel

Version 0.3.0 of [nazuchem-kernel](https://crates.io/crates/nazuchem-kernel),
changed in five lines so that it builds with Rust 1.93: `isolate_lowest_one` is
written out, in `src/stereo/drawing/wedging.rs` and
`src/stereo/perception/atoms.rs`, and so is the import in
`src/stereo/pseudoasymmetric.rs`. Its tests are left out. Remove this folder,
and the patch in `Cargo.toml`, once a release builds without it.
