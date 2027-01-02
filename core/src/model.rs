//! The molecule model: what a Ketcher canvas holds.
//!
//! A [`Struct`] stores only what the user drew. Everything that follows from it
//! (neighbors, rings, valence, implicit hydrogens) lives in
//! [`crate::topology::Topology`] and is rebuilt after an edit.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::Value;

use crate::elements::{by_number, element};
use crate::geom::{Rect, Vec2, v2};
use crate::haptic::{AttachmentGroup, Haptic, HapticEnd};
use crate::monomers::{Link, LinkEnd, Monomer, REACH};
use crate::scene::{Color, Item};

pub use crate::kinds::{
    ArrowMode, BondKind, BondStereo, BondTopology, Inversion, Radical, SGroupKind, ShapeMode,
};

pub type Id = u32;

/// Items by id, in id order. Ids are never reused while a pool lives.
///
/// Clones share their items until one of them changes an item, so that undo
/// can keep many versions of a large drawing.
#[derive(Debug, Clone)]
pub struct Pool<T> {
    items: BTreeMap<Id, Arc<T>>,
    next: Id,
}

impl<T: PartialEq> PartialEq for Pool<T> {
    fn eq(&self, other: &Self) -> bool {
        self.next == other.next
            && self.items.len() == other.items.len()
            && self.items.iter().zip(&other.items).all(|((i, a), (j, b))| i == j && same(a, b))
    }
}

fn same<T: PartialEq>(a: &Arc<T>, b: &Arc<T>) -> bool {
    Arc::ptr_eq(a, b) || a == b
}

impl<T: PartialEq> Pool<T> {
    /// Share the items that are equal with another pool.
    fn share(&mut self, other: &Self) {
        for (id, item) in &mut self.items {
            if let Some(o) = other.items.get(id).filter(|o| same(item, o)) {
                *item = o.clone();
            }
        }
    }
}

impl<T> Default for Pool<T> {
    fn default() -> Self {
        Pool { items: BTreeMap::new(), next: 0 }
    }
}

impl<T: Clone> Pool<T> {
    pub fn add(&mut self, item: T) -> Id {
        let id = self.next;
        self.next += 1;
        self.items.insert(id, Arc::new(item));
        id
    }
    pub fn get(&self, id: Id) -> Option<&T> {
        self.items.get(&id).map(Arc::as_ref)
    }
    pub fn get_mut(&mut self, id: Id) -> Option<&mut T> {
        self.items.get_mut(&id).map(Arc::make_mut)
    }
    pub fn remove(&mut self, id: Id) -> Option<T> {
        self.items.remove(&id).map(Arc::unwrap_or_clone)
    }
    pub fn contains(&self, id: Id) -> bool {
        self.items.contains_key(&id)
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (Id, &T)> {
        self.items.iter().map(|(k, v)| (*k, v.as_ref()))
    }
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Id, &mut T)> {
        self.items.iter_mut().map(|(k, v)| (*k, Arc::make_mut(v)))
    }
    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.items.values().map(Arc::as_ref)
    }
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.items.values_mut().map(Arc::make_mut)
    }
    pub fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.items.keys().copied()
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    pub fn retain(&mut self, mut keep: impl FnMut(Id, &mut T) -> bool) {
        self.items.retain(|id, item| keep(*id, Arc::make_mut(item)));
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AtomList {
    pub not_list: bool,
    /// Atomic numbers.
    pub ids: Vec<u32>,
}

impl AtomList {
    pub fn labels(&self) -> Vec<&'static str> {
        self.ids.iter().filter_map(|n| by_number(*n)).map(|e| e.label).collect()
    }
    /// Text as drawn on the canvas, e.g. `![C,N]`.
    pub fn label(&self) -> String {
        format!("{}[{}]", if self.not_list { "!" } else { "" }, self.labels().join(","))
    }
}

/// SMARTS query properties.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct QueryProps {
    pub aromaticity: Option<String>,
    pub ring_membership: Option<i32>,
    pub ring_size: Option<i32>,
    pub connectivity: Option<i32>,
    pub chirality: Option<String>,
    pub custom_query: Option<String>,
}

