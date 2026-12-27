//! Draw a KET, molfile or RXN file: `cargo run --example svg -- in.ket out.svg`

use ketcher_core::{ket, mol, scene::Options, svg};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let [_, input, output] = &args[..] else {
        return Err("usage: svg IN OUT".into());
    };
    let text = std::fs::read_to_string(input)?;
    let s = if text.trim_start().starts_with('{') {
        ket::read(&text)?
    } else {
        let mut s = mol::read(&text)?;
        s.rescale();
        s
    };
    std::fs::write(output, svg::export(&s, &Options::default(), 10.0))?;
    Ok(())
}
