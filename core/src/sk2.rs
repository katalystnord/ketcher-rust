//! Reading ChemSketch files. There is no public description of the format; this
//! follows what was found in real files. Every record says how long it is, so
//! that whatever is not known can be passed over.
//!
//! A page is 300 units to the inch, with y pointing down.

use std::collections::{BTreeMap, BTreeSet};

use crate::elements::by_number;
use crate::geom::{Rect, Vec2, v2};
use crate::haptic::{AttachmentGroup, HapticEnd, is_center};
use crate::model::{
    Arrow, ArrowMode, Atom, AttachmentPoint, Bond, BondKind, BondStereo, Brackets, Id, Paragraph,
    SGroup, SGroupKind, Shape, ShapeMode, Struct, Text, TextRun,
};

const MARK: &[u8] = b"\x0a\x00(C) ACD $$";
/// The usual length of a bond.
const BOND: f64 = 83.0;
const UNITS_PER_POINT: f64 = 300.0 / 72.0;
/// Sizes of text in KET files are for bonds of this length.
const PIXELS_PER_BOND: f64 = 40.0;
/// Groups in groups, and structures in labels, are not nested deeper.
const DEEPEST: usize = 16;
/// Behind a label with more atoms than this, rings are laid out as chains.
const MOST_WITH_RINGS: usize = 300;
/// Without an isotope the number is far larger.
const MAX_ISOTOPE: i16 = 999;
/// Straight pieces for one of a curve.
const CURVE_STEPS: u32 = 8;

const OBJECT: &str = "an embedded object";
const DAMAGED: &str = "something that is damaged";
const UNKNOWN: &str = "something of an unknown kind";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sk2Error {
    NotSk2,
    Damaged,
}

impl std::fmt::Display for Sk2Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Sk2Error::NotSk2 => "This is not a ChemSketch file.",
            Sk2Error::Damaged => "This ChemSketch file is damaged.",
        })
    }
}

impl std::error::Error for Sk2Error {}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Drawing {
    pub doc: Struct,
    /// What is in the file but not in the drawing.
    pub left_out: BTreeSet<&'static str>,
}

pub fn is_sk2(bytes: &[u8]) -> bool {
    bytes.starts_with(MARK)
}

pub fn read(bytes: &[u8]) -> Result<Drawing, Sk2Error> {
    if !is_sk2(bytes) {
        return Err(Sk2Error::NotSk2);
    }
    let mut page = Page::default();
    page.document(bytes).ok_or(Sk2Error::Damaged)?;
    Ok(page.finish())
}

