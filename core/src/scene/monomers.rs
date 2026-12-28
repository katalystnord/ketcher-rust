//! How monomers and their bonds are drawn. Shapes, sizes and colors are
//! Ketcher's, for a scale of 40 pixels.

use super::*;
use crate::monomers::{Class, Kind, Kinds};

const TEXT: Color = [0x33, 0x33, 0x33];
const GRAY: Color = [0x58, 0x58, 0x58];
const NUMBER: Color = [0x7c, 0x7c, 0x7f];
const END: Color = [0x00, 0x97, 0xa8];
const SIDE_CHAIN: Color = [0x43, 0xb5, 0xc0];
const BOLD: Style = Style { bold: true, italic: false };

fn hex(n: u32) -> Color {
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

/// Color of an amino acid by its natural one, and whether its text is dark.
fn peptide_color(analog: &str) -> Option<(Color, bool)> {
    let (color, dark) = match analog {
        "D" => (0xff8c69, true),
        "E" => (0xdc143c, false),
        "K" => (0xb0e0e6, true),
        "H" => (0x007fff, false),
        "O" => (0x2a52be, false),
        "R" => (0x0a12ff, false),
        "Q" => (0xedb4ed, true),
        "Y" => (0xd65cbc, false),
        "U" => (0xca7de3, true),
        "S" => (0x9966cc, false),
        "C" => (0xbf00ff, false),
        "N" => (0x800080, false),
        "T" => (0xff00ff, false),
        "L" => (0x7fff00, true),
        "I" => (0x4cbb17, false),
        "F" => (0x008a00, false),
        "A" => (0x008080, false),
        "W" => (0x50e576, true),
        "P" => (0xd2d900, true),
        "G" => (0xbdb76b, true),
        "M" => (0xfff600, true),
        "V" => (0xffd700, true),
        _ => return None,
    };
    Some((hex(color), dark))
}

fn other_color(analog: &str) -> Color {
    hex(match analog {
        "A" => 0x5adc11,
        "C" | "M" => 0x59d0ff,
        "D" | "Q" => 0xad4551,
        "E" | "N" => 0x93f5f5,
        "F" | "Y" => 0x5656bf,
        "G" => 0xffe97b,
        "H" => 0xbfc9ff,
        "I" | "L" | "V" => 0x50e576,
        "K" | "R" => 0x365cff,
        "P" => 0xf2c5b6,
        "S" | "T" => 0xff8d8d,
        "W" => 0x99458b,
        "U" => 0xff973c,
        _ => 0xcad3dd,
    })
}

/// Body, text and, for modified monomers, the band behind the text.
pub fn monomer_colors(kind: &Kind) -> (Color, Color, Option<Color>) {
    if kind.is_unresolved {
        return (GRAY, WHITE, None);
    }
    if kind.choices > 0 {
        let banded = kind.is_modified && !matches!(kind.class, Class::Chem | Class::Nucleotide);
        return (WHITE, if banded { WHITE } else { BLACK }, banded.then_some([0x85, 0x85, 0x85]));
    }
    let analog = kind.analog.as_str();
    let (body, dark) = match kind.class {
        Class::Peptide => peptide_color(analog).unwrap_or((other_color(analog), true)),
        Class::Sugar => (other_color("R"), false),
        Class::Phosphate => (other_color("P"), true),
        Class::Base => (other_color(analog), true),
        Class::Nucleotide => {
            (other_color(analog), !matches!(analog, "D" | "F" | "K" | "Q" | "R" | "W" | "Y"))
        }
        Class::Chem => ([0xf5, 0xf6, 0xf7], true),
    };
    if !kind.is_modified || matches!(kind.class, Class::Chem | Class::Nucleotide) {
        return (body, if dark { TEXT } else { WHITE }, None);
    }
    // The text turns around, on a band that keeps it readable.
    let band = if dark { TEXT } else { WHITE };
    let mix = |a: u8, b: u8| (0.4 * f64::from(a) + 0.6 * f64::from(b)) as u8;
    let band = [0, 1, 2].map(|i| mix(body[i], band[i]));
    (body, if dark { WHITE } else { TEXT }, Some(band))
}

/// A polygon with its corners rounded off.
fn rounded(points: &[Vec2], r: f64) -> Vec<Seg> {
    let n = points.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (a, p, b) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
        let from = p + (a - p) * (r / a.dist(p));
        let to = p + (b - p) * (r / b.dist(p));
        out.push(if i == 0 { Seg::Move(from) } else { Seg::Line(from) });
        out.push(Seg::Curve(from.lerp(p, 0.6), to.lerp(p, 0.6), to));
    }
    out.push(Seg::Close);
    out
}