impl QueryProps {
    pub fn is_empty(&self) -> bool {
        *self == QueryProps::default()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Atom {
    pub label: String,
    pub pos: Vec2,
    pub z: f64,
    pub alias: Option<String>,
    pub charge: i32,
    pub isotope: Option<i32>,
    pub radical: Radical,
    /// -1 when not set.
    pub explicit_valence: i32,
    pub implicit_h_count: Option<i32>,
    pub ring_bond_count: i32,
    pub substitution_count: i32,
    pub unsaturated: bool,
    /// 0 when not set, otherwise the count plus one.
    pub h_count: i32,
    pub query: QueryProps,
    pub atom_list: Option<AtomList>,
    pub inv_ret: Inversion,
    pub exact_change: bool,
    /// Reaction atom mapping number, 0 when not set.
    pub aam: i32,
    /// For `R#` atoms: a bit per R-group, bit 0 being R1.
    pub rglabel: Option<u32>,
    /// 0 none, 1 primary, 2 secondary, 3 both.
    pub attachment_points: u8,
    /// Enhanced stereo label: `abs`, `&1`, `or2`.
    pub stereo_label: Option<String>,
    pub stereo_parity: i32,
    pub cip: Option<String>,
    /// The R-group this atom's fragment is a member of.
    pub rgroup: Option<u32>,
}

impl Default for Atom {
    fn default() -> Self {
        Atom {
            label: "C".into(),
            pos: Vec2::default(),
            z: 0.0,
            alias: None,
            charge: 0,
            isotope: None,
            radical: Radical::None,
            explicit_valence: -1,
            implicit_h_count: None,
            ring_bond_count: 0,
            substitution_count: 0,
            unsaturated: false,
            h_count: 0,
            query: QueryProps::default(),
            atom_list: None,
            inv_ret: Inversion::None,
            exact_change: false,
            aam: 0,
            rglabel: None,
            attachment_points: 0,
            stereo_label: None,
            stereo_parity: 0,
            cip: None,
            rgroup: None,
        }
    }
}

/// R-group numbers held in an `rglabel` bit mask.
pub fn rgroup_numbers(mask: u32) -> Vec<u32> {
    (0..32).filter(|i| mask & (1 << i) != 0).map(|i| i + 1).collect()
}

pub fn rgroup_mask(numbers: impl IntoIterator<Item = u32>) -> u32 {
    numbers.into_iter().filter(|n| (1..=32).contains(n)).fold(0, |m, n| m | 1 << (n - 1))
}

impl Atom {
    pub fn new(label: &str, pos: Vec2) -> Atom {
        Atom { label: label.into(), pos, ..Atom::default() }
    }

    pub fn is_query(&self) -> bool {
        matches!(self.label.as_str(), "A" | "M" | "MH" | "X" | "XH" | "G" | "G*" | "GH" | "GH*")
            || self.substitution_count != 0
            || self.unsaturated
            || self.ring_bond_count != 0
            || self.h_count != 0
            || self.atom_list.is_some()
            || !self.query.is_empty()
    }

    /// A label that is neither an element nor one of the special labels.
    pub fn pseudo(&self) -> Option<&str> {
        let special = matches!(self.label.as_str(), "L" | "L#" | "R#");
        (!special && element(&self.label).is_none()).then_some(self.label.as_str())
    }

    pub fn is_plain_carbon(&self) -> bool {
        self.label == "C"
            && self.isotope.is_none()
            && self.radical == Radical::None
            && self.charge == 0
            && self.explicit_valence < 0
            && self.ring_bond_count == 0
            && self.substitution_count == 0
            && !self.unsaturated
            && self.h_count == 0
            && self.atom_list.is_none()
    }

    pub fn has_smarts_props(&self) -> bool {
        self.implicit_h_count.is_some() || !self.query.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bond {
    pub begin: Id,
    pub end: Id,
    pub kind: BondKind,
    pub stereo: BondStereo,
    pub topology: BondTopology,
    pub reacting_center: i32,
    pub cip: Option<String>,
    pub custom_query: Option<String>,
}

impl Bond {
    pub fn new(begin: Id, end: Id, kind: BondKind, stereo: BondStereo) -> Bond {
        Bond {
            begin,
            end,
            kind,
            stereo,
            topology: BondTopology::Either,
            reacting_center: 0,
            cip: None,
            custom_query: None,
        }
    }
    /// Make an atom at one end the first.
    pub(crate) fn turn_to_begin(&mut self, atom: Id) {
        if self.end == atom {
            std::mem::swap(&mut self.begin, &mut self.end);
        }
    }

    pub fn joins(&self, a: Id, b: Id) -> bool {
        (self.begin == a && self.end == b) || (self.begin == b && self.end == a)
    }
    pub fn other(&self, atom: Id) -> Id {
        if self.begin == atom { self.end } else { self.begin }
    }
    /// Whether it matters which end the bond begins at.
    pub fn has_direction(&self) -> bool {
        match self.kind {
            BondKind::Single => {
                matches!(self.stereo, BondStereo::Up | BondStereo::Down | BondStereo::Either)
            }
            BondKind::Dative => self.stereo == BondStereo::None,
            _ => false,
        }
    }
    pub fn is_query(&self) -> bool {
        self.custom_query.is_some()
            || matches!(
                self.kind,
                BondKind::Aromatic
                    | BondKind::SingleOrDouble
                    | BondKind::SingleOrAromatic
                    | BondKind::DoubleOrAromatic
                    | BondKind::Any
            )
            || (self.kind == BondKind::Single && self.stereo == BondStereo::Either)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AttachmentPoint {
    pub atom: Id,
    pub leaving: Option<Id>,
    pub id: Option<String>,
}

/// The shape of brackets that sit on the bonds they cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brackets {
    Square,
    Round,
    Curly,
}

impl Brackets {
    pub const ALL: [Self; 3] = [Self::Square, Self::Round, Self::Curly];

    /// The name in KET files, as Indigo has it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Square => "square",
            Self::Round => "parenthetic",
            Self::Curly => "curly",
        }
    }
}

/// S-group. Fields not used by a type stay at their default.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SGroup {
    pub kind: SGroupKind,
    pub atoms: Vec<Id>,
    pub mul: Option<u32>,
    pub subscript: String,
    /// `ht`, `hh` or `eu`.
    pub connectivity: String,
    pub subtype: Option<String>,
    pub name: String,
    pub expanded: Option<bool>,
    pub class: Option<String>,
    pub attachment_points: Vec<AttachmentPoint>,
    pub absolute: Option<bool>,
    pub attached: Option<bool>,
    pub context: Option<String>,
    pub field_name: String,
    pub field_value: String,
    /// Where a data S-group's text is placed, when it was moved by hand.
    pub label_pos: Option<Vec2>,
    /// Without a shape, brackets are a box around the atoms, as in Ketcher.
    pub brackets: Option<Brackets>,
}

impl SGroup {
    pub fn new(kind: SGroupKind, atoms: Vec<Id>) -> SGroup {
        SGroup {
            atoms,
            connectivity: "ht".into(),
            subscript: if kind == SGroupKind::Sru { "n".into() } else { String::new() },
            kind,
            ..SGroup::default()
        }
    }
    /// Collapsed superatoms draw as their name only.
    pub fn is_contracted(&self) -> bool {
        self.kind == SGroupKind::Superatom && self.expanded != Some(true)
    }
    /// Such a group shows numbered attachment points instead of brackets.
    pub fn is_unnamed_superatom(&self) -> bool {
        self.kind == SGroupKind::Superatom && self.name.is_empty() && self.class.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RGroup {
    /// Occurrence range such as `>0` or `1,3-5`.
    pub range: String,
    pub resth: bool,
    /// Number of the R-group required when this one is present, 0 for none.
    pub if_then: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arrow {
    pub mode: ArrowMode,
    pub pos: [Vec2; 2],
    pub height: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MultitailArrow {
    pub head: Vec2,
    pub spine: [Vec2; 2],
    pub tails: Vec<Vec2>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub mode: ShapeMode,
    pub pos: [Vec2; 2],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub subscript: bool,
    pub superscript: bool,
    pub size: Option<f64>,
    pub family: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Paragraph {
    pub runs: Vec<TextRun>,
    pub alignment: Option<String>,
    pub indent: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Text {
    /// Top left corner.
    pub pos: Vec2,
    pub size: Vec2,
    pub paragraphs: Vec<Paragraph>,
}

impl Text {
    pub fn plain(&self) -> String {
        let line = |p: &Paragraph| p.runs.iter().map(|r| r.text.as_str()).collect::<String>();
        self.paragraphs.iter().map(line).collect::<Vec<_>>().join("\n")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// MIME type.
    pub format: String,
    pub rect: Rect,
    /// Base64.
    pub data: String,
}

/// Something read from a KET file that this program does not edit (templates of
/// monomers, connections of molecules). It is written back unchanged.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Unknown {
    /// Root nodes, either inline or a `$ref` into `defs`.
    pub nodes: Vec<Value>,
    pub defs: Vec<(String, Value)>,
    pub templates: Vec<Value>,
    pub connections: Vec<Connection>,
    /// Other keys of `root`.
    pub root: Vec<(String, Value)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Connection {
    pub value: Value,
    /// Atom ids for the ends that point into a molecule, per endpoint.
    pub ends: [Vec<Id>; 2],
}

/// Per-molecule data that is carried along but not interpreted, tied to an atom.
#[derive(Debug, Clone, PartialEq)]
pub struct MoleculeNote {
    pub atom: Id,
    pub stereo_flag_position: Option<Value>,
    pub properties: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Struct {
    pub name: String,
    pub atoms: Pool<Atom>,
    pub bonds: Pool<Bond>,
    pub sgroups: Pool<SGroup>,
    pub rgroups: BTreeMap<u32, RGroup>,
    pub arrows: Pool<Arrow>,
    pub multitail_arrows: Pool<MultitailArrow>,
    pub pluses: Pool<Vec2>,
    pub shapes: Pool<Shape>,
    pub texts: Pool<Text>,
    pub images: Pool<Image>,
    pub monomers: Pool<Monomer>,
    /// Bonds of monomers.
    pub links: Pool<Link>,
    /// Atoms that haptic bonds hold on to together.
    pub attachment_groups: Pool<AttachmentGroup>,
    pub haptics: Pool<Haptic>,
    pub notes: Vec<MoleculeNote>,
    pub unknown: Arc<Unknown>,
    /// Colors behind atoms and bonds. As in Ketcher they are for looking at a
    /// drawing, and are neither copied nor saved.
    pub highlights: BTreeMap<Item, Color>,
}

impl Struct {
    /// Share whatever is equal with another version of the same drawing, so
    /// that keeping both takes little more memory than keeping one.
    pub fn share(&mut self, other: &Struct) {
        self.atoms.share(&other.atoms);
        self.bonds.share(&other.bonds);
        self.sgroups.share(&other.sgroups);
        self.texts.share(&other.texts);
        self.images.share(&other.images);
        self.monomers.share(&other.monomers);
        self.links.share(&other.links);
        if same(&self.unknown, &other.unknown) {
            self.unknown = other.unknown.clone();
        }
    }

    pub fn unknown_mut(&mut self) -> &mut Unknown {
        Arc::make_mut(&mut self.unknown)
    }

    pub fn is_empty(&self) -> bool {
        self.atoms.is_empty()
            && self.arrows.is_empty()
            && self.multitail_arrows.is_empty()
            && self.pluses.is_empty()
            && self.shapes.is_empty()
            && self.texts.is_empty()
            && self.images.is_empty()
            && self.monomers.is_empty()
            && self.unknown.nodes.is_empty()
    }

    pub fn is_reaction(&self) -> bool {
        !self.arrows.is_empty() || !self.multitail_arrows.is_empty() || !self.pluses.is_empty()
    }

    pub fn pos(&self, atom: Id) -> Vec2 {
        self.atoms.get(atom).map(|a| a.pos).unwrap_or_default()
    }

    pub fn bond_between(&self, a: Id, b: Id) -> Option<Id> {
        self.bonds.iter().find(|(_, bond)| bond.joins(a, b)).map(|(id, _)| id)
    }

    pub fn bonds_of(&self, atom: Id) -> Vec<Id> {
        self.bonds
            .iter()
            .filter(|(_, b)| b.begin == atom || b.end == atom)
            .map(|(id, _)| id)
            .collect()
    }

    /// The collapsed superatom that hides this atom, if any.
    pub fn contracted_group_of(&self, atom: Id) -> Option<Id> {
        self.sgroups
            .iter()
            .find(|(_, g)| g.is_contracted() && g.atoms.contains(&atom))
            .map(|(id, _)| id)
    }

    /// The atom that stands for a collapsed superatom: its first attachment point,
    /// otherwise its first atom.
    pub fn contracted_atom(&self, group: &SGroup) -> Option<Id> {
        let point = group.attachment_points.first().map(|p| p.atom);
        point
            .or(group.atoms.first().copied())
            .filter(|a| self.atoms.contains(*a))
            .or_else(|| group.atoms.iter().copied().find(|a| self.atoms.contains(*a)))
    }

    /// Where a collapsed superatom's label is drawn: the center of its atoms.
    pub fn contracted_pos(&self, group: &SGroup) -> Vec2 {
        let points: Vec<Vec2> =
            group.atoms.iter().filter_map(|a| self.atoms.get(*a)).map(|a| a.pos).collect();
        let sum = points.iter().fold(Vec2::default(), |s, p| s + *p);
        sum * (1.0 / points.len().max(1) as f64)
    }

    /// Where a data S-group's text goes when nobody placed it. `bracket` is the
    /// group's bracket box, when it is known with its labels.
    pub fn default_label_pos(&self, g: &SGroup, bracket: Option<Rect>) -> Vec2 {
        let Some(b) = self.atom_bounds(g.atoms.iter().copied()) else {
            return Vec2::default();
        };
        match g.context.as_deref() {
            Some("Atom") => b.min - v2(0.15, 0.15),
            Some("Bond") => b.center(),
            _ => bracket.unwrap_or(b.expand(0.35, 0.55)).max + v2(0.5, 0.5),
        }
    }

    /// Connected components, each in id order.
    pub fn components(&self) -> Vec<BTreeSet<Id>> {
        let mut adjacent: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
        for b in self.bonds.values() {
            adjacent.entry(b.begin).or_default().push(b.end);
            adjacent.entry(b.end).or_default().push(b.begin);
        }
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for start in self.atoms.ids() {
            if seen.contains(&start) {
                continue;
            }
            let mut part = BTreeSet::new();
            let mut stack = vec![start];
            while let Some(a) = stack.pop() {
                if seen.insert(a) {
                    part.insert(a);
                    stack.extend(adjacent.get(&a).into_iter().flatten());
                }
            }
            out.push(part);
        }
        out
    }

    pub fn component_of(&self, atom: Id) -> BTreeSet<Id> {
        self.components().into_iter().find(|c| c.contains(&atom)).unwrap_or_default()
    }

    pub fn atom_bounds(&self, atoms: impl IntoIterator<Item = Id>) -> Option<Rect> {
        Rect::of_points(atoms.into_iter().filter_map(|a| self.atoms.get(a)).map(|a| a.pos))
    }

    /// Bounds of everything placed on the canvas, in model units.
    pub fn bounds(&self) -> Option<Rect> {
        let mut points: Vec<Vec2> = self.atoms.values().map(|a| a.pos).collect();
        points.extend(self.arrows.values().flat_map(|a| a.pos));
        points.extend(self.pluses.values());
        points.extend(self.shapes.values().flat_map(|s| {
            if s.mode == ShapeMode::Ellipse {
                let r = s.pos[0].dist(s.pos[1]);
                [s.pos[0] - v2(r, r), s.pos[0] + v2(r, r)]
            } else {
                s.pos
            }
        }));
        points.extend(self.texts.values().flat_map(|t| [t.pos, t.pos + t.size]));
        points.extend(self.images.values().flat_map(|i| [i.rect.min, i.rect.max]));
        for m in self.multitail_arrows.values() {
            points.push(m.head);
            points.extend(m.spine);
            points.extend(&m.tails);
        }
        let r = v2(REACH, REACH);
        points.extend(self.monomers.values().flat_map(|m| [m.pos - r, m.pos + r]));
        Rect::of_points(points)
    }

    /// Move everything on the canvas.
    pub fn translate(&mut self, d: Vec2) {
        self.map_points(|p| p + d);
    }

    pub fn scale(&mut self, s: f64) {
        self.map_points(|p| p * s);
        for t in self.texts.values_mut() {
            t.size = t.size * s;
        }
    }

    fn map_points(&mut self, f: impl Fn(Vec2) -> Vec2) {
        self.atoms.values_mut().for_each(|a| a.pos = f(a.pos));
        self.sgroups.values_mut().for_each(|g| g.label_pos = g.label_pos.map(&f));
        self.arrows.values_mut().for_each(|a| a.pos = a.pos.map(&f));
        self.pluses.values_mut().for_each(|p| *p = f(*p));
        self.shapes.values_mut().for_each(|s| s.pos = s.pos.map(&f));
        self.texts.values_mut().for_each(|t| t.pos = f(t.pos));
        self.monomers.values_mut().for_each(|m| m.pos = f(m.pos));
        self.images.values_mut().for_each(|i| i.rect = Rect::new(f(i.rect.min), f(i.rect.max)));
        for m in self.multitail_arrows.values_mut() {
            m.head = f(m.head);
            m.spine = m.spine.map(&f);
            m.tails.iter_mut().for_each(|t| *t = f(*t));
        }
    }

    pub fn median_bond_length(&self) -> Option<f64> {
        let mut lengths: Vec<f64> =
            self.bonds.values().map(|b| self.pos(b.begin).dist(self.pos(b.end))).collect();
        lengths.sort_by(f64::total_cmp);
        let mid = lengths.len() / 2;
        match lengths.len() {
            0 => None,
            n if n % 2 == 1 => Some(lengths[mid]),
            _ => Some((lengths[mid - 1] + lengths[mid]) / 2.0),
        }
    }

    /// Scale so that the median bond has length 1, unless the factor makes no sense.
    pub fn rescale(&mut self) {
        if let Some(m) = self.median_bond_length() {
            let s = 1.0 / m;
            if m > 0.0 && s.is_finite() && (1e-3..=1e3).contains(&s) {
                self.scale(s);
            }
        }
    }

    /// Append another structure, returning the new id of each of its atoms.
    pub fn merge(&mut self, other: &Struct) -> BTreeMap<Id, Id> {
        let map: BTreeMap<Id, Id> =
            other.atoms.iter().map(|(id, a)| (id, self.atoms.add(a.clone()))).collect();
        let to = |id: &Id| map.get(id).copied();
        for b in other.bonds.values() {
            if let (Some(begin), Some(end)) = (to(&b.begin), to(&b.end)) {
                self.bonds.add(Bond { begin, end, ..b.clone() });
            }
        }
        for g in other.sgroups.values() {
            let mut g = g.clone();
            g.atoms = g.atoms.iter().filter_map(to).collect();
            g.attachment_points.retain(|p| map.contains_key(&p.atom));
            for p in &mut g.attachment_points {
                p.atom = map[&p.atom];
                p.leaving = p.leaving.and_then(|l| to(&l));
            }
            self.sgroups.add(g);
        }
        for (n, r) in &other.rgroups {
            self.rgroups.entry(*n).or_insert_with(|| r.clone());
        }
        for n in &other.notes {
            if let Some(atom) = to(&n.atom) {
                self.notes.push(MoleculeNote { atom, ..n.clone() });
            }
        }
        self.arrows.extend_from(&other.arrows);
        self.multitail_arrows.extend_from(&other.multitail_arrows);
        self.pluses.extend_from(&other.pluses);
        self.shapes.extend_from(&other.shapes);
        self.texts.extend_from(&other.texts);
        self.images.extend_from(&other.images);
        let monomers: BTreeMap<Id, Id> =
            other.monomers.iter().map(|(id, m)| (id, self.monomers.add(m.clone()))).collect();
        for l in other.links.values() {
            let end = |e: &LinkEnd| match e {
                LinkEnd::Monomer(id, p) => {
                    monomers.get(id).map(|id| LinkEnd::Monomer(*id, p.clone()))
                }
                LinkEnd::Atoms(a) => {
                    let new: Vec<Id> = a.iter().filter_map(to).collect();
                    (new.len() == a.len()).then_some(LinkEnd::Atoms(new))
                }
            };
            if let (Some(a), Some(b)) = (end(&l.ends[0]), end(&l.ends[1])) {
                self.links.add(Link { ends: [a, b], value: l.value.clone() });
            }
        }
        let mut groups = BTreeMap::new();
        for (id, g) in other.attachment_groups.iter() {
            let atoms: Vec<Id> = g.atoms.iter().filter_map(to).collect();
            if atoms.len() == g.atoms.len() {
                groups.insert(id, self.attachment_groups.add(AttachmentGroup { atoms }));
            }
        }
        for h in other.haptics.values() {
            let end = |e: HapticEnd| match e {
                HapticEnd::Atom(a) => to(&a).map(HapticEnd::Atom),
                HapticEnd::Group(g) => groups.get(&g).copied().map(HapticEnd::Group),
            };
            if let [Some(a), Some(b)] = h.ends.map(end) {
                self.haptics.add(Haptic { ends: [a, b] });
            }
        }
        let u = &other.unknown;
        self.unknown_mut().nodes.extend(u.nodes.iter().cloned());
        self.unknown_mut().root.extend(u.root.iter().cloned());
        for d in &u.defs {
            if !self.unknown.defs.iter().any(|e| e.0 == d.0) {
                self.unknown_mut().defs.push(d.clone());
            }
        }
        for t in &u.templates {
            if !self.unknown.templates.contains(t) {
                self.unknown_mut().templates.push(t.clone());
            }
        }
        for c in &u.connections {
            let ends = c.ends.clone().map(|e| e.iter().filter_map(to).collect());
            self.unknown_mut().connections.push(Connection { value: c.value.clone(), ends });
        }
        map
    }

    /// The given atoms with the bonds and S-groups that lie wholly among them.
    pub fn subset(&self, atoms: &BTreeSet<Id>) -> (Struct, BTreeMap<Id, Id>) {
        let part = Struct {
            atoms: self.atoms.filtered(|id| atoms.contains(&id)),
            bonds: {
                let mut bonds = self.bonds.clone();
                bonds.retain(|_, b| atoms.contains(&b.begin) && atoms.contains(&b.end));
                bonds
            },
            sgroups: {
                let mut groups = self.sgroups.clone();
                groups.retain(|_, g| {
                    !g.atoms.is_empty() && g.atoms.iter().all(|a| atoms.contains(a))
                });
                groups
            },
            notes: self.notes.clone(),
            attachment_groups: self.attachment_groups.clone(),
            haptics: self.haptics.clone(),
            ..Struct::default()
        };
        let mut out = Struct::default();
        let map = out.merge(&part);
        let used: BTreeSet<u32> = out.atoms.values().filter_map(|a| a.rgroup).collect();
        out.rgroups = self
            .rgroups
            .iter()
            .filter(|(n, _)| used.contains(n))
            .map(|(n, r)| (*n, r.clone()))
            .collect();
        (out, map)
    }
}

impl<T: Clone> Pool<T> {
    /// Add copies of another pool's items under new ids.
    pub fn extend_from(&mut self, other: &Pool<T>) {
        for item in other.values() {
            self.add(item.clone());
        }
    }

    fn filtered(&self, keep: impl Fn(Id) -> bool) -> Pool<T> {
        Pool {
            items: self
                .items
                .iter()
                .filter(|(id, _)| keep(**id))
                .map(|(id, v)| (*id, v.clone()))
                .collect(),
            next: self.next,
        }
    }
}
