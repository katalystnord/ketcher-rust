//! The ChemDraw structures inside a PowerPoint file.

use std::io::{Cursor, Read};

/// How binary ChemDraw starts.
const CDX: &[u8] = b"VjCD0100\x04\x03";
/// Embedded objects larger than this are not structures.
const LARGEST: u64 = 1 << 28;

/// Each structure as binary ChemDraw, in the order of the file.
pub fn structures(bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for i in 0..archive.len() {
        let Ok(entry) = archive.by_index(i) else { continue };
        if !entry.name().is_ok_and(|n| n.ends_with(".bin")) {
            continue;
        }
        let mut object = Vec::new();
        if entry.take(LARGEST).read_to_end(&mut object).is_ok() {
            out.extend(contents(&object));
        }
    }
    Ok(out)
}

/// What ChemDraw put in an embedded object, if it is one of its own.
fn contents(object: &[u8]) -> Option<Vec<u8>> {
    let mut file = cfb::CompoundFile::open(Cursor::new(object)).ok()?;
    let is = |e: &cfb::Entry| e.is_stream() && e.name().eq_ignore_ascii_case("CONTENTS");
    let path = file.walk().find(is)?.path().to_path_buf();
    let mut out = Vec::new();
    file.open_stream(path).ok()?.take(LARGEST).read_to_end(&mut out).ok()?;
    out.starts_with(CDX).then_some(out)
}
