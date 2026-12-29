//! Reading and writing files and clipboard text: which format something is
//! in, and whether the core can handle it or Indigo has to.

use std::sync::OnceLock;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use ketcher_core::model::Struct;
use ketcher_core::{font, ket, mol, sk2, svg};
use ketcher_indigo::{Format, Input};

use resvg::{tiny_skia, usvg};

use crate::error::Error;

/// What reading a file came to.
#[derive(Debug)]
pub enum Read {
    Done(Box<Struct>),
    /// The drawing, and what of the file is not in it.
    Part(Box<Struct>, String),
    /// Indigo has to read this text, and lay it out if it has no coordinates.
    Engine {
        text: String,
        input: Input,
        layout: bool,
    },
    Failed(Error),
}

/// Read a file or pasted text.
pub fn read(bytes: &[u8]) -> Read {
    if bytes.starts_with(b"VjCD0100") {
        // Binary ChemDraw goes to Indigo as base64.
        return Read::Engine { text: BASE64.encode(bytes), input: Input::Auto, layout: false };
    }
    if sk2::is_sk2(bytes) {
        return match sk2::read(bytes) {
            Ok(d) if d.left_out.is_empty() => Read::Done(Box::new(d.doc)),
            Ok(d) => {
                let missing: Vec<&str> = d.left_out.into_iter().collect();
                let text = format!("These are not shown: {}.", missing.join(", "));
                Read::Part(Box::new(d.doc), text)
            }
            Err(e) => Read::Failed(e.into()),
        };
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t.trim_start_matches('\u{feff}').to_string(),
        // Old molfiles are often Latin-1.
        Err(_) => bytes.iter().map(|b| char::from(*b)).collect(),
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Read::Failed(Error::EmptyFile);
    }
    if trimmed.starts_with('{') {
        return match ket::read(trimmed) {
            Ok(s) => Read::Done(Box::new(s)),
            Err(e) => Read::Failed(e.into()),
        };
    }
    let engine = |layout| Read::Engine { text: text.clone(), input: Input::Auto, layout };
    if text.contains("$RDFILE") || text.contains("\n$$$$") && text.matches("\n$$$$").count() > 1 {
        return read_sdf(&text).unwrap_or_else(|| engine(false));
    }
    if ["$RXN", "$MDL", "V2000", "V3000", "M  END"].iter().any(|m| text.contains(m)) {
        return match mol::read(&text) {
            Ok(mut s) => {
                s.rescale();
                Read::Done(Box::new(s))
            }
            // V3000 needs Indigo. For anything else it may be more forgiving, and
            // has better messages if not.
            Err(_) => engine(false),
        };
    }
    let helm = ["PEPTIDE", "RNA", "CHEM", "BLOB"].iter().any(|p| {
        let rest =
            trimmed.strip_prefix(p).map(|r| r.trim_start_matches(|c: char| c.is_ascii_digit()));
        rest.is_some_and(|r| r.starts_with('{'))
    });
    if helm {
        return Read::Engine { text: trimmed.into(), input: Input::Helm, layout: false };
    }
    if trimmed.starts_with('>') {
        // Nearly only the letters of plain bases means it is not a peptide.
        let lines = trimmed.lines().filter(|l| !l.starts_with('>'));
        let text: String = lines.flat_map(str::chars).filter(char::is_ascii_alphabetic).collect();
        let text = text.to_ascii_uppercase();
        let bases = text.chars().filter(|c| "ACGTUN".contains(*c)).count();
        let kind = if bases * 10 < text.len() * 9 {
            "PEPTIDE"
        } else if text.contains('U') {
            "RNA"
        } else {
            "DNA"
        };
        return Read::Engine { text: trimmed.into(), input: Input::Fasta(kind), layout: false };
    }
    if trimmed.starts_with('<') || trimmed.starts_with("VmpDRDAxMDA") {
        return engine(false);
    }
    // One line: SMILES, InChI or the like, which have no coordinates.
    engine(true)
}

