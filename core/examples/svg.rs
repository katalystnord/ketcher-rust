//! Draw a KET, molfile, RXN or ChemSketch file: `cargo run --example svg -- in.ket out.svg`

use ketcher_core::{ket, mol, scene::Options, sk2, svg};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let [_, input, output] = &args[..] else {
        return Err("usage: svg IN OUT".into());
    };
    let bytes = std::fs::read(input)?;
    let text = String::from_utf8_lossy(&bytes);
    let s = if sk2::is_sk2(&bytes) {
        let drawing = sk2::read(&bytes)?;
        for what in drawing.left_out {
            eprintln!("left out: {what}");
        }
        drawing.doc
    } else if text.trim_start().starts_with('{') {
        ket::read(&text)?
    } else {
        let mut s = mol::read(&text)?;
        s.rescale();
        s
    };
    std::fs::write(output, svg::export(&s, &Options::default(), 10.0))?;
    Ok(())
}