/// A line with its corners rounded off.
fn bent(way: &[Vec2], r: f64) -> Vec<Seg> {
    let mut out = vec![Seg::Move(way[0])];
    for w in way.windows(3) {
        let (a, p, b) = (w[0], w[1], w[2]);
        let near = |q: Vec2| p + (q - p) * (r / q.dist(p)).min(0.5);
        let (from, to) = (near(a), near(b));
        out.extend([Seg::Line(from), Seg::Curve(from.lerp(p, 0.55), to.lerp(p, 0.55), to)]);
    }
    out.push(Seg::Line(way[way.len() - 1]));
    out
}

/// Corners of the outline from the middle, in pixels, and their rounding. The
/// circle of a phosphate has none.
pub fn monomer_outline(class: Class) -> (Vec<Vec2>, f64) {
    let square = |r: f64| vec![v2(-r, -r), v2(r, -r), v2(r, r), v2(-r, r)];
    match class {
        Class::Peptide => {
            let (x, y) = (9.04, 15.25);
            (vec![v2(-17.5, 0.), v2(-x, -y), v2(x, -y), v2(17.5, 0.), v2(x, y), v2(-x, y)], 1.0)
        }
        Class::Sugar => (square(14.25), 5.0),
        Class::Base => (vec![v2(0., -15.9), v2(15.9, 0.), v2(0., 15.9), v2(-15.9, 0.)], 1.0),
        Class::Phosphate => (Vec::new(), 14.0),
        Class::Chem => (square(14.75), 0.75),
        Class::Nucleotide => {
            let p = [(0., -15.1), (17.1, -5.), (12.6, 15.), (-12.6, 15.), (-17.1, -5.)];
            (p.map(|(x, y)| v2(x, y)).to_vec(), 1.0)
        }
    }
}

/// The band's corners: as wide as the shape is there.
fn band(class: Class) -> Vec<Vec2> {
    let (middle, edge, h) = match class {
        Class::Peptide => (17.0, 14.3, 5.0),
        Class::Base => (15.2, 10.9, 4.5),
        Class::Phosphate => (13.6, 12.7, 5.0),
        _ => (13.75, 13.75, 5.0),
    };
    let p = [(-middle, 0.), (-edge, -h), (edge, -h), (middle, 0.), (edge, h), (-edge, h)];
    p.map(|(x, y)| v2(x, y)).to_vec()
}