/// All molecules of an SDF file, side by side.
fn read_sdf(text: &str) -> Option<Read> {
    if text.contains("$RDFILE") {
        return None;
    }
    let mut all = Struct::default();
    let mut x = 0.0;
    for record in mol::read_sdf(text) {
        let mut s = mol::read(&record.molfile).ok()?;
        s.rescale();
        let Some(b) = s.bounds() else { continue };
        s.translate(ketcher_core::geom::v2(x - b.min.x, -b.center().y));
        x += b.width() + 1.5;
        all.merge(&s);
    }
    Some(Read::Done(Box::new(all)))
}

/// A way to save.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Save {
    Ket,
    Mol,
    Engine(Format),
    Svg,
    Png,
    Pdf,
}

/// Formats to choose from when opening text.
pub const OPENS: [(&str, Option<Input>); 13] = [
    ("Detect automatically", None),
    ("HELM", Some(Input::Helm)),
    ("Peptide, 1-letter codes", Some(Input::Sequence("PEPTIDE"))),
    ("Peptide, 3-letter codes", Some(Input::Sequence("PEPTIDE-3-LETTER"))),
    ("RNA sequence", Some(Input::Sequence("RNA"))),
    ("DNA sequence", Some(Input::Sequence("DNA"))),
    ("FASTA of peptides", Some(Input::Fasta("PEPTIDE"))),
    ("FASTA of RNA", Some(Input::Fasta("RNA"))),
    ("FASTA of DNA", Some(Input::Fasta("DNA"))),
    ("IDT", Some(Input::Idt)),
    ("AxoLabs", Some(Input::AxoLabs)),
    ("BILN", Some(Input::Biln)),
    ("SMARTS", Some(Input::Smarts)),
];

/// Name, file ending and how, in the order of the Save dialog.
pub const SAVES: &[(&str, &str, Save)] = &[
    ("Ket Format", "ket", Save::Ket),
    ("MDL Molfile/Rxnfile V2000", "mol", Save::Mol),
    ("MDL Molfile/Rxnfile V3000", "mol", Save::Engine(Format::MolV3000)),
    ("SDF V2000", "sdf", Save::Engine(Format::SdfV2000)),
    ("SDF V3000", "sdf", Save::Engine(Format::SdfV3000)),
    ("RDF V2000", "rdf", Save::Engine(Format::RdfV2000)),
    ("RDF V3000", "rdf", Save::Engine(Format::RdfV3000)),
    ("Daylight SMARTS", "smarts", Save::Engine(Format::Smarts)),
    ("Daylight SMILES", "smi", Save::Engine(Format::Smiles)),
    ("Extended SMILES", "cxsmi", Save::Engine(Format::ExtendedSmiles)),
    ("Canonical SMILES", "smi", Save::Engine(Format::CanonicalSmiles)),
    ("CML", "cml", Save::Engine(Format::Cml)),
    ("InChI", "inchi", Save::Engine(Format::InChI)),
    ("InChI AuxInfo", "inchi", Save::Engine(Format::InChIAux)),
    ("InChIKey", "inchikey", Save::Engine(Format::InChIKey)),
    ("CDXML", "cdxml", Save::Engine(Format::Cdxml)),
    ("CDX", "cdx", Save::Engine(Format::CdxBase64)),
    ("HELM", "helm", Save::Engine(Format::Helm)),
    ("Sequence (1-letter code)", "seq", Save::Engine(Format::Sequence)),
    ("Sequence (3-letter code)", "seq", Save::Engine(Format::Sequence3Letter)),
    ("FASTA", "fasta", Save::Engine(Format::Fasta)),
    ("IDT", "idt", Save::Engine(Format::Idt)),
    ("AxoLabs", "axolabs", Save::Engine(Format::AxoLabs)),
    ("BILN", "biln", Save::Engine(Format::Biln)),
    ("SVG Document", "svg", Save::Svg),
    ("PNG Image", "png", Save::Png),
    ("PDF Document", "pdf", Save::Pdf),
];

/// The ending a file gets: reactions have their own in the molfile family.
pub fn ending(index: usize, reaction: bool) -> &'static str {
    let (_, ending, how) = SAVES[index];
    match how {
        Save::Mol | Save::Engine(Format::MolV3000) if reaction => "rxn",
        _ => ending,
    }
}

