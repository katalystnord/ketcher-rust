//! Text measurement with the bundled Liberation Sans, which has Arial's widths.

use std::sync::OnceLock;

use ttf_parser::Face;

/// Font files by style, for whoever draws the text.
pub static REGULAR: &[u8] = include_bytes!("../data/LiberationSans-Regular.ttf");
pub static BOLD: &[u8] = include_bytes!("../data/LiberationSans-Bold.ttf");
pub static ITALIC: &[u8] = include_bytes!("../data/LiberationSans-Italic.ttf");
pub static BOLD_ITALIC: &[u8] = include_bytes!("../data/LiberationSans-BoldItalic.ttf");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
}

impl Style {
    fn index(self) -> usize {
        usize::from(self.bold) + 2 * usize::from(self.italic)
    }
}

fn face(style: Style) -> &'static Face<'static> {
    static FACES: OnceLock<[Face<'static>; 4]> = OnceLock::new();
    let faces = FACES.get_or_init(|| {
        [REGULAR, BOLD, ITALIC, BOLD_ITALIC]
            .map(|data| Face::parse(data, 0).expect("the bundled fonts are valid"))
    });
    &faces[style.index()]
}

/// Advance width of one line of text.
pub fn width(text: &str, size: f64, style: Style) -> f64 {
    let f = face(style);
    let units: u32 = text
        .chars()
        .map(|c| {
            f.glyph_index(c)
                .and_then(|g| f.glyph_hor_advance(g))
                .unwrap_or(0)
        })
        .map(u32::from)
        .sum();
    f64::from(units) * size / f64::from(f.units_per_em())
}

/// Height above the baseline.
pub fn ascent(size: f64) -> f64 {
    let f = face(Style::default());
    f64::from(f.ascender()) * size / f64::from(f.units_per_em())
}

/// Height of a line, from ascender to descender.
pub fn height(size: f64) -> f64 {
    let f = face(Style::default());
    f64::from(f.ascender() - f.descender()) * size / f64::from(f.units_per_em())
}