/// Little-endian values, one after the other. `None` is past the end.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (now, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(now)
    }
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
    fn u8(&mut self) -> Option<u8> {
        self.array().map(u8::from_le_bytes)
    }
    fn i8(&mut self) -> Option<i8> {
        self.array().map(i8::from_le_bytes)
    }
    fn i16(&mut self) -> Option<i16> {
        self.array().map(i16::from_le_bytes)
    }
    fn i32(&mut self) -> Option<i32> {
        self.array().map(i32::from_le_bytes)
    }
    fn bool(&mut self) -> Option<bool> {
        self.u8().map(|b| b != 0)
    }
    fn f32(&mut self) -> Option<f64> {
        let v = f64::from(self.array().map(f32::from_le_bytes)?);
        (v.abs() < 1e7).then_some(v)
    }
    fn point(&mut self) -> Option<Vec2> {
        Some(v2(self.f32()?, self.f32()?))
    }
    fn index(&mut self) -> Option<Option<usize>> {
        self.i16().map(|i| usize::try_from(i).ok())
    }
    /// So many bytes as a 16-bit number says.
    fn short(&mut self) -> Option<Bytes<'a>> {
        let n = u16::from_le_bytes(self.array()?);
        self.take(n.into()).map(Bytes)
    }
    /// So many bytes as a 32-bit number says.
    fn long(&mut self) -> Option<Bytes<'a>> {
        let n = usize::try_from(self.i32()?).ok()?;
        self.take(n).map(Bytes)
    }
    /// The same, but the number counts itself.
    fn counted(&mut self) -> Option<Bytes<'a>> {
        let n = usize::try_from(self.i32()?).ok()?;
        self.take(n.checked_sub(4)?).map(Bytes)
    }
    /// A style or an object: what it is, and its content.
    fn record(&mut self) -> Option<(u8, Bytes<'a>)> {
        let kind = self.u8()?;
        let content = match self.u8()? {
            0 => self.long()?,
            n => Bytes(self.take(n.into())?),
        };
        Some((kind, content))
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Font {
    /// In half points.
    size: i16,
    flags: u16,
    is_symbol: bool,
}

#[derive(Debug, Clone, Copy)]
struct Heads {
    /// At the end of both lines, and at their beginning.
    codes: [u8; 4],
    gap: i16,
}

#[derive(Debug, Clone, Copy)]
enum Style {
    Pen { is_dashed: bool },
    Font(Font),
    Heads(Heads),
    Other,
}

fn read_style(kind: u8, mut b: Bytes) -> Option<Style> {
    Some(match kind {
        1 => {
            b.take(3)?;
            Style::Pen { is_dashed: b.u8()? > 1 }
        }
        3 => {
            let version = b.u8()?;
            let (size, flags) = (b.i16()?, u16::from_le_bytes(b.array()?));
            b.take(4)?;
            let n = b.u8()?;
            let is_symbol = b.take(n.into())?.eq_ignore_ascii_case(b"symbol");
            b.i16()?;
            let charset = if version > 0 { b.i16()? } else { 0 };
            Style::Font(Font { size, flags, is_symbol: is_symbol || charset == 2 })
        }
        4 => {
            b.take(3)?;
            Style::Heads(Heads { codes: b.array()?, gap: b.i16()? })
        }
        _ => Style::Other,
    })
}

/// A point of a line, with the handles of curves into and out of it.
#[derive(Debug, Clone, Copy)]
struct Node {
    at: Vec2,
    into: Option<Vec2>,
    out: Option<Vec2>,
}

#[derive(Debug, Clone, Default)]
struct Path {
    nodes: Vec<Node>,
    is_closed: bool,
}

impl Path {
    fn read(b: &mut Bytes) -> Option<Path> {
        let count = b.i16()?;
        let is_closed = b.bool()?;
        let node = |_| {
            let bits = b.u8()?;
            let at = b.point()?;
            let into = if bits & 0x80 != 0 { Some(b.point()?) } else { None };
            let out = if bits & 0x02 != 0 { Some(b.point()?) } else { None };
            Some(Node { at, into, out })
        };
        Some(Path { nodes: (0..count).map(node).collect::<Option<_>>()?, is_closed })
    }

    fn is_curved(&self) -> bool {
        self.nodes.iter().any(|n| n.into.is_some() || n.out.is_some())
    }

    /// Curves become short straight lines.
    fn points(&self) -> Vec<Vec2> {
        let mut out: Vec<Vec2> = self.nodes.first().map(|n| n.at).into_iter().collect();
        let around = self.nodes.first().filter(|_| self.is_closed);
        for (a, b) in self.nodes.iter().zip(self.nodes.iter().skip(1).chain(around)) {
            if a.out.is_none() && b.into.is_none() {
                out.push(b.at);
                continue;
            }
            let p = a.at + a.out.unwrap_or_default();
            let q = b.at + b.into.unwrap_or_default();
            out.extend((1..=CURVE_STEPS).map(|i| {
                let t = f64::from(i) / f64::from(CURVE_STEPS);
                let (x, y, z) = (a.at.lerp(p, t), p.lerp(q, t), q.lerp(b.at, t));
                x.lerp(y, t).lerp(y.lerp(z, t), t)
            }));
        }
        out
    }

    /// The box whose sides, or the middles of whose sides, have all the nodes.
    fn as_box(&self) -> Option<Rect> {
        let r = Rect::of_points(self.nodes.iter().map(|n| n.at))?;
        let near = |a: f64, b: f64| (a - b).abs() < 1.0;
        let is_on = |p: Vec2| {
            let (x, y) = (near(p.x, r.min.x) || near(p.x, r.max.x), near(p.y, r.min.y));
            let (y, c) = (y || near(p.y, r.max.y), r.center());
            x && (y || near(p.y, c.y)) || y && near(p.x, c.x)
        };
        (self.nodes.len() >= 4 && self.nodes.iter().all(|n| is_on(n.at))).then_some(r)
    }
}

/// What ties atoms to the brackets around them.
type Tie = [u8; 16];

#[derive(Debug, Clone)]
struct RawAtom {
    /// The number of the element less one, or one of the two below.
    element: i16,
    charge: i32,
    is_charge_set: bool,
    isotope: Option<i32>,
    at: Vec2,
    label: String,
    fragment: Option<RawMolecule>,
    ties: Vec<Tie>,
}

const LABEL: i16 = -1;
const POINT: i16 = -2;

#[derive(Debug, Clone, Copy)]
struct RawBond {
    ends: [usize; 2],
    kind: u8,
}

/// Electrons that are spread over a number of bonds, in the order they follow
/// each other.
#[derive(Debug, Clone)]
struct Spread {
    bonds: Vec<usize>,
    /// The point in their middle.
    center: Option<usize>,
}

#[derive(Debug, Clone, Default)]
struct RawMolecule {
    atoms: Vec<RawAtom>,
    bonds: Vec<RawBond>,
    spread: Vec<Spread>,
    /// The atom that has the bond out of a label.
    way_out: usize,
}

impl RawMolecule {
    fn read(b: &mut Bytes, depth: usize) -> Option<RawMolecule> {
        if depth > DEEPEST {
            return None;
        }
        b.u8()?;
        let flags = b.u8()?;
        let count = b.i16()?;
        let atoms = (0..count).map(|_| RawAtom::read(b.short()?, depth)).collect::<Option<_>>()?;
        let count = b.i16()?;
        let bonds = (0..count).map(|_| RawBond::read(b.short()?)).collect::<Option<_>>()?;
        let way_out = b.index()?.unwrap_or(0);
        let mut m = RawMolecule { atoms, bonds, way_out, spread: vec![] };
        // The rest of what is in a label has to be passed over exactly.
        if b.i16()? != 0 {
            return (depth == 0).then_some(m);
        }
        if flags & 0x01 != 0 {
            b.take(5)?;
        }
        if flags & 0x04 != 0 {
            let count = b.i16()?;
            m.spread = (0..count).map(|_| Spread::read(b.counted()?)).collect::<Option<_>>()?;
        }
        if flags & 0x08 != 0 {
            return (depth == 0).then_some(m);
        }
        if flags & 0x80 != 0 {
            b.counted()?;
        }
        Some(m)
    }
}

impl Spread {
    fn read(mut b: Bytes) -> Option<Spread> {
        b.take(3)?;
        b.counted()?;
        let count = b.i16()?;
        let bonds = (0..count).map(|_| b.index()?).collect::<Option<_>>()?;
        Some(Spread { bonds, center: b.index()? })
    }
}

impl RawBond {
    fn read(mut b: Bytes) -> Option<RawBond> {
        b.take(7)?;
        Some(RawBond { ends: [b.index()??, b.index()??], kind: b.u8()? })
    }
}

impl RawAtom {
    fn read(mut b: Bytes, depth: usize) -> Option<RawAtom> {
        b.take(4)?;
        let flags = b.u8()?;
        b.i16()?;
        let element = b.i16()?;
        b.u8()?;
        let charge = b.i8()?.into();
        let isotope = Some(b.i16()?).filter(|i| (1..=MAX_ISOTOPE).contains(i)).map(i32::from);
        b.short()?;
        let at = b.point()?;
        b.take(4)?;
        b.take(2)?;
        let is_charge_set = b.u8()? & 0x06 != 0;
        b.u8()?;
        let fragment = if b.bool()? { Some(RawMolecule::read(&mut b, depth + 1)?) } else { None };
        let label = decode(b.short()?.0, Font::default()).trim().to_string();
        let mut atom =
            RawAtom { element, charge, is_charge_set, isotope, at, label, fragment, ties: vec![] };
        // Damage in what follows does no harm to the atom.
        let _ = atom.read_tail(b, flags);
        // A minus is written like this, and the charge itself may be known too.
        if atom.charge < 0 {
            atom.label.truncate(atom.label.trim_end_matches('~').len());
        }
        atom.label = in_unicode(&atom.label.replace('~', "-"));
        Some(atom)
    }

    fn read_tail(&mut self, mut b: Bytes, flags: u8) -> Option<()> {
        if !self.label.is_empty() {
            b.take(3)?;
        }
        if flags & 0x04 != 0 {
            b.take(1)?;
        }
        if flags & 0x02 != 0 {
            b.take(2)?;
        }
        if flags & 0x08 != 0 {
            let count = b.i16()?;
            self.ties = (0..count).map(|_| b.array()).collect::<Option<_>>()?;
        }
        if flags & 0x20 != 0 {
            b.take(16)?;
        }
        if flags & 0x80 != 0 {
            let mut b = b.counted()?;
            b.u8()?;
            let bits = b.u8()?;
            if bits & 1 != 0 {
                b.long()?;
            }
            if bits & 8 != 0 {
                self.label = String::from_utf8(b.long()?.0.to_vec()).ok()?.trim().to_string();
            }
        }
        Some(())
    }
}

/// One of a pair of brackets.
#[derive(Debug, Clone)]
struct RawBracket {
    kind: u8,
    corners: [Vec2; 4],
    /// How far it goes around the corner.
    depth: f64,
    tie: Tie,
    label: String,
}

impl RawBracket {
    fn read(mut b: Bytes, offset: Vec2) -> Option<RawBracket> {
        b.take(7)?;
        let kind = b.u8()?;
        let nodes = Path::read(&mut b)?.nodes;
        let corners = <[Node; 4]>::try_from(nodes).ok()?.map(|n| n.at + offset);
        let depth = b.f32()?.abs();
        b.bool()?;
        let tie = b.array()?;
        b.take(2)?;
        Some(RawBracket { kind, corners, depth, tie, label: decode(b.short()?.0, Font::default()) })
    }

    fn shape(&self) -> Brackets {
        match self.kind {
            7 => Brackets::Curly,
            8 => Brackets::Square,
            _ => Brackets::Round,
        }
    }

    /// It stands on the side from the last corner to the first.
    fn points(&self) -> Vec<Vec2> {
        let [top, across, _, bottom] = self.corners;
        let lip = (across - top).normalized() * self.depth;
        if self.shape() == Brackets::Square {
            return vec![top + lip, top, bottom, bottom + lip];
        }
        let steps = 2 * CURVE_STEPS;
        let bend = |i| {
            let t = f64::from(i) / f64::from(steps);
            top.lerp(bottom, t) + lip * (2.0 * t - 1.0).powi(2)
        };
        (0..=steps).map(bend).collect()
    }
}

/// Text without another copy is in the code page of its font.
fn decode(bytes: &[u8], font: Font) -> String {
    const HIGH: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•\u{2013}\u{2014}˜™š›œ\u{9d}žŸ";
    let read = |b: &u8| match *b {
        b if font.is_symbol => symbol(b),
        b @ 0x80..=0x9f => HIGH.chars().nth((b - 0x80).into()).unwrap_or(' '),
        b => char::from(b),
    };
    bytes.iter().map(read).filter(|c| !c.is_control()).collect()
}

/// What a byte stands for in the Symbol font.
fn symbol(b: u8) -> char {
    const LARGE: &str = "ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ";
    const SMALL: &str = "αβχδεφγηιϕκλμνοπθρστυϖωξψζ";
    const SIGNS: &str = "£≤ ¥∞ «↔ ¬← \u{ad}↑ ®→ ¯↓ °° ±± ³≥ ´× ¶∂ ·• ¸÷ ¹≠ º≡ »≈ Å⊕";
    let nth = |s: &str, i: u8| s.chars().nth(i.into());
    let sign = |c: char| SIGNS.split(' ').find_map(|s| s.strip_prefix(c)?.chars().next());
    let c = match b {
        b'A'..=b'Z' => nth(LARGE, b - b'A'),
        b'a'..=b'z' => nth(SMALL, b - b'a'),
        _ => sign(char::from(b)),
    };
    c.unwrap_or(char::from(b))
}

/// Letters of the Symbol font have places of their own in what should be Unicode.
fn in_unicode(text: &str) -> String {
    let read = |c| match u32::from(c) {
        n @ 0xf020..=0xf0ff => u8::try_from(n - 0xf000).map_or(c, symbol),
        _ => c,
    };
    text.chars().map(read).filter(|c| !c.is_control()).collect()
}

#[derive(Default)]
struct Page {
    drawing: Drawing,
    offset: Vec2,
    styles: Vec<Style>,
    brackets: Vec<RawBracket>,
    ties: BTreeMap<Tie, BTreeSet<Id>>,
}

impl Page {
    fn document(&mut self, bytes: &[u8]) -> Option<()> {
        let mut b = Bytes(bytes);
        b.short()?;
        b.short()?;
        let mut b = b.long()?;
        b.u8()?;
        let count = b.i16()?;
        for _ in 0..count {
            self.page(b.long()?)?;
        }
        Some(())
    }

    fn page(&mut self, mut b: Bytes) -> Option<()> {
        b.u8()?;
        if b.bool()? {
            b.short()?;
        }
        let mut info = b.long()?;
        info.take(6)?;
        let height = info.i16()?;
        let mut b = b.long()?;
        b.take(3)?;
        let (styles, objects) = (b.i16()?, b.i16()?);
        self.styles.clear();
        for _ in 0..styles {
            let (kind, content) = b.record()?;
            self.styles.push(read_style(kind, content).unwrap_or(Style::Other));
        }
        self.objects(&mut b, objects, 0)?;
        // The next page goes below.
        self.offset.y += f64::from(height.max(0));
        Some(())
    }

    fn objects(&mut self, b: &mut Bytes, count: i16, depth: usize) -> Option<()> {
        for _ in 0..count {
            let (kind, content) = b.record()?;
            if self.object(kind, content, depth).is_none() {
                self.drawing.left_out.insert(DAMAGED);
            }
        }
        Some(())
    }

    fn object(&mut self, kind: u8, mut b: Bytes, depth: usize) -> Option<()> {
        match kind {
            1..=3 | 5..=7 => {
                b.u8()?;
                let (pen, _brush, heads) = (b.index()?, b.index()?, b.index()?);
                let path = Path::read(&mut b)?;
                self.line(kind, &path, pen, heads);
            }
            9 => {
                b.take(8)?;
                let path = Path::read(&mut b)?;
                self.line(3, &path, None, None);
            }
            8 => self.text(b)?,
            12 => self.brackets.push(RawBracket::read(b, self.offset)?),
            32 if depth < DEEPEST => {
                b.u8()?;
                let count = b.i16()?;
                self.objects(&mut b, count, depth + 1)?;
            }
            253 => {
                let m = RawMolecule::read(&mut b, 0)?;
                self.molecule(&m);
            }
            255 => {
                self.drawing.left_out.insert(OBJECT);
            }
            _ => {
                self.drawing.left_out.insert(UNKNOWN);
            }
        }
        Some(())
    }

    // ---- lines and arrows ----

    fn line(&mut self, kind: u8, path: &Path, pen: Option<usize>, heads: Option<usize>) {
        let heads = heads.and_then(|i| match self.styles.get(i) {
            Some(Style::Heads(h)) if h.codes != [0; 4] => Some(*h),
            _ => None,
        });
        let is_dashed =
            pen.is_some_and(|i| matches!(self.styles.get(i), Some(Style::Pen { is_dashed: true })));
        let points: Vec<Vec2> = path.points().into_iter().map(|p| p + self.offset).collect();
        if let (Some(heads), false) = (heads, path.is_closed) {
            return self.arrow(points, heads, path.is_curved(), is_dashed);
        }
        let shape = match kind {
            3 => Some(ShapeMode::Rectangle),
            5 => Some(ShapeMode::Ellipse),
            _ => None,
        };
        if let (Some(mode), Some(r)) = (shape, path.as_box()) {
            let pos = [r.min + self.offset, r.max + self.offset];
            self.drawing.doc.shapes.add(Shape { mode, pos });
            return;
        }
        self.lines(&points);
    }

    fn lines(&mut self, points: &[Vec2]) {
        for ends in points.windows(2) {
            if ends[0].dist(ends[1]) > 1e-3 {
                let pos = [ends[0], ends[1]];
                self.drawing.doc.shapes.add(Shape { mode: ShapeMode::Line, pos });
            }
        }
    }

    fn arrow(&mut self, mut points: Vec<Vec2>, heads: Heads, is_curved: bool, is_dashed: bool) {
        let Heads { codes: [end, other_end, start, other_start], gap } = heads;
        let has = |a: u8, b: u8| a & 0x0f != 0 || b & 0x0f != 0;
        let is_both = has(end, other_end) && has(start, other_start);
        if !has(end, other_end) {
            points.reverse();
        }
        let all = heads.codes;
        let is_filled = all.iter().any(|c| c & 0x10 != 0);
        let is_half = all.iter().any(|c| matches!(c & 0x0f, 1 | 3));
        if is_curved {
            let mode = if is_filled {
                ArrowMode::ArcFilledTriangle
            } else if is_half {
                ArrowMode::ArcOpenHalfAngle
            } else {
                ArrowMode::ArcOpenAngle
            };
            let (Some(a), Some(b)) = (points.first().copied(), points.last().copied()) else {
                return;
            };
            let along = (b - a).normalized();
            let up = v2(along.y, -along.x);
            let heights = points.iter().map(|p| (*p - a).dot(up));
            let height = heights.max_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(0.0);
            if a.dist(b) > 1e-3 {
                self.drawing.doc.arrows.add(Arrow { mode, pos: [a, b], height: Some(height) });
            }
            return;
        }
        let mode = if all.iter().any(|c| c & 0x0f == 4) {
            ArrowMode::Retrosynthetic
        } else if is_both && gap > 0 {
            match (is_filled, is_half) {
                (true, true) => ArrowMode::EquilibriumFilledHalfBow,
                (true, false) => ArrowMode::EquilibriumFilledTriangle,
                _ => ArrowMode::EquilibriumOpenAngle,
            }
        } else if is_both {
            ArrowMode::BothEndsFilledTriangle
        } else if is_dashed {
            ArrowMode::DashedOpenAngle
        } else if is_filled {
            ArrowMode::FilledTriangle
        } else {
            ArrowMode::OpenAngle
        };
        // Of a line with corners the last piece is the arrow.
        let Some(tip) = points.pop() else { return };
        let Some(from) = points.last().copied() else { return };
        self.lines(&points);
        if from.dist(tip) > 1e-3 {
            self.drawing.doc.arrows.add(Arrow { mode, pos: [from, tip], height: None });
        }
    }

    // ---- text ----

    fn text(&mut self, mut b: Bytes) -> Option<()> {
        let version = b.u8()?;
        let count = b.i16()?;
        let styles: Vec<Option<usize>> = (0..count).map(|_| b.index()).collect::<Option<_>>()?;
        if b.bool()? {
            b.point()?;
        }
        let place = Rect::new(b.point()?, b.point()?);
        b.take(8 + 32 + 3)?;
        let count = b.i32()?;
        b.i32()?;
        let mut runs: Vec<(usize, Font, String)> = Vec::new();
        let mut row = 0;
        for _ in 0..count {
            b.i16()?;
            let lines = b.i32()?;
            b.i16()?;
            for _ in 0..lines {
                b.i16()?;
                let count = b.i32()?;
                b.take(6)?;
                for _ in 0..count {
                    b.i16()?;
                    let length = usize::try_from(b.i16()?).ok()?;
                    b.i16()?;
                    let style = b.index()?.and_then(|i| self.styles.get((*styles.get(i)?)?));
                    let font = match style {
                        Some(Style::Font(f)) => *f,
                        _ => Font::default(),
                    };
                    runs.push((row, font, decode(b.take(length)?, font)));
                }
                row += 1;
            }
        }
        if version & 2 != 0 {
            for (_, _, text) in &mut runs {
                let Some(copy) = b.long() else { break };
                if let (false, Ok(copy)) = (copy.0.is_empty(), std::str::from_utf8(copy.0)) {
                    *text = in_unicode(copy);
                }
            }
        }

        let mut paragraphs = vec![Paragraph::default(); row];
        for (row, font, text) in runs.into_iter().filter(|r| !r.2.is_empty()) {
            let is = |flag: u16| font.flags & flag != 0;
            paragraphs[row].runs.push(TextRun {
                text,
                bold: is(0x0001),
                italic: is(0x0004),
                superscript: is(0x0100),
                subscript: is(0x0200),
                size: (font.size > 0).then(|| f64::from(font.size) / 2.0),
                ..TextRun::default()
            });
        }
        let (pos, size) = (place.min + self.offset, place.max - place.min);
        let text = Text { pos, size, paragraphs };
        match text.plain().trim() {
            "" => {}
            "+" => {
                self.drawing.doc.pluses.add(pos + size * 0.5);
            }
            _ => {
                self.drawing.doc.texts.add(text);
            }
        }
        Some(())
    }

    // ---- molecules ----

    /// Returns which atom each of the raw ones has become. Of one that stands for
    /// several it is the one that bonds go to.
    fn molecule(&mut self, m: &RawMolecule) -> Vec<Option<Id>> {
        let mut ids: Vec<Option<Id>> = Vec::new();
        for (i, a) in m.atoms.iter().enumerate() {
            let is_center = a.element == POINT
                && m.spread.iter().any(|s| s.center == Some(i) && !s.bonds.is_empty());
            let (members, way_out) = if is_center { (vec![], None) } else { self.atom(a) };
            for tie in a.ties.iter().collect::<BTreeSet<_>>() {
                self.ties.entry(*tie).or_default().extend(&members);
            }
            ids.push(way_out.or(members.first().copied()));
        }

        let doc = &mut self.drawing.doc;
        let id = |i: usize| ids.get(i).copied().flatten();
        let mut between: BTreeMap<[Id; 2], Id> = BTreeMap::new();
        for b in &m.bonds {
            let [Some(begin), Some(end)] = b.ends.map(id) else { continue };
            let pair = [begin.min(end), begin.max(end)];
            if begin == end || between.contains_key(&pair) {
                continue;
            }
            let (kind, stereo) = match b.kind {
                2 => (BondKind::Double, BondStereo::None),
                3 => (BondKind::Triple, BondStereo::None),
                4 => (BondKind::Single, BondStereo::Up),
                5 => (BondKind::Single, BondStereo::Down),
                6 => (BondKind::Dative, BondStereo::None),
                7 => (BondKind::Single, BondStereo::Either),
                _ => (BondKind::Single, BondStereo::None),
            };
            between.insert(pair, doc.bonds.add(Bond::new(begin, end, kind, stereo)));
        }

        for s in &m.spread {
            let ends = s.bonds.iter().filter_map(|i| m.bonds.get(*i)).map(|b| b.ends.map(id));
            let bonds: Vec<Id> = ends
                .filter_map(|[a, b]| {
                    let (a, b) = (a?, b?);
                    between.get(&[a.min(b), a.max(b)]).copied()
                })
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let atoms = spread(doc, &bonds);
            let Some(center) = s.center else { continue };
            // A charge in the middle of a ring is that of the ring.
            if let (Some(raw), Some(last)) = (m.atoms.get(center), atoms.last())
                && raw.element == POINT
                && let Some(a) = doc.atoms.get_mut(*last)
            {
                a.charge += raw.charge;
            }
            let to_center = m.bonds.iter().filter(|b| b.ends.contains(&center));
            let others: Vec<Id> =
                to_center.flat_map(|b| b.ends).filter(|e| *e != center).filter_map(id).collect();
            if others.is_empty() || atoms.len() < 2 {
                continue;
            }
            let group = doc.attachment_groups.add(AttachmentGroup { atoms });
            for a in others {
                doc.add_haptic([HapticEnd::Atom(a), HapticEnd::Group(group)]);
            }
        }
        ids
    }

    /// Add an atom, or all of those that its label stands for, with the one that
    /// bonds go to.
    fn atom(&mut self, raw: &RawAtom) -> (Vec<Id>, Option<Id>) {
        let pos = raw.at + self.offset;
        if let Some(fragment) = &raw.fragment
            && !fragment.atoms.is_empty()
        {
            return self.group(fragment, &raw.label, pos);
        }
        let mut atom = Atom::new("C", pos);
        let number = raw.label.strip_prefix('R').and_then(|n| n.parse::<u32>().ok());
        match raw.element {
            LABEL => match number {
                Some(n @ 1..=32) => {
                    atom.label = "R#".into();
                    atom.rglabel = Some(1 << (n - 1));
                }
                _ if raw.label.is_empty() => atom.label = "*".into(),
                _ if raw.label == "D" => {
                    atom.label = "H".into();
                    atom.isotope = Some(2);
                }
                _ => atom.label.clone_from(&raw.label),
            },
            POINT => atom.label = "*".into(),
            n => match u32::try_from(n).ok().and_then(|n| by_number(n + 1)) {
                Some(e) => atom.label = e.label.into(),
                None => {
                    self.drawing.left_out.insert(UNKNOWN);
                    return (vec![], None);
                }
            },
        }
        atom.isotope = raw.isotope.or(atom.isotope);
        // ChemSketch makes up charges for metals with many bonds.
        if raw.is_charge_set || !is_center(&atom.label) {
            atom.charge = raw.charge;
        }
        let id = self.drawing.doc.atoms.add(atom);
        (vec![id], Some(id))
    }

    /// A label with a structure behind it is a group that is folded up.
    fn group(&mut self, fragment: &RawMolecule, name: &str, pos: Vec2) -> (Vec<Id>, Option<Id>) {
        let mut inside = Page::default();
        let became = inside.molecule(fragment);
        let mut doc = inside.drawing.doc;
        self.drawing.left_out.append(&mut inside.drawing.left_out);
        let ids: Vec<Id> = doc.atoms.ids().collect();
        // Nothing says where the atoms are.
        let start = became.get(fragment.way_out).copied().flatten().or(ids.first().copied());
        doc.lay_out_from(start.unwrap_or(0), BOND);
        let sum = ids.iter().fold(Vec2::default(), |s, a| s + doc.pos(*a));
        doc.translate(pos - sum * (1.0 / ids.len().max(1) as f64));
        doc.sgroups = crate::model::Pool::default();
        let new = self.drawing.doc.merge(&doc);
        let atoms: Vec<Id> = ids.iter().filter_map(|a| new.get(a)).copied().collect();
        let way_out = start.and_then(|a| new.get(&a)).copied();
        let point = |atom| AttachmentPoint { atom, leaving: None, id: None };
        self.drawing.doc.sgroups.add(SGroup {
            name: name.into(),
            attachment_points: way_out.map(point).into_iter().collect(),
            ..SGroup::new(SGroupKind::Superatom, atoms.clone())
        });
        (atoms, way_out)
    }

    // ---- brackets ----

    fn finish(mut self) -> Drawing {
        let mut pairs: BTreeMap<Tie, Vec<RawBracket>> = BTreeMap::new();
        for b in std::mem::take(&mut self.brackets) {
            pairs.entry(b.tie).or_default().push(b);
        }
        for (tie, pair) in pairs {
            let label = pair.iter().map(|b| b.label.trim()).find(|l| !l.is_empty());
            let atoms = self.ties.get(&tie).filter(|a| !a.is_empty());
            let is_unit = label
                .is_some_and(|l| l.starts_with(char::is_alphanumeric) && !l.contains(['+', '-']));
            if let (Some(label), Some(atoms), true) = (label, atoms, is_unit) {
                let unit = SGroup::new(SGroupKind::Sru, atoms.iter().copied().collect());
                let brackets = pair.first().map(RawBracket::shape);
                self.drawing.doc.sgroups.add(SGroup { subscript: label.into(), brackets, ..unit });
                continue;
            }
            for b in &pair {
                self.lines(&b.points());
                let label = b.label.trim();
                if !label.is_empty() {
                    // Beside the first corner of the bracket.
                    let run =
                        TextRun { text: label.into(), size: Some(12.0), ..TextRun::default() };
                    let size = v2(30.0 * label.chars().count() as f64, 50.0);
                    let pos = b.corners[0] + v2(10.0, -25.0);
                    let paragraphs = vec![Paragraph { runs: vec![run], ..Paragraph::default() }];
                    self.drawing.doc.texts.add(Text { pos, size, paragraphs });
                }
            }
        }

        let doc = &mut self.drawing.doc;
        // A plus that touches an atom is a charge that somebody wrote.
        for (id, at) in doc.pluses.iter().map(|(id, p)| (id, *p)).collect::<Vec<_>>() {
            if doc.atoms.values().any(|a| a.pos.dist(at) < 0.6 * BOND) {
                doc.pluses.remove(id);
                let run = TextRun { text: "+".into(), size: Some(10.0), ..TextRun::default() };
                let paragraphs = vec![Paragraph { runs: vec![run], ..Paragraph::default() }];
                let size = v2(30.0, 45.0);
                doc.texts.add(Text { pos: at - size * 0.5, size, paragraphs });
            }
        }
        let length = doc.median_bond_length().filter(|m| *m > 1.0).unwrap_or(BOND);
        let scale = 1.0 / length;
        doc.scale(scale);
        for a in doc.arrows.values_mut() {
            a.height = a.height.map(|h| h * scale);
        }
        let runs = doc.texts.values_mut().flat_map(|t| &mut t.paragraphs).flat_map(|p| &mut p.runs);
        for r in runs {
            r.size =
                r.size.map(|s| (s * UNITS_PER_POINT * scale * PIXELS_PER_BOND).round().max(1.0));
        }
        let atoms: Vec<Id> = doc.atoms.ids().collect();
        doc.update_stereo(&atoms);
        self.drawing
    }
}

/// Make double bonds of these, which are single ones with a curve beside them,
/// or aromatic ones when they are a ring. Returns their atoms.
fn spread(doc: &mut Struct, bonds: &[Id]) -> Vec<Id> {
    let mut degrees: BTreeMap<Id, usize> = BTreeMap::new();
    for b in bonds.iter().filter_map(|b| doc.bonds.get(*b)) {
        *degrees.entry(b.begin).or_default() += 1;
        *degrees.entry(b.end).or_default() += 1;
    }
    let is_ring = bonds.len() > 2 && degrees.values().all(|d| *d == 2);
    let mut with_double: BTreeSet<Id> = BTreeSet::new();
    // From an end on, for as many double bonds as there can be.
    let mut left: Vec<Id> = bonds.to_vec();
    while !left.is_empty() {
        let is_end = |b: &Id| {
            doc.bonds.get(*b).is_some_and(|b| {
                [b.begin, b.end].iter().any(|a| degrees[a] == 1 || with_double.contains(a))
            })
        };
        let next = left.iter().position(is_end).unwrap_or(0);
        let Some(b) = doc.bonds.get_mut(left.remove(next)) else { continue };
        if b.stereo != BondStereo::None || !matches!(b.kind, BondKind::Single | BondKind::Double) {
            continue;
        }
        if is_ring {
            b.kind = BondKind::Aromatic;
        } else if !with_double.contains(&b.begin) && !with_double.contains(&b.end) {
            b.kind = BondKind::Double;
            with_double.extend([b.begin, b.end]);
        }
    }
    degrees.into_keys().collect()
}

impl Struct {
    /// Give the atoms places, with bonds of this length, from one on to the
    /// right. This is for the few atoms behind a label.
    fn lay_out_from(&mut self, start: Id, length: f64) {
        let mut near_to: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
        for b in self.bonds.values() {
            near_to.entry(b.begin).or_default().push(b.end);
            near_to.entry(b.end).or_default().push(b.begin);
        }
        let with_rings = self.atoms.len() <= MOST_WITH_RINGS;
        let mut done: BTreeSet<Id> = BTreeSet::from([start]);
        if let Some(a) = self.atoms.get_mut(start) {
            a.pos = Vec2::default();
        }
        // An atom, and the direction of the bond that led to it.
        let mut queue = std::collections::VecDeque::from([(start, 0.0_f64, 1.0_f64)]);
        while let Some((atom, angle, side)) = queue.pop_front() {
            let at = self.pos(atom);
            let near = |done: &BTreeSet<Id>| -> Vec<Id> {
                let near = near_to.get(&atom).into_iter().flatten().copied();
                near.filter(|a| !done.contains(a)).collect()
            };
            let mut unplaced = near(&done).into_iter().filter(|_| with_rings);
            if let Some(ring) = unplaced.find_map(|n| ring_with(&near_to, atom, n))
                && ring.iter().skip(1).all(|a| !done.contains(a))
            {
                let n = ring.len() as f64;
                let radius = 0.5 * length / (std::f64::consts::PI / n).sin();
                let center = at + Vec2::from_angle(angle) * radius;
                for (i, a) in ring.iter().enumerate().skip(1) {
                    let turned = angle + std::f64::consts::PI * (1.0 + 2.0 * i as f64 / n);
                    let out = Vec2::from_angle(turned);
                    if let Some(a) = self.atoms.get_mut(*a) {
                        a.pos = center + out * radius;
                    }
                    done.insert(*a);
                    queue.push_back((*a, turned, 0.0));
                }
            }
            let next = near(&done);
            let count = next.len();
            for (i, a) in next.into_iter().enumerate() {
                let turn = match (count, side) {
                    (1, side) => side * std::f64::consts::FRAC_PI_3,
                    (n, _) => {
                        let step = 2.0 * std::f64::consts::PI / (n + 1) as f64;
                        step * (i as f64 + 1.0) - std::f64::consts::PI
                    }
                };
                if let Some(p) = self.atoms.get_mut(a) {
                    p.pos = at + Vec2::from_angle(angle + turn) * length;
                }
                done.insert(a);
                let side = if side == 0.0 { 1.0 } else { -side };
                queue.push_back((a, angle + turn, side));
            }
        }
    }
}

/// The smallest ring with this bond, from the first atom on.
fn ring_with(near_to: &BTreeMap<Id, Vec<Id>>, a: Id, b: Id) -> Option<Vec<Id>> {
    let mut from: BTreeMap<Id, Id> = BTreeMap::from([(b, a)]);
    let mut queue = std::collections::VecDeque::from([b]);
    while let Some(at) = queue.pop_front() {
        for next in near_to.get(&at).into_iter().flatten().copied() {
            if at == b && next == a || from.contains_key(&next) {
                continue;
            }
            from.insert(next, at);
            if next == a {
                let mut ring = vec![a];
                let mut at = at;
                while at != a {
                    ring.push(at);
                    at = *from.get(&at)?;
                }
                return Some(ring);
            }
            queue.push_back(next);
        }
    }
    None
}