/// Write a molfile, or a reaction if there is an arrow. `None` when it takes Indigo.
pub fn write_mol(s: &Struct) -> Option<String> {
    if !s.monomers.is_empty() {
        return None;
    }
    if s.is_reaction() { mol::write_rxn(s) } else { mol::write(s) }.ok()
}

/// What Indigo gets to save in another format. Only a molfile tells it the
/// shape of brackets, so that is used when it can hold all there is.
pub fn for_engine(s: &Struct) -> String {
    let has_shapes = s.sgroups.values().any(|g| g.brackets.is_some());
    let bare = Struct {
        atoms: s.atoms.clone(),
        bonds: s.bonds.clone(),
        sgroups: s.sgroups.clone(),
        ..Struct::default()
    };
    let molfile = if has_shapes && *s == bare { write_mol(s) } else { None };
    molfile.unwrap_or_else(|| ket::write(s))
}

fn svg_options() -> &'static usvg::Options<'static> {
    static OPTIONS: OnceLock<usvg::Options> = OnceLock::new();
    OPTIONS.get_or_init(|| {
        let mut o = usvg::Options::default();
        let db = o.fontdb_mut();
        for data in [font::REGULAR, font::BOLD, font::ITALIC, font::BOLD_ITALIC] {
            db.load_font_data(data.to_vec());
        }
        db.set_sans_serif_family("Liberation Sans");
        o.font_family = "Liberation Sans".into();
        o
    })
}

/// Render an SVG, scaled by what `scale` makes of its size. The pixels have
/// their alpha multiplied in.
pub fn render_svg(data: &[u8], scale: impl Fn(f32, f32) -> f32) -> Option<([usize; 2], Vec<u8>)> {
    let tree = usvg::Tree::from_data(data, svg_options()).ok()?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let k = scale(w, h);
    let mut map = tiny_skia::Pixmap::new((w * k).ceil() as u32, (h * k).ceil() as u32)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut map.as_mut());
    Some(([map.width() as usize, map.height() as usize], map.take()))
}

/// Pixels of a structure on white. A bond of 40 pixels at 96 to the inch keeps
/// its size on paper at any resolution.
pub fn picture(
    s: &Struct,
    o: &ketcher_core::scene::Options,
    dpi: f32,
) -> Option<([usize; 2], Vec<u8>)> {
    let svg = svg::export(s, o, 10.0);
    // Stay within what programs accept, for very large drawings.
    let scale = |w: f32, h: f32| (dpi / 96.0).min(16000.0 / w.max(h));
    let (size, mut data) = render_svg(svg.as_bytes(), scale)?;
    for p in data.chunks_exact_mut(4) {
        let white = 255 - p[3];
        p[..3].iter_mut().for_each(|c| *c += white);
        p[3] = 255;
    }
    Some((size, data))
}

/// A PDF page as large as the drawing, which stays lines and letters.
pub fn pdf(s: &Struct, o: &ketcher_core::scene::Options) -> Option<Vec<u8>> {
    let svg = svg::export(s, o, 10.0);
    let tree = usvg::Tree::from_data(svg.as_bytes(), svg_options()).ok()?;
    let page = svg2pdf::PageOptions { dpi: 96.0 };
    svg2pdf::to_pdf(&tree, svg2pdf::ConversionOptions::default(), page).ok()
}

/// A PNG file that says how large it is on paper.
pub fn png(size: [usize; 2], pixels: &[u8], dpi: f32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, size[0] as u32, size[1] as u32);
    e.set_color(png::ColorType::Rgba);
    let per_meter = (dpi / 0.0254).round() as u32;
    e.set_pixel_dims(Some(png::PixelDimensions {
        xppu: per_meter,
        yppu: per_meter,
        unit: png::Unit::Meter,
    }));
    e.write_header().ok()?.write_image_data(pixels).ok()?;
    Some(out)
}

pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let packed: String = text.split_whitespace().collect();
    BASE64.decode(packed).ok()
}
pub fn to_base64(bytes: &[u8]) -> String {
    BASE64.encode(bytes)
}
