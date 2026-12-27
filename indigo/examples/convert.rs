//! `convert KET|SMILES|... < IN > OUT`: a command-line converter. With `cip`
//! it adds stereo descriptors and writes KET.

use std::io::Read;

use ketcher_indigo::{Action, Engine, Format, Input};

fn main() -> Result<(), String> {
    let to = std::env::args().nth(1).unwrap_or_default();
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).map_err(|e| e.to_string())?;
    let engine = Engine::find()?;
    let format = match to.to_lowercase().as_str() {
        "cip" => {
            let ket = engine.open(&text, Input::Auto, true, &[])?;
            print!("{}", engine.transform(&ket, &Action::CalculateCip, &[])?);
            return Ok(());
        }
        "ket" => Format::Ket,
        "mol" => Format::MolV2000,
        "smiles" => Format::Smiles,
        "inchi" => Format::InChI,
        "inchikey" => Format::InChIKey,
        "cml" => Format::Cml,
        "cdxml" => Format::Cdxml,
        other => return Err(format!("unknown format {other:?}")),
    };
    print!("{}", engine.convert(&text, Input::Auto, format, &[])?);
    Ok(())
}