impl Builder<'_> {
    pub(super) fn monomers(&mut self) {
        let s = self.s;
        if s.monomers.is_empty() {
            return;
        }
        let k = self.o.scale / 40.0;
        let kinds = Kinds::of(s);
        let part = self.part.clone();
        // A link between two monomers shown as atoms is a bond in there.
        let is_bond = |id: Id| part.as_ref().is_some_and(|p| p.joined.contains(&id));
        // A bond to a monomer shown as atoms ends at the atom it is bonded to.
        let end_at = |e: &crate::monomers::LinkEnd| {
            let crate::monomers::LinkEnd::Monomer(m, point) = e else { return None };
            part.as_ref()?.point_at(*m, point)
        };
        let is_drawn = |id: Id| part.as_ref().is_some_and(|p| p.owner.values().any(|m| *m == id));
        let mut routes = s.routes(&kinds, self.o.snake);
        routes.retain(|id, r| !is_bond(*id) && r.way.len() >= 2);
        for (id, Route { way, is_side }) in &mut routes {
            let Some(l) = s.links.get(*id) else { continue };
            if part.is_some() {
                if let Some(at) = end_at(&l.ends[0]) {
                    way[0] = at;
                }
                if let Some(at) = end_at(&l.ends[1]) {
                    let last = way.len() - 1;
                    way[last] = at;
                }
            }
            let dash = l.is_hydrogen().then_some((2.0 * k, 2.0 * k));
            // In the snake layout the bonds of side chains stand out.
            let is_side = *is_side && self.o.snake && !l.is_hydrogen();
            let color = if is_side { SIDE_CHAIN } else { TEXT };
            let paint = Paint { stroke: Some(color), width: k, fill: None, dash };
            let way: Vec<Vec2> = way.iter().map(|p| *p * self.o.scale).collect();
            self.path(Item::Link(*id), DATA, bent(&way, 5.0 * k), paint);
        }
        self.scene.routes = routes;

        let places = s.places(&kinds);
        for (id, m) in s.monomers.iter().filter(|(id, _)| !is_drawn(*id)) {
            let (item, kind, c) = (Item::Monomer(id), kinds.get(m), m.pos * self.o.scale);
            let (body, ink, stripe) = monomer_colors(&kind);
            let stroke = match (kind.choices > 0, kind.is_unresolved || kind.class == Class::Chem) {
                (true, _) => Some(GRAY),
                (_, true) => Some(TEXT),
                _ => None,
            };
            let thin = kind.choices > 0 && kind.class != Class::Chem;
            let width = if thin { 0.5 * k } else { k };
            let paint = Paint { stroke, width, fill: Some(body), dash: None };
            let at = |p: &Vec2| c + *p * k;
            let (corners, r) = monomer_outline(kind.class);
            if corners.is_empty() {
                let radius = v2(r, r) * k;
                self.add(item, DATA, Form::Ellipse { center: c, radius, paint });
            } else {
                let corners: Vec<Vec2> = corners.iter().map(at).collect();
                self.path(item, DATA, rounded(&corners, r * k), paint);
            }
            if let Some(color) = stripe {
                let corners: Vec<Vec2> = band(kind.class).iter().map(at).collect();
                let paint = Paint { stroke: None, width: 0.0, fill: Some(color), dash: None };
                self.path(item, DATA, rounded(&corners, k), paint);
            }
            let label = kind.label.as_deref().unwrap_or(&m.alias);
            let size = 6.0 * k;
            let low = if kind.class == Class::Nucleotide { 3.0 * k } else { 0.0 };
            self.text(item, DATA, c + v2(0.0, low), label, size, BOLD, ink);
            if kind.choices > 0 {
                let below = c + v2(0.0, if kind.class == Class::Base { 8.0 } else { 9.5 } * k);
                let n = kind.choices.to_string();
                let radius = v2(if n.len() > 1 { 5.0 } else { 4.0 }, 4.0) * k;
                let line = Some([0xcc, 0xea, 0xee]);
                let paint = Paint { stroke: line, width: 0.5 * k, fill: None, dash: None };
                self.add(item, DATA, Form::Ellipse { center: below, radius, paint });
                self.text(item, DATA, below, &n, size, Style::default(), BLACK);
            }
            let place = places.get(&id).copied().unwrap_or_default();
            if let Some(n) = place.number {
                let corner = match kind.class {
                    Class::Base => v2(-5.0, -14.0),
                    Class::Nucleotide => v2(-15.5, -13.5),
                    _ => v2(-9.0, -18.5),
                };
                self.text(item, DATA, at(&corner), &n.to_string(), size, Style::default(), NUMBER);
            }
            if let Some(end) = place.end {
                self.text(item, DATA, at(&v2(-23.0, -7.0)), end, size, BOLD, END);
            }
        }
    }
}
