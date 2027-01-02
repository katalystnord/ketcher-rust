//! Turns a structure into simple shapes to draw, in pixels at 40 px per unit.
//!
//! The window and the SVG export draw the same scene, so what is copied or
//! saved looks like what is on screen. Sizes and rules are Ketcher's.

use std::collections::{BTreeMap, BTreeSet};

use crate::elements::element;
use crate::font::{self, Style};
use crate::formula::Formula;
use crate::geom::{Rect, Vec2, v2};
use crate::haptic::HapticEnd;
use crate::model::*;
use crate::repeat::Bracket;
use crate::routes::Route;
use crate::topology::{HalfBond, Topology, ValenceMode};

mod monomers;
mod sequence;
pub use monomers::{monomer_colors, monomer_outline};
pub use sequence::{LINE, Letter, Slot, UNDER, layout};

pub type Color = [u8; 3];
pub const BLACK: Color = [0, 0, 0];
const WHITE: Color = [255, 255, 255];
const RED: Color = [255, 0, 0];
const BRACKET: Color = [169, 169, 169];
/// How far the ends of a bracket on a bond reach inward, in bond lengths.
const ARM: f64 = 0.18;

/// The thing on the canvas a shape belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    Atom(Id),
    Bond(Id),
    SGroup(Id),
    /// The text of a data S-group.
    SGroupData(Id),
    RGroup(u32),
    Arrow(Id),
    Multitail(Id),
    Plus(Id),
    Shape(Id),
    Text(Id),
    Image(Id),
    Monomer(Id),
    /// A bond of a monomer.
    Link(Id),
    AttachmentGroup(Id),
    /// A haptic bond.
    Haptic(Id),
    /// An aromatic ring's circle, or a stereo flag.
    Decoration,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    Move(Vec2),
    Line(Vec2),
    Curve(Vec2, Vec2, Vec2),
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    pub stroke: Option<Color>,
    pub width: f64,
    pub fill: Option<Color>,
    /// Lengths drawn and skipped, with square-cut ends.
    pub dash: Option<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Form {
    Path(Vec<Seg>, Paint),
    Ellipse {
        center: Vec2,
        radius: Vec2,
        paint: Paint,
    },
    Rect {
        rect: Rect,
        corner: f64,
        paint: Paint,
    },
    /// One line of text; `pos` is the left end of the baseline.
    Text {
        pos: Vec2,
        text: String,
        size: f64,
        style: Style,
        color: Color,
        opacity: f64,
    },
    Image {
        rect: Rect,
        id: Id,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub item: Item,
    pub form: Form,
    layer: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HydrogenLabels {
    Off,
    Hetero,
    Terminal,
    TerminalAndHetero,
    On,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StereoLabels {
    Iupac,
    Classic,
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StereoColors {
    LabelsOnly,
    BondsOnly,
    LabelsAndBonds,
    Off,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub scale: f64,
    pub font_size: f64,
    pub sub_size: f64,
    pub bond_space: f64,
    pub bond_thickness: f64,
    pub stereo_bond: f64,
    /// Gap between hashes, in line widths.
    pub hash_spacing: f64,
    pub atom_coloring: bool,
    pub valence_warnings: bool,
    pub carbon_explicitly: bool,
    pub show_charge: bool,
    pub show_valence: bool,
    pub hydrogen_labels: HydrogenLabels,
    pub aromatic_circle: bool,
    pub stereo_flags: bool,
    pub stereo_labels: StereoLabels,
    pub stereo_colors: StereoColors,
    pub fade_stereo_labels: bool,
    pub ignore_chiral_flag: bool,
    pub color_abs: Color,
    pub color_and: Color,
    pub color_or: Color,
    pub atom_ids: bool,
    pub bond_ids: bool,
    pub valence_mode: ValenceMode,
    /// Bonds of chains go around the monomers from one row to the next.
    pub snake: bool,
    /// Chains are drawn as rows of letters.
    pub sequence: bool,
    /// How many letters fit in a row of the sequence layout.
    pub line: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            scale: 40.0,
            font_size: 13.0,
            sub_size: 13.0,
            bond_space: 6.0,
            bond_thickness: 2.0,
            stereo_bond: 6.0,
            hash_spacing: 1.2,
            atom_coloring: true,
            valence_warnings: true,
            carbon_explicitly: false,
            show_charge: true,
            show_valence: true,
            hydrogen_labels: HydrogenLabels::TerminalAndHetero,
            aromatic_circle: true,
            stereo_flags: true,
            stereo_labels: StereoLabels::Iupac,
            stereo_colors: StereoColors::LabelsOnly,
            fade_stereo_labels: true,
            ignore_chiral_flag: false,
            color_abs: RED,
            color_and: [0, 0, 205],
            color_or: [34, 139, 34],
            atom_ids: false,
            bond_ids: false,
            valence_mode: ValenceMode::Default,
            snake: false,
            sequence: false,
            line: LINE,
        }
    }
}

impl Options {
    fn line_width(&self) -> f64 {
        self.scale / 20.0
    }
    fn line(&self, color: Color) -> Paint {
        Paint { stroke: Some(color), width: self.bond_thickness, fill: None, dash: None }
    }
    fn solid(&self, color: Color) -> Paint {
        Paint { fill: Some(color), ..self.line(color) }
    }
    fn dashed(&self, on: f64, off: f64) -> Paint {
        let w = self.bond_thickness;
        Paint { dash: Some((on * w, off * w)), ..self.line(BLACK) }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub marks: Vec<Mark>,
    /// Boxes around atom labels, for selecting and hit testing.
    pub labels: BTreeMap<Id, Rect>,
    /// Bracket boxes of S-groups.
    pub brackets: BTreeMap<Id, Rect>,
    /// Boxes around data S-group texts.
    pub data: BTreeMap<Id, Rect>,
    /// Ways of the bonds of monomers, in bond lengths.
    pub routes: BTreeMap<Id, Route>,
    /// In the sequence layout, the box of each letter, by its first monomer.
    pub letters: BTreeMap<Id, Rect>,
    /// Every place a letter could sit, the empty one at a chain's end too.
    pub cells: Vec<Rect>,
}

impl Scene {
    pub fn new(s: &Struct, o: &Options) -> Scene {
        let t = Topology::new(s, o.valence_mode);
        Scene::with_topology(s, &t, o)
    }

    pub fn with_topology(s: &Struct, t: &Topology, o: &Options) -> Scene {
        let hidden = hidden_atoms(s);
        let part = s.expanded_part();
        let mut b = Builder {
            s,
            t,
            o,
            scene: Scene::default(),
            boxes: BTreeMap::new(),
            visible: BTreeSet::new(),
            flags: stereo_flags(s),
            hidden,
            part,
            heavy: s.heavy_bonds(),
        };
        b.images_and_shapes();
        for (id, atom) in s.atoms.iter() {
            b.atom(id, atom);
        }
        b.rings();
        for (id, bond) in s.bonds.iter() {
            b.bond(id, bond);
        }
        b.haptic_bonds();
        for (id, group) in s.sgroups.iter() {
            b.sgroup(id, group);
        }
        b.rgroups();
        b.stereo_flag_texts();
        b.reaction();
        for (id, text) in s.texts.iter() {
            b.text_block(id, text);
        }
        if o.sequence && !s.monomers.is_empty() {
            b.sequence()
        } else {
            b.monomers()
        }
        let (mut scene, part) = (b.scene, b.part);
        // Monomers shown as atoms are drawn as the molecule they make, but
        // every mark belongs to the monomer it came from, which is still one
        // thing to pick up and move.
        if let Some(part) = &part {
            let inside = Scene::new(&part.atoms, o);
            let owner = |a: Id| part.owner.get(&a).copied();
            let of = |mut m: Mark| {
                let monomer = match m.item {
                    Item::Atom(a) => owner(a),
                    Item::Bond(b) => part.atoms.bonds.get(b).and_then(|b| owner(b.begin)),
                    _ => None,
                };
                m.item = monomer.map_or(m.item, Item::Monomer);
                m
            };
            scene.marks.extend(inside.marks.into_iter().map(of));
        }
        scene.marks.sort_by_key(|m| m.layer);
        scene
    }

    /// The box around everything drawn.
    pub fn bounds(&self) -> Option<Rect> {
        self.marks.iter().filter_map(|m| m.form.bounds()).reduce(Rect::union)
    }
}

impl Form {
    pub fn bounds(&self) -> Option<Rect> {
        let pad = |r: Rect, p: &Paint| {
            let w = if p.stroke.is_some() { p.width / 2.0 } else { 0.0 };
            r.expand(w, w)
        };
        match self {
            Form::Path(segs, paint) => Rect::of_points(segs.iter().flat_map(|s| match s {
                Seg::Move(p) | Seg::Line(p) => vec![*p],
                Seg::Curve(a, b, c) => vec![*a, *b, *c],
                Seg::Close => vec![],
            }))
            .map(|r| pad(r, paint)),
            Form::Ellipse { center, radius, paint } => {
                Some(pad(Rect { min: *center - *radius, max: *center + *radius }, paint))
            }
            Form::Rect { rect, paint, .. } => Some(pad(*rect, paint)),
            Form::Text { pos, text, size, style, .. } => {
                let top = *pos - v2(0.0, font::ascent(*size));
                let size = v2(font::width(text, *size, *style), font::height(*size));
                Some(Rect { min: top, max: top + size })
            }
            Form::Image { rect, .. } => Some(*rect),
        }
    }
}

/// Atoms inside collapsed groups, with the group they are in.
fn hidden_atoms(s: &Struct) -> BTreeMap<Id, Id> {
    s.sgroups
        .iter()
        .filter(|(_, g)| g.is_contracted())
        .flat_map(|(id, g)| g.atoms.iter().map(move |a| (*a, id)))
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Flag {
    Abs,
    And,
    Or,
    Mixed,
}

/// The stereo flag of each component that has one, keyed by its first atom.
struct Flags {
    of_atom: BTreeMap<Id, Flag>,
    places: Vec<(Flag, Vec2)>,
}

fn stereo_flags(s: &Struct) -> Flags {
    let mut flags = Flags { of_atom: BTreeMap::new(), places: Vec::new() };
    if s.atoms.values().all(|a| a.stereo_label.is_none()) {
        return flags;
    }
    for part in s.components() {
        let labels: BTreeSet<&str> =
            part.iter().filter_map(|a| s.atoms.get(*a)?.stereo_label.as_deref()).collect();
        let flag = match labels.first() {
            None => continue,
            Some(_) if labels.len() > 1 => Flag::Mixed,
            Some(l) if l.starts_with("abs") => Flag::Abs,
            Some(l) if l.starts_with('&') => Flag::And,
            Some(_) => Flag::Or,
        };
        let given = s.notes.iter().filter(|n| part.contains(&n.atom)).find_map(|n| {
            let p = n.stereo_flag_position.as_ref()?;
            Some(v2(p.get("x")?.as_f64()?, p.get("y")?.as_f64()?))
        });
        if let Some(b) = s.atom_bounds(part.iter().copied()) {
            flags.places.push((flag, given.unwrap_or(v2(b.max.x, b.min.y - 1.0))));
        }
        flags.of_atom.extend(part.into_iter().map(|a| (a, flag)));
    }
    flags
}

struct Builder<'a> {
    s: &'a Struct,
    t: &'a Topology,
    o: &'a Options,
    scene: Scene,
    /// Everything drawn around each atom; bonds stop short of these.
    boxes: BTreeMap<Id, Vec<Rect>>,
    /// Atoms whose label is drawn.
    visible: BTreeSet<Id>,
    flags: Flags,
    hidden: BTreeMap<Id, Id>,
    /// The monomers that are shown as the atoms they are made of.
    part: Option<crate::expand::Part>,
    /// Front bonds of Haworth rings; the narrow end, if there is one.
    heavy: BTreeMap<Id, Option<Id>>,
}

const BOND: u8 = 1;
const WARNING: u8 = 2;
const DATA: u8 = 3;
const INFO: u8 = 4;

/// Two ends of a bond on the canvas, with its first half bond.
struct Ends {
    a: Vec2,
    b: Vec2,
    dir: Vec2,
    norm: Vec2,
    hb: usize,
}

/// The most pieces one line is cut into. No real drawing comes near it, but a
/// damaged file may put an atom so far away that they would fill the memory.
pub const MOST_PIECES: f64 = 10_000.0;

/// How many whole pieces a line of `n` of them gets.
fn pieces(n: f64) -> f64 {
    n.floor().clamp(0.0, MOST_PIECES)
}

fn stroke(a: Vec2, b: Vec2) -> [Seg; 2] {
    [Seg::Move(a), Seg::Line(b)]
}

fn polygon(points: &[Vec2]) -> Vec<Seg> {
    let mut out: Vec<Seg> = points.iter().map(|p| Seg::Line(*p)).collect();
    if let Some(first) = points.first() {
        out[0] = Seg::Move(*first);
    }
    out.push(Seg::Close);
    out
}

/// How much of the height of a line of text its capitals take.
const LETTERS: f64 = 0.65;

/// How much shorter an inner line is than its bond, next to a neighbor.
fn line_shift(cos: f64, sin: f64) -> f64 {
    if sin < 0.0 || cos.abs() > 0.9 { 0.0 } else { sin / (1.0 - cos) }
}

fn shorten(text: &str) -> String {
    if text.chars().count() > 8 {
        text.chars().take(8).chain("...".chars()).collect()
    } else {
        text.into()
    }
}

impl Builder<'_> {
    fn add(&mut self, item: Item, layer: u8, form: Form) {
        self.scene.marks.push(Mark { item, form, layer });
    }

    fn path(&mut self, item: Item, layer: u8, segs: impl Into<Vec<Seg>>, paint: Paint) {
        self.add(item, layer, Form::Path(segs.into(), paint));
    }

    /// One line of text centered on a point. Returns its box.
    fn text(
        &mut self,
        item: Item,
        layer: u8,
        center: Vec2,
        text: &str,
        size: f64,
        style: Style,
        color: Color,
    ) -> Rect {
        let r = Rect::centered(center, font::width(text, size, style), font::height(size));
        let pos = v2(r.min.x, r.min.y + font::ascent(size));
        self.add(
            item,
            layer,
            Form::Text { pos, text: text.into(), size, style, color, opacity: 1.0 },
        );
        r
    }

    // ---- atoms ----

    fn label_visible(&self, id: Id, a: &Atom) -> bool {
        let near = self.t.neighbors(id);
        if a.attachment_points != 0 && a.label == "C" {
            return false;
        }
        let terminal =
            !matches!(self.o.hydrogen_labels, HydrogenLabels::Off | HydrogenLabels::Hetero);
        if near.is_empty()
            || (near.len() < 2 && terminal)
            || self.o.carbon_explicitly
            || self.o.hydrogen_labels == HydrogenLabels::On
            || a.alias.is_some()
            || a.isotope.is_some()
            || a.radical != Radical::None
            || a.charge != 0
            || a.explicit_valence >= 0
            || a.atom_list.is_some()
            || a.rglabel.is_some()
            || (self.t.info(id).bad_valence && self.o.valence_warnings)
            || a.label != "C"
        {
            return true;
        }
        // Two bonds in a straight line would hide the atom between them.
        let [x, y] = near else { return false };
        let (hx, hy) = (&self.t.half_bonds[*x], &self.t.half_bonds[*y]);
        let bonds = (self.s.bonds.get(hx.bond), self.s.bonds.get(hy.bond));
        let (Some(bx), Some(by)) = bonds else {
            return false;
        };
        bx.kind == by.kind
            && bx.stereo == BondStereo::None
            && by.stereo == BondStereo::None
            && hx.dir.cross(hy.dir).abs() < 0.2
            && self.is_straight(hx, hy)
    }

    /// Whether two bonds of an atom go straight on in space as well, where a
    /// turned molecule may only look so.
    fn is_straight(&self, x: &HalfBond, y: &HalfBond) -> bool {
        let to = |h: &HalfBond| {
            let (a, z) = (self.s.atoms.get(h.begin)?, self.s.atoms.get(h.end)?);
            let d = z.pos - a.pos;
            Some([d.x, d.y, z.z - a.z])
        };
        let Some((a, b)) = to(x).zip(to(y)) else { return true };
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let size = (dot(a, a) * dot(b, b)).sqrt();
        // The same limit: a sine of 0.2.
        size == 0.0 || 1.0 - (dot(a, b) / size).powi(2) < 0.04
    }

    fn hydrogen_on_left(&self, id: Id, a: &Atom) -> bool {
        match self.t.neighbors(id) {
            [] if a.label == "D" || a.label == "T" => false,
            [] => element(&a.label).is_none_or(|e| e.left_h),
            [h] => self.t.half_bonds[*h].dir.x > 0.0,
            _ => false,
        }
    }

    fn shows_hydrogens(&self, id: Id, label: &str) -> bool {
        let terminal = self.t.neighbors(id).len() < 2;
        let hetero = !label.eq_ignore_ascii_case("c");
        match self.o.hydrogen_labels {
            HydrogenLabels::On => true,
            HydrogenLabels::Off => false,
            HydrogenLabels::Terminal => terminal,
            HydrogenLabels::Hetero => hetero,
            HydrogenLabels::TerminalAndHetero => terminal || hetero,
        }
    }

    fn atom(&mut self, id: Id, a: &Atom) {
        let item = Item::Atom(id);
        if let Some(group) = self.hidden.get(&id).and_then(|g| self.s.sgroups.get(*g)) {
            if self.s.contracted_atom(group) == Some(id) {
                let boxes = self.group_label(item, group);
                if let Some(r) = boxes.iter().copied().reduce(Rect::union) {
                    self.scene.labels.insert(id, r);
                }
                self.boxes.insert(id, boxes);
                self.visible.insert(id);
            }
            return;
        }
        let ps = a.pos * self.o.scale;
        let color = element(&a.label).filter(|_| self.o.atom_coloring).map_or(BLACK, |e| e.color);
        if self.label_visible(id, a) {
            self.visible.insert(id);
            let boxes = self.atom_label(id, a, ps, color);
            if let Some(r) = boxes.iter().copied().reduce(Rect::union) {
                self.scene.labels.insert(id, r);
            }
            self.boxes.insert(id, boxes);
        }
        if self.o.atom_ids {
            let left = self.hydrogen_on_left(id, a);
            let mut at = ps + v2(if left { -12.0 } else { 12.0 }, 0.0);
            if self.visible.contains(&id) {
                at = at + v2(6.0, -18.0);
            }
            let text = id.to_string();
            self.text(item, INFO, at, &text, self.o.sub_size, Style::default(), [0, 119, 0]);
        }
        self.atom_notes(id, a, ps, color);
        self.attachment_points(id, a, ps, color);
    }

    /// The name of a collapsed group. A formula gets its counts lowered, and one
    /// with a single bond has the atom it is bonded by at the end of that bond:
    /// NO2 on the right of a ring, O2N on its left. Returns the boxes drawn.
    fn group_label(&mut self, item: Item, group: &SGroup) -> Vec<Rect> {
        let center = self.s.contracted_pos(group) * self.o.scale;
        let plain = Style::default();
        let (big, small) = (self.o.font_size, self.o.sub_size);
        let atoms = || group.atoms.iter().filter_map(|a| self.s.atoms.get(*a));
        let has = |label: &str| atoms().any(|a| a.label == label);
        let Some(formula) = Formula::read(&group.name, &has) else {
            return vec![self.text(item, DATA, center, &group.name, big, plain, BLACK)];
        };
        let near = group.atoms.iter().flat_map(|a| self.t.neighbors(*a));
        let bonds: Vec<&HalfBond> = near
            .map(|h| &self.t.half_bonds[*h])
            .filter(|h| !group.atoms.contains(&h.end))
            .collect();
        let bond = match bonds[..] {
            [b] if self.s.atoms.get(b.begin).is_some_and(|a| formula.starts_with(&a.label)) => {
                Some(b)
            }
            _ => None,
        };
        // Upright bonds keep the usual order, whatever the rounding.
        let turned = bond.is_some_and(|b| b.dir.x > 0.1);
        let runs = formula.runs(turned);
        let widths: Vec<f64> = runs
            .iter()
            .map(|r| font::width(&r.text, if r.low { small } else { big }, plain))
            .collect();
        let before = match bond {
            Some(_) => {
                let n = formula.anchor(turned);
                widths[..n].iter().sum::<f64>() + widths[n] / 2.0
            }
            None => widths.iter().sum::<f64>() / 2.0,
        };
        let mut x = center.x - before;
        let drop = 0.2 * font::height(big);
        let mut boxes = Vec::new();
        for (r, w) in runs.iter().zip(widths) {
            let (size, y) = if r.low { (small, center.y + drop) } else { (big, center.y) };
            boxes.push(self.text(item, DATA, v2(x + w / 2.0, y), &r.text, size, plain, BLACK));
            x += w;
        }
        boxes
    }

    /// Where a charge goes instead of beside the label, when the bonds are so
    /// short that it would cover one: above the label, or below it.
    fn charge_apart(&self, id: Id, a: &Atom, ps: Vec2, width: f64, right: f64) -> Option<Vec2> {
        let (big, small) = (self.o.font_size, self.o.sub_size);
        if self.o.scale >= 2.0 * big || a.radical != Radical::None {
            return None;
        }
        let near = self.t.neighbors(id);
        let is_free = |at: Vec2| {
            let r = Rect::centered(at, width, LETTERS * font::height(small));
            near.iter().all(|h| r.shift_ray(ps, self.t.half_bonds[*h].dir) <= 0.0)
        };
        let beside = ps + v2(right + width / 2.0, -0.3 * font::height(big));
        if is_free(beside) {
            return None;
        }
        let away = 0.36 * (big + small);
        [-away, away].map(|y| ps + v2(0.0, y)).into_iter().find(|at| is_free(*at))
    }

    /// Element symbol with hydrogens, charge and so on. Returns the boxes drawn.
    fn atom_label(&mut self, id: Id, a: &Atom, ps: Vec2, color: Color) -> Vec<Rect> {
        let item = Item::Atom(id);
        let (big, small) = (self.o.font_size, self.o.sub_size);
        let lw = self.o.line_width();
        let delta = 0.5 * lw;
        let plain = Style::default();
        let full = if let Some(l) = &a.atom_list {
            l.label()
        } else if let Some(n) = self.leaving_number(id) {
            format!("R{n}")
        } else if let Some(p) = a.pseudo() {
            p.into()
        } else if let Some(alias) = &a.alias {
            alias.clone()
        } else if let Some(mask) = a.rglabel {
            rgroup_numbers(mask).iter().map(|n| format!("R{n}")).collect()
        } else {
            a.label.clone()
        };
        let full = if full.is_empty() { "R#".into() } else { full };
        let color = if full == a.label { color } else { BLACK };
        let text = shorten(&full);
        let italic = Style { bold: false, italic: a.pseudo().is_some() };
        let left_side = self.hydrogen_on_left(id, a);
        let (w, h) = (font::width(&text, big, italic), font::height(big));
        let mut center = if text == "*" { ps + v2(-1.0, 3.0) } else { ps };
        let (mut left, mut right) = (-w / 2.0, w / 2.0);
        if a.atom_list.is_some() {
            let shift = if left_side { h - w } else { w - h } / 2.0;
            center.x += shift;
            left += shift;
            right += shift;
        }
        let mut boxes = vec![self.text(item, DATA, center, &text, big, italic, color)];

        let implicit_h = self.t.info(id).implicit_h;
        let is_hydrogen = text == "H";
        // Small text beside the label: `side` is 1 on the right, -1 on the left.
        let beside = |b: &mut Self, text: &str, edge: &mut f64, side: f64, near: f64, up: f64| {
            let w = font::width(text, small, plain);
            let at = ps + v2(*edge + side * (near * w + delta), up * h);
            *edge += side * (w + delta);
            b.text(item, DATA, at, text, small, plain, color)
        };
        if is_hydrogen && implicit_h > 0 {
            let n = (implicit_h + 1).to_string();
            boxes.push(beside(self, &n, &mut right, 1.0, 0.5, 0.2));
        }
        if a.radical != Radical::None {
            boxes.push(self.radical(item, a.radical, ps - v2(0.0, h / 2.0), color));
        }
        if let Some(isotope) = a.isotope {
            boxes.push(beside(self, &isotope.to_string(), &mut left, -1.0, 0.5, -0.3));
        }
        let own_h = !is_hydrogen && implicit_h > 0 && a.alias.is_none();
        if own_h && self.shows_hydrogens(id, &text) {
            let hw = font::width("H", big, plain);
            let count = (implicit_h > 1).then(|| implicit_h.to_string());
            if left_side {
                if let Some(n) = &count {
                    boxes.push(beside(self, n, &mut left, -1.0, 0.4, 0.2));
                }
                let at = ps + v2(left - 0.4 * hw - delta, 0.0);
                boxes.push(self.text(item, DATA, at, "H", big, plain, color));
                left -= hw + delta;
            } else {
                let at = ps + v2(right + 0.35 * hw + delta, 0.0);
                boxes.push(self.text(item, DATA, at, "H", big, plain, color));
                right += hw + delta;
                if let Some(n) = &count {
                    boxes.push(beside(self, n, &mut right, 1.0, 0.15, 0.2));
                }
            }
        }
        if a.charge != 0 && self.o.show_charge {
            let sign = if a.charge < 0 { "\u{2013}" } else { "+" };
            let n = a.charge.unsigned_abs();
            let text = if n == 1 { sign.into() } else { format!("{n}{sign}") };
            match self.charge_apart(id, a, ps, font::width(&text, small, plain), right + delta) {
                Some(at) => boxes.push(self.text(item, DATA, at, &text, small, plain, color)),
                None => boxes.push(beside(self, &text, &mut right, 1.0, 0.5, -0.3)),
            }
        }
        if a.explicit_valence >= 0 && self.o.show_valence {
            const ROMAN: [&str; 15] = [
                "0", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII",
                "XIII", "XIV",
            ];
            let n = ROMAN.get(a.explicit_valence as usize).unwrap_or(&"?");
            boxes.push(beside(self, &format!("({n})"), &mut right, 1.0, 0.5, -0.3));
        }
        if self.t.info(id).bad_valence && self.o.valence_warnings {
            let y = ps.y + h / 2.0 + delta;
            let (from, to) = (v2(ps.x + left, y), v2(ps.x + right, y));
            self.path(item, WARNING, stroke(from, to), self.o.line(RED));
            boxes.extend(Rect::of_points([from, to]).map(|r| r.expand(delta, delta)));
        }
        boxes
    }

    /// The attachment point an atom stands for in a superatom without a name.
    fn leaving_number(&self, atom: Id) -> Option<usize> {
        let groups = self.s.sgroups.values().filter(|g| g.is_unnamed_superatom());
        groups.flat_map(|g| g.attachment_points.iter().zip(1..)).find_map(|(p, i)| {
            let given = p.id.as_deref().and_then(|id| id.trim_start_matches('R').parse().ok());
            (p.leaving == Some(atom)).then(|| given.unwrap_or(i))
        })
    }

    /// Dots or carets sitting on `base`.
    fn radical(&mut self, item: Item, kind: Radical, base: Vec2, color: Color) -> Rect {
        let lw = self.o.line_width();
        let spread = 1.6 * lw;
        let xs: &[f64] = if kind == Radical::Doublet { &[0.0] } else { &[-1.0, 1.0] };
        let mut out: Option<Rect> = None;
        for x in xs {
            let r = if kind == Radical::Triplet {
                let s = 0.9 * lw;
                let top = base + v2(x * spread, -2.0 * s - lw / 2.0);
                let paint = Paint { width: 0.7 * lw, ..self.o.line(color) };
                let points = [top + v2(-s, 2.0 * s), top, top + v2(s, 2.0 * s)];
                let segs = [Seg::Move(points[0]), Seg::Line(points[1]), Seg::Line(points[2])];
                self.path(item, DATA, segs, paint);
                Rect::of_points(points)
            } else {
                let center = base + v2(x * spread, -lw);
                let paint = Paint { stroke: None, width: 0.0, fill: Some(color), dash: None };
                self.add(item, DATA, Form::Ellipse { center, radius: v2(lw, lw), paint });
                Some(Rect::centered(center, 2.0 * lw, 2.0 * lw))
            };
            out = out.into_iter().chain(r).reduce(Rect::union);
        }
        out.expect("there is at least one mark")
    }

    fn stereo_label_shown(&self, id: Id, label: &str) -> bool {
        let absolute = label.starts_with("abs");
        if self.o.ignore_chiral_flag {
            return !absolute;
        }
        let mixed = self.flags.of_atom.get(&id) == Some(&Flag::Mixed);
        match self.o.stereo_labels {
            StereoLabels::Off => false,
            StereoLabels::On => true,
            StereoLabels::Classic => mixed || label.starts_with("or"),
            StereoLabels::Iupac => mixed && !absolute,
        }
    }

    fn stereo_color(&self, label: &str) -> Color {
        match label {
            l if l.starts_with("abs") => self.o.color_abs,
            l if l.starts_with('&') => self.o.color_and,
            _ => self.o.color_or,
        }
    }

    /// Stereo label, query properties and mapping number, and the CIP label.
    fn atom_notes(&mut self, id: Id, a: &Atom, ps: Vec2, color: Color) {
        let item = Item::Atom(id);
        let size = self.o.sub_size;
        let mut lines: Vec<(String, Color, f64)> = Vec::new();
        if let Some(l) = a.stereo_label.as_ref().filter(|l| self.stereo_label_shown(id, l)) {
            let colored = matches!(
                self.o.stereo_colors,
                StereoColors::LabelsOnly | StereoColors::LabelsAndBonds
            );
            let number = l.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<f64>();
            let opacity = match number {
                Ok(n) if colored && self.o.fade_stereo_labels => (1.0 - (n - 1.0) / 10.0).max(0.3),
                _ => 1.0,
            };
            lines.push((l.clone(), if colored { self.stereo_color(l) } else { BLACK }, opacity));
        }
        let query = query_text(a);
        if !query.is_empty() {
            lines.push((shorten(&query), color, 1.0));
        }
        let mapping = mapping_text(a);
        if !mapping.is_empty() {
            lines.push((format!(".{mapping}."), color, 1.0));
        }
        if !lines.is_empty() {
            let leading = 1.2 * size;
            let w =
                lines.iter().map(|l| font::width(&l.0, size, Style::default())).fold(0.0, f64::max);
            let extra = leading * (lines.len() - 1) as f64;
            let center = self.beside_atom(id, ps, v2(w, font::height(size) + extra), 8.0);
            for (i, (text, color, opacity)) in lines.iter().enumerate() {
                let at = center + v2(0.0, i as f64 * leading - extra / 2.0);
                let r = self.text(item, DATA, at, text, size, Style::default(), *color);
                if let Some(Mark { form: Form::Text { opacity: o, .. }, .. }) =
                    self.scene.marks.last_mut()
                {
                    *o = *opacity;
                }
                self.boxes.entry(id).or_default().push(r);
            }
        }
        if let Some(cip) = &a.cip {
            let size = (self.o.font_size * 0.8).floor();
            let text = format!("({cip})");
            let box_size = v2(font::width(&text, size, Style::default()), font::height(size));
            let center = self.beside_atom(id, ps, box_size, 3.0);
            self.text(item, INFO, center, &text, size, Style::default(), BLACK);
        }
    }

    /// Center for a box placed in the free space next to an atom.
    fn beside_atom(&self, id: Id, ps: Vec2, size: Vec2, gap: f64) -> Vec2 {
        let dir = self.t.free_direction(id);
        let boxes = self.boxes.get(&id).into_iter().flatten();
        let clear = boxes.map(|b| b.shift_ray(ps, dir)).fold(3.0, f64::max);
        let own = Rect::centered(ps, size.x, size.y).shift_ray(ps, -dir);
        ps + dir * (gap + clear + own)
    }

    fn attachment_points(&mut self, id: Id, a: &Atom, ps: Vec2, color: Color) {
        if a.attachment_points == 0 {
            return;
        }
        let near = self.t.neighbors(id);
        let dirs: Vec<(Vec2, &str)> = if a.attachment_points == 3 {
            let angles: Vec<f64> = near.iter().map(|h| self.t.half_bonds[*h].angle).collect();
            let turn = std::f64::consts::TAU;
            let (mut from, mut widest) = (-turn / 4.0, 0.0);
            for (i, a) in angles.iter().enumerate() {
                let next = angles.get(i + 1).copied().unwrap_or(angles[0] + turn);
                if next - a > widest {
                    (from, widest) = (*a, next - a);
                }
            }
            let at = |part: f64| Vec2::from_angle(from + widest * part);
            vec![(at(1.0 / 3.0), "1"), (at(2.0 / 3.0), "2")]
        } else {
            let label = if a.attachment_points == 1 { "1" } else { "2" };
            let dir = match near {
                [h] => {
                    let hb = &self.t.half_bonds[*h];
                    let triple =
                        self.s.bonds.get(hb.bond).is_some_and(|b| b.kind == BondKind::Triple);
                    let turn = if triple { 180f64 } else { 120f64 };
                    Vec2::from_angle(hb.angle + turn.to_radians())
                }
                _ => self.t.free_direction(id),
            };
            vec![(dir, label)]
        };
        let numbered = self.s.atoms.values().any(|a| a.attachment_points >= 2);
        let scale = self.o.scale;
        for (dir, label) in dirs {
            let end = ps + dir * (0.85 * scale);
            let start = self.shifted_end(id, ps, dir, None);
            let longest = 0.65 * scale;
            let start = if (start - ps).dot(dir) > longest { ps + dir * longest } else { start };
            let item = Item::Atom(id);
            self.path(item, INFO, stroke(start, end), self.o.line(BLACK));
            self.path(item, INFO, wave(end, dir, scale / 39.8), self.o.line(BLACK));
            if numbered {
                let at = ps + dir.turn_left() * (0.17 * scale) + dir * (0.7 * scale);
                let size = 0.9 * self.o.font_size;
                self.text(item, INFO, at, label, size, Style::default(), color);
            }
        }
    }

    // ---- bonds ----

    /// Where a line leaving an atom starts, clear of the atom's label.
    fn shifted_end(&self, atom: Id, from: Vec2, dir: Vec2, length: Option<f64>) -> Vec2 {
        let lw = self.o.line_width();
        let boxes = self.boxes.get(&atom).into_iter().flatten();
        let mut shift = boxes.map(|b| b.shift_ray(from, dir)).fold(0.0, f64::max);
        if shift <= 0.0 {
            return from;
        }
        shift += 3.0 * lw;
        if let Some(l) = length {
            // Between large labels on a short bond a good part of it must still
            // show, so it comes closer, but not onto the letters themselves.
            let boxes = self.boxes.get(&atom).into_iter().flatten();
            let letters = boxes.map(|b| {
                let c = b.center();
                Rect::centered(c, b.width(), LETTERS * b.height()).shift_ray(from, dir)
            });
            let least = letters.fold(0.0, f64::max) + 0.05 * l;
            shift = shift.min((0.3 * l).max(least)).min(l / 2.0);
        }
        from + dir * shift
    }

    fn ends(&self, id: Id, b: &Bond) -> Option<Ends> {
        let hb = *self.t.of_bond.get(&id)?;
        let groups = [self.hidden.get(&b.begin), self.hidden.get(&b.end)];
        if groups[0].is_some() && groups[0] == groups[1] {
            return None;
        }
        let place = |atom: Id, group: Option<&Id>| match group.and_then(|g| self.s.sgroups.get(*g))
        {
            Some(g) => (self.s.contracted_atom(g).unwrap_or(atom), self.s.contracted_pos(g)),
            None => (atom, self.s.pos(atom)),
        };
        let (a1, p1) = place(b.begin, groups[0]);
        let (a2, p2) = place(b.end, groups[1]);
        let (p1, p2) = (p1 * self.o.scale, p2 * self.o.scale);
        let length = Some(p1.dist(p2));
        let half = &self.t.half_bonds[hb];
        Some(Ends {
            a: self.shifted_end(a1, p1, half.dir, length),
            b: self.shifted_end(a2, p2, -half.dir, length),
            dir: half.dir,
            norm: half.norm(),
            hb,
        })
    }

    /// Side the second line of a double bond is on: -1, 0 or 1.
    fn double_shift(&self, hb: usize) -> f64 {
        let (h1, h2) = (&self.t.half_bonds[hb], &self.t.half_bonds[hb + 1]);
        match (h1.ring, h2.ring) {
            (Some(r1), Some(r2)) => {
                let (r1, r2) = (&self.t.rings[r1], &self.t.rings[r2]);
                let (n1, n2) = (r1.half_bonds.len(), r2.half_bonds.len());
                let (d1, d2) = (r1.double_bonds, r2.double_bonds);
                if n1 == 6 && n2 != 6 && (d2 == 1 || d1 > 1) {
                    -1.0
                } else if n2 == 6 && n1 != 6 && (d1 == 1 || d2 > 1) {
                    1.0
                } else if n2 * d1 != n1 * d2 {
                    if n2 * d1 > n1 * d2 { -1.0 } else { 1.0 }
                } else if n2 > n1 {
                    -1.0
                } else {
                    1.0
                }
            }
            (Some(_), None) => -1.0,
            (None, Some(_)) => 1.0,
            (None, None) => {
                let on = |sin: f64| i32::from(sin > 0.3);
                let left = on(h1.left_sin) + on(h2.right_sin);
                let right = on(h2.left_sin) + on(h1.right_sin);
                if left != right {
                    f64::from((right - left).signum())
                } else if on(h1.left_sin) + on(h1.right_sin) == 1 {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    /// Two parallel lines, the inner one shortened next to neighbors.
    fn pair(&self, e: &Ends, b: &Bond, shift: f64) -> [(Vec2, Vec2); 2] {
        let (space, half) = (self.o.bond_space, self.o.bond_space / 2.0);
        let line = |s: f64| (e.a + e.norm * s, e.b + e.norm * s);
        let mut lines = [line(half + shift * half), line(-half + shift * half)];
        let (h1, h2) = (&self.t.half_bonds[e.hb], &self.t.half_bonds[e.hb + 1]);
        let (inner, at_a, at_b) = if shift > 0.0 {
            (0, line_shift(h1.right_cos, h1.right_sin), line_shift(h2.left_cos, h2.left_sin))
        } else {
            (1, line_shift(h1.left_cos, h1.left_sin), line_shift(h2.right_cos, h2.right_sin))
        };
        if shift != 0.0 {
            if !self.visible.contains(&b.begin) {
                lines[inner].0 = lines[inner].0 + e.dir * (space * at_a);
            }
            if !self.visible.contains(&b.end) {
                lines[inner].1 = lines[inner].1 - e.dir * (space * at_b);
            }
        }
        lines
    }

    /// A wedge that arrives at the half bond's first atom, or a bold bond there.
    fn incoming_wedge(&self, hb: usize, or_bold: bool) -> Option<usize> {
        let half = &self.t.half_bonds[hb];
        self.t.neighbors(half.begin).iter().copied().find(|n| {
            let near = &self.t.half_bonds[*n];
            near.bond != half.bond
                && self.s.bonds.get(near.bond).is_some_and(|b| match (b.kind, b.stereo) {
                    (BondKind::Single, BondStereo::Up) => {
                        b.end == near.begin || (or_bold && self.is_bold(near.bond))
                    }
                    (BondKind::Double, BondStereo::None) => or_bold && self.is_bold(near.bond),
                    _ => false,
                })
        })
    }

    /// Bonds between two wedge ends are drawn bold.
    fn is_bold(&self, bond: Id) -> bool {
        self.t.of_bond.get(&bond).is_some_and(|hb| {
            [*hb, hb + 1].iter().all(|h| self.incoming_wedge(*h, false).is_some())
        })
    }

    /// Corners where a wedge's wide end meets another wedge.
    fn miter(&self, p: Vec2, hb: usize, near: usize) -> (Vec2, Vec2) {
        let (d, n) = (self.t.half_bonds[hb].dir, self.t.half_bonds[near].dir);
        let (cos, sin) = (d.dot(n), d.cross(n));
        let half = (0.5 * (1.0 - cos)).max(0.0).sqrt();
        let turn = if sin >= 0.0 { -half } else { half };
        let mid = n.rotate_sc(turn, (0.5 * (1.0 + cos)).max(0.0).sqrt());
        let reach = mid * (0.7 * self.o.stereo_bond / (half + 0.3));
        if sin > 0.0 { (p + reach, p - reach) } else { (p - reach, p + reach) }
    }

    fn bond_color(&self, b: &Bond) -> Color {
        let colored =
            matches!(self.o.stereo_colors, StereoColors::BondsOnly | StereoColors::LabelsAndBonds);
        let label = |a: Id| self.s.atoms.get(a).and_then(|a| a.stereo_label.as_deref());
        match (label(b.begin), label(b.end)) {
            (Some(l), None) | (None, Some(l)) if colored && b.stereo != BondStereo::None => {
                self.stereo_color(l)
            }
            _ => BLACK,
        }
    }

    /// Haptic bonds are plain lines, which end in the middle of a group.
    fn haptic_bonds(&mut self) {
        for (id, h) in self.s.haptics.iter() {
            let [Some(p1), Some(p2)] = h.ends.map(|e| self.s.haptic_pos(e)) else { continue };
            let (p1, p2) = (p1 * self.o.scale, p2 * self.o.scale);
            let length = p1.dist(p2);
            if length == 0.0 {
                continue;
            }
            let dir = (p2 - p1).normalized();
            // An end that is one atom starts clear of its label.
            let end = |e: HapticEnd, p: Vec2, dir: Vec2| match e {
                HapticEnd::Atom(atom) => self.shifted_end(atom, p, dir, Some(length)),
                HapticEnd::Group(_) => p,
            };
            let (a, b) = (end(h.ends[0], p1, dir), end(h.ends[1], p2, -dir));
            self.path(Item::Haptic(id), BOND, stroke(a, b), self.o.line(BLACK));
        }
    }

    fn bond(&mut self, id: Id, b: &Bond) {
        let Some(e) = self.ends(id, b) else { return };
        let item = Item::Bond(id);
        let o = self.o;
        let (line, color) = (o.line(BLACK), self.bond_color(b));
        let shift = self.double_shift(e.hb);
        let wide = 0.7 * o.stereo_bond;
        let length = e.a.dist(e.b);
        let along = (e.b - e.a).normalized();
        let bold = self.is_bold(id);
        let wedges = [e.hb, e.hb + 1].map(|h| self.incoming_wedge(h, true));
        let mut segs: Vec<Seg> = Vec::new();
        let mut paint = line;
        match (b.kind, b.stereo) {
            (BondKind::Single, BondStereo::None) if self.heavy.contains_key(&id) => {
                paint = o.solid(color);
                let narrow = self.heavy[&id];
                let end = |p: Vec2, atom: Id, hb: usize| {
                    let is_heavy = |n: &&usize| {
                        let near = self.t.half_bonds[**n].bond;
                        near != id && self.heavy.contains_key(&near)
                    };
                    match self.t.neighbors(atom).iter().find(is_heavy) {
                        _ if narrow == Some(atom) => vec![p],
                        Some(n) => {
                            let (x, y) = self.miter(p, hb, *n);
                            vec![x, y]
                        }
                        None => vec![p],
                    }
                };
                let mut points = end(e.a, b.begin, e.hb);
                points.extend(end(e.b, b.end, e.hb + 1));
                segs = polygon(&points);
            }
            (BondKind::Single, BondStereo::Up) => {
                let near = wedges[1].filter(|_| !self.visible.contains(&b.end));
                paint = o.solid(color);
                segs = if let ([Some(n1), Some(n2)], true) = (wedges, bold) {
                    let (a1, a2) = self.miter(e.a, e.hb, n1);
                    let (a3, a4) = self.miter(e.b, e.hb + 1, n2);
                    polygon(&[a1, a2, a3, a4])
                } else if let Some(n) = near {
                    let (b2, b3) = self.miter(e.b, e.hb + 1, n);
                    polygon(&[e.a, b2, b3])
                } else {
                    polygon(&[e.a, e.b + e.norm * wide, e.b - e.norm * wide])
                };
            }
            (BondKind::Single, BondStereo::Down) => {
                paint = o.line(color);
                let lw = o.line_width();
                let length = length + 0.2;
                let count = |gap: f64| pieces((length - lw) / (lw + gap)) + 2.0;
                let mut gap = o.hash_spacing * lw;
                if gap >= length / 3.0 && count(gap) < 4.0 {
                    gap = (length - lw) / 3.0;
                }
                let n = count(gap);
                for i in 0..n as usize {
                    let i = i as f64;
                    let r = e.a + along * (length / (n - 1.0) * i);
                    let w = e.norm * (wide * (i + 0.5) / (n - 0.5));
                    segs.extend(stroke(r + w, r - w));
                }
            }
            (BondKind::Single, BondStereo::Either) => {
                paint = o.line(color);
                let lw = o.line_width();
                let n = pieces((length - lw) / (1.6 * lw)) + 2.0;
                segs.push(Seg::Move(e.a));
                for i in 0..n as usize {
                    let side = if i % 2 == 1 { -1.0 } else { 1.0 };
                    let i = i as f64 + 0.5;
                    let r = e.a + along * (length / (n - 0.5) * i);
                    segs.push(Seg::Line(r + e.norm * (side * wide * i / (n - 0.5))));
                }
            }
            (BondKind::Double, BondStereo::CisTrans) => {
                let [(a1, b1), (a2, b2)] = self.pair(&e, b, 0.0);
                segs.extend(stroke(a1, b2));
                segs.extend(stroke(a2, b1));
            }
            (BondKind::Double, _) => {
                if let ([Some(n1), Some(n2)], true) = (wedges, bold) {
                    let (a1, a2) = self.miter(e.a, e.hb, n1);
                    let (a3, a4) = self.miter(e.b, e.hb + 1, n2);
                    self.path(item, BOND, polygon(&[a1, a2, a3, a4]), o.solid(color));
                    let [first, second] = self.pair(&e, b, shift);
                    let inner = if shift < 0.0 { second } else { first };
                    segs.extend(stroke(inner.0, inner.1));
                } else {
                    for (a, b) in self.pair(&e, b, shift) {
                        segs.extend(stroke(a, b));
                    }
                }
            }
            (BondKind::Triple, _) => {
                for s in [0.0, 1.0, -1.0] {
                    let n = e.norm * (s * o.bond_space);
                    segs.extend(stroke(e.a + n, e.b + n));
                }
            }
            (BondKind::Aromatic, _) => {
                let halves = [e.hb, e.hb + 1];
                let in_ring = halves
                    .iter()
                    .filter_map(|h| self.t.half_bonds[*h].ring)
                    .any(|r| self.t.rings[r].aromatic);
                if in_ring {
                    segs.extend(stroke(e.a, e.b));
                } else {
                    let [first, second] = self.pair(&e, b, shift);
                    let (dashed, solid) =
                        if shift > 0.0 { (first, second) } else { (second, first) };
                    segs.extend(stroke(solid.0, solid.1));
                    self.path(item, BOND, stroke(dashed.0, dashed.1), o.dashed(4.0, 3.0));
                }
            }
            (BondKind::SingleOrAromatic | BondKind::DoubleOrAromatic, _) => {
                let both = b.kind == BondKind::DoubleOrAromatic;
                let first_dotted = both || shift > 0.0;
                let second_dotted = both || shift <= 0.0;
                let [first, second] = self.pair(&e, b, shift);
                for ((a, b), dotted) in [(first, first_dotted), (second, second_dotted)] {
                    if dotted {
                        dash_dots(a, b, o.scale, &mut segs);
                    } else {
                        segs.extend(stroke(a, b));
                    }
                }
            }
            (BondKind::SingleOrDouble, _) => {
                let mut n = pieces(length / (o.bond_space + o.line_width()).round()) as usize;
                n += usize::from(n.is_multiple_of(2));
                let side = e.norm * (o.bond_space / 2.0);
                for i in 0..n {
                    let at = |i: usize| e.a.lerp(e.b, i as f64 / n as f64);
                    if i % 2 == 0 {
                        segs.extend(stroke(at(i), at(i + 1)));
                    } else {
                        segs.extend(stroke(at(i) + side, at(i + 1) + side));
                        segs.extend(stroke(at(i) - side, at(i + 1) - side));
                    }
                }
            }
            (BondKind::Any, _) => {
                paint = o.dashed(4.0, 3.0);
                segs.extend(stroke(e.a, e.b));
            }
            (BondKind::Hydrogen, _) => {
                paint = o.dashed(1.0, 1.0);
                segs.extend(stroke(e.a, e.b));
            }
            (BondKind::Dative, _) => {
                let lw = o.bond_thickness;
                let back = e.b - along * (5.0 * lw).min(length);
                segs.extend(stroke(e.a, back));
                let side = e.norm * (1.5 * lw);
                let head = Paint { stroke: None, ..o.solid(BLACK) };
                self.path(item, BOND, polygon(&[e.b, back + side, back - side]), head);
            }
            _ => {
                paint = o.line(color);
                segs.extend(stroke(e.a, e.b));
            }
        }
        self.path(item, BOND, segs, paint);
        self.reacting_center(item, b, &e);
        self.bond_mark(id, b, &e, shift);
    }

    fn reacting_center(&mut self, item: Item, b: &Bond, e: &Ends) {
        let lw = self.o.line_width();
        let bs = self.o.bond_space / 2.0;
        let c = (e.a + e.b) * 0.5;
        let d = (e.b - e.a).normalized();
        let n = d.turn_left();
        let (across, tilt) = (3.0 * bs, 0.2 * 3.0 * bs);
        // A line across the bond, moved along it and tilted.
        let cut = |along: f64, tilt: f64| {
            stroke(c + n * across + d * (along + tilt), c - n * across + d * (along - tilt))
        };
        let mut segs = Vec::new();
        match b.reacting_center {
            -1 => {
                segs.extend(cut(0.0, tilt));
                segs.extend(cut(0.0, -tilt));
            }
            1 => {
                segs.extend(cut(lw, tilt));
                segs.extend(cut(-lw, tilt));
                for side in [n * (1.5 * bs), n * (-1.5 * bs)] {
                    segs.extend(stroke(c + d * (1.5 * bs) + side, c - d * (1.5 * bs) + side));
                }
            }
            4 | 12 => {
                segs.extend(cut(2.0 * lw, 0.0));
                segs.extend(cut(-2.0 * lw, 0.0));
            }
            _ => {}
        }
        if matches!(b.reacting_center, 8 | 12) {
            segs.extend(cut(0.0, 0.0));
        }
        if !segs.is_empty() {
            self.path(item, DATA, segs, self.o.line(BLACK));
        }
    }

    fn bond_mark(&mut self, id: Id, b: &Bond, e: &Ends, shift: f64) {
        let item = Item::Bond(id);
        let text = match (&b.custom_query, b.topology) {
            (Some(q), _) => shorten(q),
            (None, BondTopology::Ring) => "rng".into(),
            (None, BondTopology::Chain) => "chn".into(),
            _ => String::new(),
        };
        let space = self.o.bond_space;
        let c = (e.a + e.b) * 0.5;
        let size = self.o.sub_size;
        if !text.is_empty() {
            let mut fixed = self.o.line_width();
            let mut n = e.norm;
            if shift > 0.0 {
                n = -n;
            } else if shift == 0.0 {
                fixed += space / 2.0;
            }
            if b.kind == BondKind::Triple {
                fixed += space;
            }
            let at = c + v2(n.x * (2.0 * space + fixed), n.y * (space + fixed));
            self.text(item, DATA, at, &text, size, Style::default(), BLACK);
        }
        if let Some(cip) = &b.cip {
            let size = (self.o.font_size * 0.8).floor();
            self.text(
                item,
                INFO,
                c + e.norm * 12.0,
                &format!("({cip})"),
                size,
                Style::default(),
                BLACK,
            );
        }
        if self.o.bond_ids {
            self.text(item, INFO, c + e.norm * 8.0, &id.to_string(), size, Style::default(), BLACK);
        }
    }

    fn rings(&mut self) {
        let t = self.t;
        for ring in t.rings.iter().filter(|r| r.aromatic) {
            let atoms: Vec<Id> = ring.half_bonds.iter().map(|h| t.half_bonds[*h].begin).collect();
            let group = self.hidden.get(&atoms[0]);
            if group.is_some() && atoms.iter().all(|a| self.hidden.get(a) == group) {
                continue;
            }
            let points: Vec<Vec2> = atoms.iter().map(|a| self.s.pos(*a) * self.o.scale).collect();
            let n = points.len();
            let center = points.iter().fold(Vec2::default(), |s, p| s + *p) * (1.0 / n as f64);
            if ring.convex && self.o.aromatic_circle {
                let radius = (0..n)
                    .map(|i| {
                        let side = (points[(i + 1) % n] - points[i]).turn_left().normalized();
                        (points[i] - center).dot(side)
                    })
                    .fold(f64::INFINITY, f64::min);
                let radius = v2(radius, radius) * 0.7;
                let paint = self.o.line(BLACK);
                self.add(Item::Decoration, DATA, Form::Ellipse { center, radius, paint });
                continue;
            }
            let inner: Vec<Vec2> = (0..n)
                .map(|i| {
                    let (now, next) = (ring.half_bonds[i], ring.half_bonds[(i + 1) % n]);
                    let (d1, d2) = (t.half_bonds[now].dir, t.half_bonds[next].dir);
                    let half = (std::f64::consts::PI - d1.angle_to(d2)) / 2.0;
                    let sin = half.sin().abs().max(0.1).copysign(half.sin());
                    points[(i + 1) % n] - d2.rotate(half) * (self.o.bond_space / sin)
                })
                .collect();
            self.path(Item::Decoration, DATA, polygon(&inner), self.o.dashed(4.0, 3.0));
        }
    }

    // ---- groups ----

    /// The box around an atom and its label, in pixels.
    fn atom_box(&self, id: Id) -> Option<Rect> {
        let p = self.s.atoms.get(id)?.pos * self.o.scale;
        let boxes = self.boxes.get(&id).into_iter().flatten().copied();
        Some(boxes.reduce(Rect::union).unwrap_or(Rect { min: p, max: p }))
    }

    /// Square brackets left and right of a box. Returns the right one's x.
    fn bracket_pair(&mut self, item: Item, r: Rect) {
        let arm = (0.25 * self.o.scale).min(0.3 * r.width());
        let paint = Paint { width: 0.5 * self.o.scale / 20.0, ..self.o.line(BRACKET) };
        for (x, arm) in [(r.min.x, arm), (r.max.x, -arm)] {
            let segs = [
                Seg::Move(v2(x + arm, r.min.y)),
                Seg::Line(v2(x, r.min.y)),
                Seg::Line(v2(x, r.max.y)),
                Seg::Line(v2(x + arm, r.max.y)),
            ];
            self.path(item, DATA, segs, paint);
        }
    }

    /// One bracket across a bond, as dark as the bonds.
    fn bracket(&mut self, item: Item, b: Bracket, shape: Brackets) {
        let scale = self.o.scale;
        let [p, q] = b.ends().map(|p| p * scale);
        // A place by how far it is from one end to the other, and out.
        let at = |along: f64, out: f64| p.lerp(q, along) + b.out * (out * ARM * scale);
        let segs = match shape {
            // The curve is in the middle of the bond, its ends lean inward.
            Brackets::Round => vec![
                Seg::Move(at(0.0, -1.0)),
                Seg::Curve(at(0.28, 1.0 / 3.0), at(0.72, 1.0 / 3.0), at(1.0, -1.0)),
            ],
            Brackets::Square => {
                vec![Seg::Move(at(0.0, -1.0)), Seg::Line(p), Seg::Line(q), Seg::Line(at(1.0, -1.0))]
            }
            Brackets::Curly => vec![
                Seg::Move(at(0.0, -1.0)),
                Seg::Curve(at(0.0, -0.2), at(0.06, 0.0), at(0.15, 0.0)),
                Seg::Line(at(0.35, 0.0)),
                Seg::Curve(at(0.44, 0.0), at(0.49, 0.2), at(0.5, 1.0)),
                Seg::Curve(at(0.51, 0.2), at(0.56, 0.0), at(0.65, 0.0)),
                Seg::Line(at(0.85, 0.0)),
                Seg::Curve(at(0.94, 0.0), at(1.0, -0.2), at(1.0, -1.0)),
            ],
        };
        self.path(item, DATA, segs, self.o.line(BLACK));
    }

    fn sgroup(&mut self, id: Id, g: &SGroup) {
        let item = Item::SGroup(id);
        let scale = self.o.scale;
        let border = 0.15 * scale;
        let pad = if g.kind == SGroupKind::Copolymer { v2(1.2, 1.2) } else { v2(0.2, 0.4) } * scale;
        let boxes = g.atoms.iter().filter_map(|a| self.atom_box(*a));
        let Some(r) = boxes.reduce(Rect::union) else {
            return;
        };
        let mut r = r.expand(border + pad.x, border + pad.y);
        if g.is_contracted() || g.is_unnamed_superatom() || g.field_name == "MRV_IMPLICIT_H" {
            return;
        }
        let on_bonds = self.s.brackets_of(g);
        if let Some(pair) = on_bonds {
            let ends = pair.iter().flat_map(Bracket::ends).map(|p| p * scale);
            r = Rect::of_points(ends).unwrap_or(r);
        }
        self.scene.brackets.insert(id, r);
        if g.kind == SGroupKind::Data {
            self.data_group(id, g, r);
            return;
        }
        if let Some(pair) = on_bonds {
            for b in pair {
                self.bracket(item, b, g.brackets.unwrap_or(Brackets::Square));
            }
        } else {
            self.bracket_pair(item, r);
        }
        let connectivity = if g.connectivity.is_empty() { "eu" } else { &g.connectivity };
        let mut italic = Style::default();
        let (lower, upper) = match g.kind {
            SGroupKind::Multiple => (g.mul.unwrap_or(1).to_string(), ""),
            SGroupKind::Sru => {
                let n = if g.subscript.is_empty() { "n" } else { &g.subscript };
                (n.to_string(), if connectivity == "ht" { "" } else { connectivity })
            }
            SGroupKind::Copolymer => (g.subtype.clone().unwrap_or_default(), connectivity),
            SGroupKind::Superatom => {
                italic.italic = true;
                (g.name.clone(), "")
            }
            _ => (String::new(), ""),
        };
        let size = self.o.sub_size;
        // The texts go with the bracket further right, or below in a column.
        let last = on_bonds.map(|[a, b]| {
            let d = b.at - a.at;
            let is_b = if d.x.abs() > 0.1 { d.x > 0.0 } else { d.y > 0.0 };
            if is_b { b } else { a }
        });
        let ends = last.map(|b| (b.ends().map(|p| p * scale), b.out));
        let (corners, out) = ends.unwrap_or(([r.max, v2(r.max.x, r.min.y)], v2(1.0, 0.0)));
        for (text, corner) in [lower.as_str(), upper].into_iter().zip(corners) {
            if !text.is_empty() {
                let half = (font::width(text, size, italic) / 2.0).max(3.0) + 2.0;
                let at = corner + v2(out.x * half, out.y * (size / 2.0 + 2.0));
                self.text(item, DATA, at, text, size, italic, BLACK);
            }
        }
    }

    fn data_group(&mut self, id: Id, g: &SGroup, bracket: Rect) {
        let size = self.o.sub_size;
        let text = g.field_value.trim_end();
        let lines: Vec<&str> = text.split('\n').collect();
        let w = lines.iter().map(|l| font::width(l, size, Style::default())).fold(0.0, f64::max);
        let leading = 1.2 * size;
        let h = font::height(size) + leading * (lines.len() - 1) as f64;
        let centers: Vec<Vec2> = if g.attached == Some(true) {
            let atoms = g.atoms.iter().filter_map(|a| {
                let p = self.s.atoms.get(*a)?.pos * self.o.scale;
                Some(v2(p.x.max(self.atom_box(*a)?.max.x) + self.o.line_width(), p.y))
            });
            atoms.map(|p| p + v2(0.5 * (w + 2.0), -0.3 * (h + 2.0))).collect()
        } else {
            let bracket = bracket.scale(1.0 / self.o.scale);
            let p = g.label_pos.unwrap_or_else(|| self.s.default_label_pos(g, Some(bracket)));
            let bond = g.context.as_deref() == Some("Bond");
            let shift = if bond { v2(0.0, 0.0) } else { v2(0.5 * w + 1.0, -0.5 * h - 1.0) };
            vec![p * self.o.scale + shift]
        };
        for c in centers {
            let rect = Rect::centered(c, w + 2.0, h + 2.0);
            let paint = Paint { width: 1.0, ..self.o.solid(WHITE) };
            self.add(Item::SGroupData(id), DATA, Form::Rect { rect, corner: 3.0, paint });
            for (i, line) in lines.iter().enumerate() {
                let y = (i as f64 - (lines.len() - 1) as f64 / 2.0) * leading;
                let at = c + v2(0.0, y);
                self.text(Item::SGroupData(id), DATA, at, line, size, Style::default(), BLACK);
            }
            let all = self.scene.data.get(&id).map_or(rect, |r| r.union(rect));
            self.scene.data.insert(id, all);
        }
    }

    fn rgroups(&mut self) {
        let scale = self.o.scale;
        let lw = self.o.line_width();
        for (n, g) in &self.s.rgroups {
            let atoms = self.s.atoms.iter().filter(|(_, a)| a.rgroup == Some(*n));
            let boxes: Vec<Rect> = atoms.filter_map(|(id, _)| self.atom_box(id)).collect();
            let Some(r) = boxes.into_iter().reduce(Rect::union) else {
                continue;
            };
            let r = r.expand(0.35 * scale, 0.55 * scale);
            let item = Item::RGroup(*n);
            self.bracket_pair(item, r);
            let (big, small) = (1.2 * self.o.font_size, 0.7 * self.o.font_size);
            let y = r.center().y;
            let label = format!("R{n}=");
            let w = font::width(&label, big, Style::default());
            let at = v2(r.min.x - w / 2.0 - lw, y);
            self.text(item, DATA, at, &label, big, Style::default(), BLACK);
            let mut top = y + font::height(big) / 2.0 + lw / 2.0;
            for line in logic_text(*n, g).lines() {
                let w = font::width(line, small, Style::default());
                let at = v2(r.min.x - w / 2.0 - 6.0 * lw, top + font::height(small) / 2.0);
                self.text(item, DATA, at, line, small, Style::default(), BLACK);
                top += 1.2 * small;
            }
        }
    }

    fn stereo_flag_texts(&mut self) {
        if !self.o.stereo_flags || self.o.ignore_chiral_flag {
            return;
        }
        for (flag, place) in std::mem::take(&mut self.flags.places) {
            let text = match flag {
                Flag::Abs => "ABS",
                Flag::And => "AND Enantiomer",
                Flag::Or => "OR Enantiomer",
                Flag::Mixed => "Mixed",
            };
            let at = place * self.o.scale;
            self.text(Item::Decoration, DATA, at, text, self.o.font_size, Style::default(), BLACK);
        }
    }

    // ---- reactions and annotations ----

    fn images_and_shapes(&mut self) {
        let scale = self.o.scale;
        for (id, image) in self.s.images.iter() {
            self.add(Item::Image(id), 0, Form::Image { rect: image.rect.scale(scale), id });
        }
        let paint = Paint { width: 1.0, ..self.o.line(BLACK) };
        for (id, shape) in self.s.shapes.iter() {
            let [a, b] = shape.pos.map(|p| p * scale);
            let rect = Rect::new(a, b);
            let form = match shape.mode {
                ShapeMode::Ellipse => {
                    let radius = v2(rect.width(), rect.height()) * 0.5;
                    Form::Ellipse { center: rect.center(), radius, paint }
                }
                ShapeMode::Rectangle => Form::Rect { rect, corner: 0.0, paint },
                ShapeMode::Line => Form::Path(stroke(a, b).to_vec(), paint),
            };
            self.add(Item::Shape(id), DATA, form);
        }
    }

    fn reaction(&mut self) {
        let scale = self.o.scale;
        let line = self.o.line(BLACK);
        for (id, p) in self.s.pluses.iter() {
            let (c, r) = (*p * scale, scale / 5.0);
            let mut segs = stroke(c - v2(0.0, r), c + v2(0.0, r)).to_vec();
            segs.extend(stroke(c - v2(r, 0.0), c + v2(r, 0.0)));
            self.path(Item::Plus(id), DATA, segs, line);
        }
        for (id, a) in self.s.arrows.iter() {
            for (segs, filled) in arrow(a, scale) {
                let paint = if filled { self.o.solid(BLACK) } else { line };
                self.path(Item::Arrow(id), DATA, segs, paint);
            }
        }
        for (id, m) in self.s.multitail_arrows.iter() {
            let (base, head) = multitail(m, scale);
            self.path(Item::Multitail(id), DATA, base, line);
            self.path(Item::Multitail(id), DATA, head, self.o.solid(BLACK));
        }
    }

    fn text_block(&mut self, id: Id, t: &Text) {
        let item = Item::Text(id);
        let origin = t.pos * self.o.scale;
        let mut y = 0.0;
        for p in &t.paragraphs {
            let mut x = 0.0;
            let half = font::height(self.o.font_size) / 2.0;
            let (mut top, mut bottom) = (-half, half);
            for run in &p.runs {
                let base = run.size.unwrap_or(self.o.font_size);
                let small = run.size.unwrap_or(self.o.sub_size) * 0.5;
                let (size, shift) = match (run.subscript, run.superscript) {
                    (true, _) => (small, base / 4.0),
                    (_, true) => (small, -base / 3.0),
                    _ => (base, 0.0),
                };
                let style = Style { bold: run.bold, italic: run.italic };
                let h = font::height(size);
                // Runs are centered on the line, and the first line on `pos`.
                let mid = shift;
                (top, bottom) = (top.min(mid - h / 2.0), bottom.max(mid + h / 2.0));
                let pos = origin + v2(x, y + mid - h / 2.0 + font::ascent(size));
                let color = run.color.as_deref().and_then(parse_color).unwrap_or(BLACK);
                let text = run.text.clone();
                x += font::width(&text, size, style);
                self.add(item, DATA, Form::Text { pos, text, size, style, color, opacity: 1.0 });
            }
            y += bottom - top;
        }
    }
}

/// How much room a text takes, in bond lengths.
pub fn text_size(t: &Text, o: &Options) -> Vec2 {
    let mut size = Vec2::default();
    for p in &t.paragraphs {
        let line = |r: &TextRun| {
            let small = r.subscript || r.superscript;
            let base = r.size.unwrap_or(o.font_size);
            let size = if small { r.size.unwrap_or(o.sub_size) * 0.5 } else { base };
            let style = Style { bold: r.bold, italic: r.italic };
            v2(font::width(&r.text, size, style), font::height(size))
        };
        let parts: Vec<Vec2> = p.runs.iter().map(line).collect();
        size.x = size.x.max(parts.iter().map(|r| r.x).sum());
        size.y += parts.iter().map(|r| r.y).fold(font::height(o.font_size), f64::max);
    }
    size * (1.0 / o.scale)
}

/// `#rrggbb`.
pub fn parse_color(text: &str) -> Option<Color> {
    let hex = text.trim().strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii())?;
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

fn logic_text(n: u32, g: &RGroup) -> String {
    let range = match g.range.chars().next() {
        None => ">0".into(),
        Some('>' | '<' | '=') => g.range.clone(),
        Some(_) => format!("={}", g.range),
    };
    let rest = if g.resth { " (RestH)" } else { "" };
    match g.if_then {
        0 => format!("R{n}{range}{rest}"),
        then => format!("IF R{n}{range}{rest}\nTHEN R{then}"),
    }
}

fn mapping_text(a: &Atom) -> String {
    let mut parts = Vec::new();
    if a.aam > 0 {
        parts.push(a.aam.to_string());
    }
    match a.inv_ret {
        Inversion::Inverts => parts.push("Inv".into()),
        Inversion::Retains => parts.push("Ret".into()),
        Inversion::None | Inversion::Other(_) => {}
    }
    if a.exact_change {
        parts.push("ext".into());
    }
    parts.join(",")
}

/// Query properties as drawn next to an atom.
pub fn query_text(a: &Atom) -> String {
    let mut parts: Vec<String> = Vec::new();
    let count = |prefix: &str, v: i32, any: &str| match v {
        0 => None,
        -1 => Some(format!("{prefix}0")),
        -2 => Some(format!("{prefix}{any}")),
        n => Some(format!("{prefix}{n}")),
    };
    if a.has_smarts_props() {
        if let Some(q) = &a.query.custom_query {
            return q.clone();
        }
        let q = &a.query;
        parts
            .extend(q.aromaticity.as_ref().map(|v| if v == "aromatic" { "a" } else { "A" }.into()));
        parts.extend(a.unsaturated.then(|| "u".into()));
        parts.extend(count("x", a.ring_bond_count, "0"));
        parts.extend(count("D", a.substitution_count, "0"));
        parts.extend((a.h_count > 0).then(|| format!("H{}", a.h_count - 1)));
        parts.extend(a.implicit_h_count.map(|n| format!("h{n}")));
        parts.extend(q.ring_membership.map(|n| format!("R{n}")));
        parts.extend(q.ring_size.map(|n| format!("r{n}")));
        parts.extend(q.connectivity.map(|n| format!("X{n}")));
        parts
            .extend(q.chirality.as_ref().map(|v| if v == "clockwise" { "@@" } else { "@" }.into()));
    } else {
        parts.extend(count("rb", a.ring_bond_count, "*"));
        parts.extend(count("s", a.substitution_count, "*"));
        parts.extend(a.unsaturated.then(|| "u".into()));
        parts.extend((a.h_count > 0).then(|| format!("H{}", a.h_count - 1)));
    }
    parts.join(";")
}

/// Dash, gap, dot, gap: the pattern of "or aromatic" query bonds.
fn dash_dots(a: Vec2, b: Vec2, scale: f64, out: &mut Vec<Seg>) {
    const PATTERN: [f64; 4] = [0.125, 0.125, 0.005, 0.125];
    let (length, d) = (a.dist(b), (b - a).normalized());
    let shortest = length / MOST_PIECES * PATTERN.len() as f64 / PATTERN.iter().sum::<f64>();
    let scale = scale.max(shortest);
    let mut at = 0.0;
    for (i, part) in PATTERN.iter().cycle().enumerate() {
        if at >= length || !length.is_finite() {
            break;
        }
        let next = at + part * scale;
        if i % 2 == 0 {
            out.extend(stroke(a + d * at, a + d * next.min(length)));
        }
        at = next;
    }
}

/// The wavy line across the end of an attachment point.
fn wave(center: Vec2, dir: Vec2, scale: f64) -> Vec<Seg> {
    let place = |p: Vec2| center + p.rotate(dir.angle() - std::f64::consts::FRAC_PI_2) * scale;
    let mut at = v2(13.0, 1.5);
    let mut out = vec![Seg::Move(place(at))];
    let bends: [(f64, f64, f64); 8] = [
        // Line to the next bend, then how far the bend itself reaches.
        (-1.5, 3.7, 0.8),
        (-1.7, -4.4, -0.8),
        (-1.7, 4.4, 0.8),
        (-1.8, -4.4, -0.8),
        (-1.7, 4.4, 0.8),
        (-1.7, -4.4, -0.8),
        (-1.6, 4.2, 0.85),
        (-1.2, -3.5, 0.0),
    ];
    for (dx, dy, bend) in bends {
        at = at + v2(dx, dy);
        out.push(Seg::Line(place(at)));
        if bend != 0.0 {
            let to = at + v2(-1.9, 0.0);
            let (c1, c2) = (at + v2(-0.3, bend), to + v2(0.4, bend));
            out.push(Seg::Curve(place(c1), place(c2), place(to)));
            at = to;
        }
    }
    out
}

/// The parts of a reaction arrow, each with whether it is filled.
fn arrow(a: &Arrow, scale: f64) -> Vec<(Vec<Seg>, bool)> {
    let [start, end] = a.pos.map(|p| p * scale);
    let (len, dir) = (start.dist(end), (end - start).normalized());
    let (hl, hw, notch, off) = (0.25 * scale, 0.125 * scale, 0.1 * scale, 0.1 * scale);
    let place = |x: f64, y: f64| start + dir * x + dir.turn_left() * y;
    let open = |points: &[(f64, f64)]| -> Vec<Seg> {
        let segs = points.iter().map(|(x, y)| Seg::Line(place(*x, *y)));
        let mut segs: Vec<Seg> = segs.collect();
        if let Some(Seg::Line(p)) = segs.first().copied() {
            segs[0] = Seg::Move(p);
        }
        segs
    };
    let closed = |points: &[(f64, f64)]| {
        let mut segs = open(points);
        segs.push(Seg::Close);
        segs
    };
    let shaft = |y: f64, from: f64, to: f64| (open(&[(from, y), (to, y)]), false);
    let u = 0.2 * scale;
    if a.mode.is_arc() {
        return arc_arrow(&a.mode, len, a.height.unwrap_or(0.0) * scale, hl, hw, notch, &place);
    }
    // Two half arrows, with a head of these three points from the tip back.
    let halves = |inset: f64, hw: f64, notch: f64, filled: bool| {
        let mut parts = vec![shaft(-off, 0.0, len), shaft(off, inset, len - inset)];
        for points in [
            [(len, -off), (len - hl, -hw - off), (len - hl + notch, -off)],
            [(inset, off), (inset + hl, hw + off), (inset + hl - notch, off)],
        ] {
            let segs = if filled { closed(&points) } else { open(&points[..2]) };
            parts.push((segs, filled));
        }
        parts
    };
    match a.mode {
        ArrowMode::FilledTriangle => vec![
            shaft(0.0, 0.0, len),
            (closed(&[(len, 0.0), (len - hl, hw), (len - hl, -hw)]), true),
        ],
        ArrowMode::FilledBow | ArrowMode::Failed => {
            let mut parts = vec![
                shaft(0.0, 0.0, len),
                (
                    closed(&[(len, 0.0), (len - hl, hw), (len - hl + notch, 0.0), (len - hl, -hw)]),
                    true,
                ),
            ];
            if a.mode == ArrowMode::Failed {
                let (c, f) = (len / 2.0, 0.2 * scale);
                parts.push((open(&[(c + f, f), (c - f, -f)]), false));
                parts.push((open(&[(c + f, -f), (c - f, f)]), false));
            }
            parts
        }
        ArrowMode::DashedOpenAngle => {
            let step = (0.0875 * scale).max(len / MOST_PIECES);
            let mut parts: Vec<_> = (0..(len / step).ceil() as usize)
                .step_by(2)
                .map(|i| i as f64 * step)
                .map(|x| shaft(0.0, x, (x + step).min(len)))
                .collect();
            parts.push((open(&[(len - hl, hw), (len, 0.0), (len - hl, -hw)]), false));
            parts
        }
        ArrowMode::Retrosynthetic => [-1.0, 1.0]
            .map(|s| {
                let points =
                    [(0.0, s * off), (len, s * off), (len - hl, s * (hw + off)), (len + hl, 0.0)];
                (open(&points), false)
            })
            .to_vec(),
        ArrowMode::BothEndsFilledTriangle => vec![
            shaft(0.0, 0.0, len),
            (closed(&[(len, 0.0), (len - hl, hw), (len - hl, -hw)]), true),
            (closed(&[(0.0, 0.0), (hl, hw), (hl, -hw)]), true),
        ],
        ArrowMode::EquilibriumFilledTriangle => vec![
            shaft(-off, 0.0, len),
            (closed(&[(len, -off), (len - hl, hw - off), (len - hl, -hw - off)]), true),
            shaft(off, 0.0, len),
            (closed(&[(0.0, off), (hl, hw + off), (hl, -hw + off)]), true),
        ],
        ArrowMode::EquilibriumFilledHalfBow => halves(0.0, hw, notch, true),
        ArrowMode::EquilibriumOpenAngle => halves(0.0, hw, notch, false),
        // In the unbalanced kinds the lower one is shorter.
        ArrowMode::UnbalancedFilledHalfBow => halves(u, hw, notch, true),
        ArrowMode::UnbalancedOpenHalfAngle => halves(u, hw, notch, false),
        ArrowMode::UnbalancedLargeFilledHalfBow => halves(u, 1.5 * hw, notch, true),
        ArrowMode::UnbalancedFilledHalfTriangle => halves(u, hw, 0.0, true),
        _ => vec![
            shaft(0.0, 0.0, len),
            (open(&[(len - hl, notch), (len, 0.0), (len - hl, -notch)]), false),
        ],
    }
}

fn arc_arrow(
    mode: &ArrowMode,
    len: f64,
    height: f64,
    hl: f64,
    hw: f64,
    notch: f64,
    place: &dyn Fn(f64, f64) -> Vec2,
) -> Vec<(Vec<Seg>, bool)> {
    // Half an ellipse, as two Bezier quarters.
    const K: f64 = 0.552_284_749_830_793_4;
    let r = len / 2.0;
    let mut arc = vec![
        Seg::Move(place(0.0, 0.0)),
        Seg::Curve(place(0.0, -K * height), place(r - K * r, -height), place(r, -height)),
        Seg::Curve(place(r + K * r, -height), place(len, -K * height), place(len, 0.0)),
    ];
    let s = if height >= 0.0 { 1.0 } else { -1.0 };
    let (hl, hw, notch) = (s * hl, s * hw, s * notch);
    let tip = place(len, 0.0);
    let (left, right) = (place(len - hw, -hl), place(len + hw, -hl));
    match mode {
        ArrowMode::ArcFilledBow => {
            vec![(arc, false), (polygon(&[tip, left, place(len, -hl + notch), right]), true)]
        }
        ArrowMode::ArcFilledTriangle => {
            vec![(arc, false), (polygon(&[tip, left, right]), true)]
        }
        _ => {
            arc.push(Seg::Line(right));
            if *mode != ArrowMode::ArcOpenHalfAngle {
                arc.extend(stroke(tip, left));
            }
            vec![(arc, false)]
        }
    }
}

fn multitail(m: &MultitailArrow, scale: f64) -> (Vec<Seg>, Vec<Seg>) {
    let head = m.head * scale;
    let [a, b] = m.spine.map(|p| p * scale);
    let (x, top, bottom) = (a.x, a.y.min(b.y), a.y.max(b.y));
    let mut tails: Vec<Vec2> = m.tails.iter().map(|t| *t * scale).collect();
    tails.sort_by(|a, b| a.y.total_cmp(&b.y));
    let tail_x = tails.first().map_or(x - scale, |t| t.x);
    let bend = 6.0;
    // A quarter turn; Ketcher draws it as a quadratic curve.
    let quad = |from: Vec2, corner: Vec2, to: Vec2| {
        Seg::Curve(from.lerp(corner, 2.0 / 3.0), to.lerp(corner, 2.0 / 3.0), to)
    };
    let mut segs = vec![
        Seg::Move(v2(tail_x, top)),
        Seg::Line(v2(x - bend, top)),
        quad(v2(x - bend, top), v2(x, top), v2(x, top + bend)),
        Seg::Line(v2(x, bottom - bend)),
        quad(v2(x, bottom - bend), v2(x, bottom), v2(x - bend, bottom)),
        Seg::Line(v2(tail_x, bottom)),
    ];
    for t in tails.iter().filter(|t| t.y > top + 0.01 && t.y < bottom - 0.01) {
        segs.extend(stroke(*t, v2(x, t.y)));
    }
    let (hl, hw) = (0.25 * scale, 0.125 * scale);
    segs.extend(stroke(v2(x, head.y), v2(head.x - hl, head.y)));
    (segs, polygon(&[head, head - v2(hl, hw), head - v2(hl, -hw)]))
}
