//! The editor without its window: what every tool does with the pointer.
//! Positions are in bond lengths, as in the model.

use std::collections::BTreeSet;
use std::f64::consts::PI;
use std::rc::Rc;

use crate::arrange::Arrange;
use crate::edit::{End, History, Merge, REACH, Selection, Template};
use crate::font;
use crate::geom::{Rect, Vec2, dist_to_segment, in_polygon, snap_angle, v2};
use crate::haptic::{Haptic, HapticEnd, LENGTH, NOT_HAPTIC, ONLY_HAPTIC, Side};
use crate::label::Typed;
use crate::model::*;
use crate::monomers::{Joint, Kinds, REACH as REACH_OF_MONOMER};
use crate::repeat::{Bracket, Grip, NO_UNIT, OVERLAP};
use crate::scene::{Form, Item, Options, Scene};
use crate::shape::{Chain, NoShape};
use crate::topology::Topology;

/// Directions of new bonds, rings and chains snap to this step.
const SNAP: f64 = PI / 12.0;
/// Arrows this close to an axis lie on it.
const ARROW_SNAP: f64 = PI / 36.0;
/// How far the pointer moves before a press becomes a drag, in pixels.
const DRAG: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectMode {
    Rectangle,
    Lasso,
    /// Whole molecules at once.
    Structure,
}

#[derive(Debug, Clone)]
pub enum Tool {
    Hand,
    /// Dragging turns structures in space.
    Turn,
    Select(SelectMode),
    Erase,
    Atom(Box<Atom>),
    Bond {
        kind: BondKind,
        stereo: BondStereo,
    },
    Haptic,
    Chain,
    Charge(i32),
    Template(Rc<Template>),
    /// A functional group, salt or solvent. `lone` ones never attach.
    Group {
        template: Rc<Template>,
        lone: bool,
    },
    /// Groups of any kind, and brackets of this shape around the repeating unit
    /// between two bonds.
    SGroup(Brackets),
    RGroupLabel,
    RGroupFragment,
    AttachmentPoint,
    Plus,
    Arrow(ArrowMode),
    MultitailArrow,
    Map,
    Unmap,
    Shape(ShapeMode),
    Text,
    Image,
    Paste(Rc<Struct>),
    /// A piece of the monomer library.
    Monomer(Rc<Struct>),
    /// Bonds between monomers.
    Link {
        hydrogen: bool,
    },
}

/// Something only a dialog can finish.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    Atoms(Vec<Id>),
    Bonds(Vec<Id>),
    SGroup {
        id: Option<Id>,
        atoms: BTreeSet<Id>,
        /// The brackets that a new group is to have.
        shape: Option<Brackets>,
    },
    /// Choose the R-groups an atom stands for, or make such an atom.
    RGroupLabel {
        atom: Option<Id>,
        at: Vec2,
    },
    RGroupFragment(Id),
    RGroupLogic(u32),
    AttachmentPoints(Id),
    Text {
        id: Option<Id>,
        at: Vec2,
    },
    Image(Vec2),
    /// Choose the attachment points of a bond between two monomers.
    Joint(Id, Id),
    /// Something cannot be done, and why.
    Refuse(&'static str),
    /// The structure to change is part of an abbreviation, which would have to go.
    RemoveAbbreviation(Id),
    /// Deleting this breaks up an attachment group, which would have to go.
    Split(Selection),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Pointer {
    pub at: Vec2,
    pub shift: bool,
    /// Turns snapping off, and copies what is dragged.
    pub ctrl: bool,
    /// Selects whole molecules.
    pub alt: bool,
}

/// A point of an item that can be dragged to change its form.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Handle {
    ArrowEnd(Id, usize),
    ArrowHeight(Id),
    /// Which x and which y of a shape's two points.
    ShapeCorner(Id, usize, usize),
    ImageCorner(Id, usize),
    MultitailHead(Id),
    MultitailSpine(Id, usize),
    MultitailTails(Id),
    MultitailTail(Id, usize),
}

#[derive(Debug, Clone, PartialEq)]
enum Drag {
    /// Nothing yet, or nothing at all.
    Idle,
    Move,
    Marquee,
    Rotate {
        center: Vec2,
        from: f64,
    },
    Resize(Handle),
    /// These parts turn in space, from how they are there.
    Turn {
        parts: Vec<BTreeSet<Id>>,
        shape: Box<Struct>,
    },
    /// A bracket of a repeating unit goes along, without its atoms.
    Bracket(Grip),
    /// The tool's own drag.
    Tool,
}

struct Gesture {
    start: Vec2,
    /// The document before the gesture.
    base: Struct,
    item: Option<Item>,
    drag: Drag,
    moved: bool,
    path: Vec<Vec2>,
    /// The selection before a marquee with Shift.
    kept: Selection,
}

/// How an atom got its label. A typed one says all there is, and an element that
/// comes from a tool leaves the charge as it was.
#[derive(Debug, Clone)]
enum Label {
    Typed(Typed),
    Tool(Tool),
}

/// How the structure would look after a click.
#[derive(Debug, Clone)]
pub struct Preview {
    pub on: Item,
    pub doc: Struct,
    pub scene: Scene,
}

pub struct Editor {
    pub doc: Struct,
    pub selection: Selection,
    pub tool: Tool,
    pub options: Options,
    pub hover: Option<Item>,
    /// What letting go now would join.
    pub merge: Merge,
    /// Outline of the area being selected.
    pub marquee: Vec<Vec2>,
    /// Line drawn while mapping atoms.
    pub link: Option<[Vec2; 2]>,
    /// What is about to be pasted, where it would land.
    pub ghost: Option<Struct>,
    /// The structure with what is in hand on the atom or bond pointed at.
    pub preview: Option<Preview>,
    /// Angle or count of the drag in progress.
    pub info: String,
    pub rotation_step: f64,
    pub scene: Scene,
    pub topology: Topology,
    /// Grows with every change to the document.
    pub revision: u64,
    pub requests: Vec<Request>,
    history: History,
    gesture: Option<Gesture>,
    /// Why what is being drawn cannot stay.
    refused: Option<&'static str>,
    on_bracket: bool,
    /// The atom that arrow keys went to, until the pointer moves from here.
    stepped: Option<(Id, Vec2)>,
    at: Vec2,
    /// The label that an atom was given last, to be put on others.
    last_label: Option<Label>,
}

/// The least an atom has to lie in the direction of an arrow key: 0 is at a
/// right angle to it.
const AHEAD: f64 = 0.3;

/// How near the middle of an attachment group picks it up.
const REACH_OF_GROUP: f64 = 0.5;
/// How near the n of a repeating unit, which is a small one to hit.
const REACH_OF_TEXT: f64 = 0.25;
/// How near a bracket to take it along, where the bond it crosses can be
/// selected beside it.
const REACH_AT_BOND: f64 = 0.15;

impl Default for Editor {
    fn default() -> Self {
        Editor::new(Struct::default(), Options::default())
    }
}

/// The point at `a` or beyond in the pointer's direction, a bond length away.
fn bond_end(from: Vec2, p: &Pointer) -> Vec2 {
    let angle = (p.at - from).angle();
    from + Vec2::from_angle(if p.ctrl { angle } else { snap_angle(angle, SNAP) })
}

fn degrees(angle: f64) -> String {
    let d = angle.to_degrees().round() % 360.0;
    format!(
        "{}\u{ba}",
        if d > 180.0 {
            d - 360.0
        } else if d <= -180.0 {
            d + 360.0
        } else {
            d
        }
    )
}

fn arrow_end(from: Vec2, to: Vec2, free: bool) -> Vec2 {
    let v = to - from;
    let axis = snap_angle(v.angle(), PI / 2.0);
    let near = (v.angle() - axis).abs() <= ARROW_SNAP;
    if near && !free { from + Vec2::from_angle(axis) * v.len() } else { to }
}

impl Editor {
    pub fn new(doc: Struct, options: Options) -> Editor {
        let topology = Topology::new(&doc, options.valence_mode);
        let scene = Scene::with_topology(&doc, &topology, &options);
        Editor {
            doc,
            selection: Selection::new(),
            tool: Tool::Select(SelectMode::Rectangle),
            options,
            hover: None,
            on_bracket: false,
            stepped: None,
            at: Vec2::default(),
            last_label: None,
            merge: Merge::default(),
            marquee: Vec::new(),
            link: None,
            ghost: None,
            preview: None,
            info: String::new(),
            rotation_step: 15.0,
            scene,
            topology,
            revision: 0,
            requests: Vec::new(),
            history: History::default(),
            refused: None,
            gesture: None,
        }
    }

    /// Bring the scene up to date with the document and options.
    pub fn refresh(&mut self) {
        self.preview = None;
        self.topology = Topology::new(&self.doc, self.options.valence_mode);
        self.scene = Scene::with_topology(&self.doc, &self.topology, &self.options);
        self.revision += 1;
    }

    fn settle(&mut self) {
        let all = self.doc.select_all();
        let doc = &self.doc;
        self.selection.retain(|i| {
            all.contains(i)
                || matches!(i, Item::SGroup(g) | Item::SGroupData(g) if doc.sgroups.contains(*g))
        });
        self.hover = None;
        self.merge = Merge::default();
        self.refresh();
    }

    /// Remember what was before a change. Returns whether there was one.
    fn record(&mut self, before: Struct) -> bool {
        if before != self.doc {
            self.doc.join_ions();
        }
        self.history.record(before, &mut self.doc)
    }

    /// Change the document as one step of undo.
    pub fn edit<T>(&mut self, change: impl FnOnce(&mut Struct) -> T) -> T {
        self.cancel();
        let before = self.doc.clone();
        let out = change(&mut self.doc);
        if self.record(before) {
            self.settle();
        }
        out
    }

    /// What is turned in space: the molecule under the pointer, or what is
    /// selected, or everything.
    fn parts_in_space(&self, item: Option<Item>) -> Vec<BTreeSet<Id>> {
        let chosen = match item {
            Some(i) if !self.selection.contains(&i) => self.doc.atoms_of(&Selection::from([i])),
            _ => self.doc.atoms_of(&self.selection),
        };
        let mut parts = self.doc.components();
        parts.retain(|p| chosen.is_empty() || !p.is_disjoint(&chosen));
        parts
    }

    fn shape_up(
        &mut self,
        change: impl FnOnce(&mut Struct) -> Result<(), NoShape>,
    ) -> Result<(), NoShape> {
        let mut new = self.doc.clone();
        change(&mut new)?;
        if new != self.doc {
            self.edit(|s| *s = new);
        }
        Ok(())
    }

    /// Give what is selected, or everything, a shape in space.
    pub fn optimize_3d(&mut self) -> Result<(), NoShape> {
        let parts = self.parts_in_space(None);
        self.shape_up(|s| s.optimize_3d(&parts))
    }

    /// Draw the sugars that are selected, or all, as Haworth projections.
    pub fn haworth(&mut self) -> Result<(), NoShape> {
        let parts = self.parts_in_space(None);
        self.shape_up(|s| s.haworth(&parts))
    }

    /// Make projections among what is selected, or all, tidy again. Returns the
    /// other atoms, which are still to be cleaned up.
    pub fn tidy_projections(&mut self) -> BTreeSet<Id> {
        let parts = self.parts_in_space(None);
        let chosen = self.doc.atoms_of(&self.selection);
        let mut done = BTreeSet::new();
        let tidied = self.shape_up(|s| {
            done = s.tidy_projections(&parts);
            Ok(())
        });
        debug_assert!(tidied.is_ok());
        let is_left = |a: &Id| !done.contains(a) && (chosen.is_empty() || chosen.contains(a));
        self.doc.atoms.ids().filter(is_left).collect()
    }

    /// Draw the sugars that are selected, or all, as open chains.
    pub fn open_chain(&mut self, how: Chain) -> Result<(), NoShape> {
        let parts = self.parts_in_space(None);
        self.shape_up(|s| s.open_chain(&parts, how))
    }

    /// Start over with another document, which cannot be undone.
    pub fn open(&mut self, doc: Struct) {
        self.gesture = None;
        self.doc = doc;
        self.selection.clear();
        self.history.clear();
        self.settle();
    }

    pub fn undo(&mut self) {
        self.cancel();
        if self.history.undo(&mut self.doc) {
            self.settle();
        }
    }
    pub fn redo(&mut self) {
        self.cancel();
        if self.history.redo(&mut self.doc) {
            self.settle();
        }
    }
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Drop a gesture in progress and what it did.
    pub fn cancel(&mut self) {
        self.preview = None;
        if let Some(g) = self.gesture.take() {
            self.doc = g.base;
            self.settle();
        }
        self.marquee.clear();
        self.link = None;
        self.info.clear();
        self.refused = None;
        self.merge = Merge::default();
    }

    pub fn is_dragging(&self) -> bool {
        self.gesture.as_ref().is_some_and(|g| g.moved)
    }

    pub fn delete_selection(&mut self) {
        if self.may_delete(&self.selection.clone()) {
            let sel = std::mem::take(&mut self.selection);
            self.edit(|s| s.delete(&sel));
        }
    }

    /// Whether this can be deleted right away. If it breaks up an attachment
    /// group, that is asked first.
    pub fn may_delete(&mut self, sel: &Selection) -> bool {
        let whole = self.doc.groups_split(sel).is_empty();
        if !whole {
            self.requests.push(Request::Split(sel.clone()));
        }
        whole
    }

    fn group_of(&self, haptic: Id) -> Option<Id> {
        self.doc.haptics.get(haptic)?.group()
    }

    /// The attachment group meant by pointing at the near half of its bond.
    pub fn group_at(&self, item: Item, p: Vec2) -> Item {
        let Item::Haptic(id) = item else { return item };
        let near = self.doc.haptics.get(id).and_then(|h| {
            let other = HapticEnd::Atom(h.atoms().next()?);
            let (g, group) = (h.group()?, self.doc.group_center(h.group()?)?);
            (p.dist(group) <= p.dist(self.doc.haptic_pos(other)?)).then_some(g)
        });
        near.map_or(item, Item::AttachmentGroup)
    }

    pub fn paste(&mut self, other: &Struct) {
        self.selection = self.edit(|s| s.paste(other));
    }

    /// The named abbreviation an atom is inside of, if any.
    pub fn abbreviation_of(&self, atom: Id) -> Option<Id> {
        let named = |g: &SGroup| g.kind == SGroupKind::Superatom && !g.is_unnamed_superatom();
        let mut groups = self.doc.sgroups.iter();
        groups.find(|(_, g)| named(g) && g.atoms.contains(&atom)).map(|(id, _)| id)
    }

    // ---- choosing tools ----

    /// Pick up a tool. With a selection, atoms, bonds, charges and the like
    /// are applied to that instead, and the tool in hand stays.
    pub fn choose(&mut self, tool: Tool) {
        self.cancel();
        let atoms: Vec<Id> = self
            .selection
            .iter()
            .filter_map(|i| if let Item::Atom(a) = i { Some(*a) } else { None })
            .collect();
        let bonds: Vec<Id> = self
            .selection
            .iter()
            .filter_map(|i| if let Item::Bond(b) = i { Some(*b) } else { None })
            .collect();
        let haptics: Vec<Id> = self
            .selection
            .iter()
            .filter_map(|i| if let Item::Haptic(h) = i { Some(*h) } else { None })
            .collect();
        match &tool {
            Tool::Erase if !self.selection.is_empty() => return self.delete_selection(),
            Tool::Atom(_) | Tool::Charge(_) if !atoms.is_empty() => {
                if let Some(g) = atoms.iter().find_map(|a| self.abbreviation_of(*a)) {
                    return self.requests.push(Request::RemoveAbbreviation(g));
                }
                self.edit(|s| {
                    for a in atoms {
                        apply_to_atom(s, &tool, a);
                    }
                });
                self.remember_label(&tool);
                return self.selection.clear();
            }
            Tool::Bond { .. } | Tool::Haptic
                if haptics.iter().any(|h| self.group_of(*h).is_some()) =>
            {
                return;
            }
            Tool::Haptic if !(bonds.is_empty() && haptics.is_empty()) => {
                let ends = |b: &Id| {
                    let b = self.doc.bonds.get(*b)?;
                    Some([HapticEnd::Atom(b.begin), HapticEnd::Atom(b.end)])
                };
                let ends: Vec<_> = bonds.iter().filter_map(ends).collect();
                if !ends.iter().all(|e| self.doc.can_be_haptic(*e)) {
                    return self.requests.push(Request::Refuse(NOT_HAPTIC));
                }
                self.edit(|s| ends.iter().for_each(|e| _ = s.add_haptic(*e)));
                return self.selection.clear();
            }
            Tool::Bond { kind, stereo } if !haptics.is_empty() => {
                let like = Bond::new(0, 0, *kind, *stereo);
                self.edit(|s| {
                    for h in &haptics {
                        let atoms = s.haptics.get(*h).map(|h| h.atoms().collect::<Vec<_>>());
                        if let Some(&[a, b]) = atoms.as_deref() {
                            s.add_bond(End::Atom(a), End::Atom(b), &like);
                        }
                    }
                    for b in &bonds {
                        if let Some(b) = s.bonds.get_mut(*b) {
                            (b.kind, b.stereo) = (like.kind, like.stereo);
                        }
                    }
                });
                return self.selection.clear();
            }
            Tool::Bond { kind, stereo } if !bonds.is_empty() => {
                let like = Bond::new(0, 0, *kind, *stereo);
                self.edit(|s| {
                    for b in &bonds {
                        if let Some(b) = s.bonds.get_mut(*b) {
                            (b.kind, b.stereo) = (like.kind, like.stereo);
                        }
                    }
                    let ends = |b: &Id| s.bonds.get(*b).map(|b| b.begin);
                    let touched: Vec<Id> = bonds.iter().filter_map(ends).collect();
                    s.update_stereo(&touched);
                });
                return self.selection.clear();
            }
            Tool::SGroup(shape) if self.selected_unit().is_some() => {
                let atoms = self.selected_unit().unwrap_or_default();
                if self.doc.sgroup_overlaps(&atoms, &SGroupKind::Sru) {
                    return self.requests.push(Request::Refuse(OVERLAP));
                }
                self.edit(|s| s.add_unit(&atoms, *shape));
                return self.selection.clear();
            }
            Tool::SGroup(shape) if self.has_selection_for_group() => {
                let atoms = self.doc.atoms_of(&self.selection);
                return self.requests.push(Request::SGroup {
                    id: None,
                    atoms,
                    shape: Some(*shape),
                });
            }
            Tool::RGroupFragment if !atoms.is_empty() => {
                return self.requests.push(Request::RGroupFragment(atoms[0]));
            }
            Tool::Hand | Tool::Turn | Tool::Select(_) => {}
            _ => self.selection.clear(),
        }
        self.hover = None;
        self.preview = None;
        self.ghost = None;
        self.tool = tool;
    }

    /// The repeating unit between two bonds, if they are all that is selected.
    fn selected_unit(&self) -> Option<BTreeSet<Id>> {
        let mut items = self.selection.iter();
        match [items.next(), items.next(), items.next()] {
            [Some(Item::Bond(a)), Some(Item::Bond(b)), None] => self.doc.unit_between(*a, *b),
            _ => None,
        }
    }

    /// Whether what is selected is to become a group. The first bond of a unit
    /// waits for the second, so it is not.
    pub fn has_selection_for_group(&self) -> bool {
        let is_first = matches!(self.tool, Tool::SGroup(_))
            && self.selection.len() == 1
            && matches!(self.selection.first(), Some(Item::Bond(_)));
        !is_first && !self.doc.atoms_of(&self.selection).is_empty()
    }

    /// Use a tool on what is under the pointer without picking it up, as the
    /// keyboard shortcuts do. Returns whether there was something to use it on.
    pub fn use_on_hover(&mut self, tool: &Tool) -> bool {
        let Some(item) = self.hover else { return false };
        match (tool, item) {
            (Tool::Atom(_) | Tool::Charge(_), Item::Atom(a)) => {
                if let Some(g) = self.abbreviation_of(a) {
                    self.requests.push(Request::RemoveAbbreviation(g));
                } else {
                    self.edit(|s| apply_to_atom(s, tool, a));
                    self.remember_label(tool);
                }
            }
            (Tool::Template(t), Item::Atom(a)) => {
                // A ring hangs on the atom, where a click makes the atom part of it.
                if let Some(g) = self.abbreviation_of(a) {
                    self.requests.push(Request::RemoveAbbreviation(g));
                } else {
                    self.edit(|s| s.stamp_on_atom(t, a, None, true));
                }
            }
            (Tool::Bond { .. } | Tool::Template(_), Item::Atom(_) | Item::Bond(_)) => {
                self.edit_with_tool(tool, item);
            }
            (Tool::Erase, item) => {
                let sel = Selection::from([item]);
                if self.may_delete(&sel) {
                    self.edit(|s| s.delete(&sel));
                }
            }
            _ => return false,
        }
        true
    }

    /// Two methyl groups on the atom under the pointer.
    pub fn grow_dimethyl(&mut self) {
        let Some(Item::Atom(a)) = self.hover else { return };
        if let Some(g) = self.abbreviation_of(a) {
            self.requests.push(Request::RemoveAbbreviation(g));
        } else {
            self.edit(|s| s.add_two_methyls(a));
        }
    }

    /// The atom, or collapsed group, whose label can be typed anew.
    pub fn labelled_item(&mut self) -> Option<Item> {
        match self.hover? {
            Item::Atom(a) => match self.abbreviation_of(a) {
                None => Some(Item::Atom(a)),
                Some(g) => {
                    self.requests.push(Request::RemoveAbbreviation(g));
                    None
                }
            },
            Item::SGroup(g) => {
                let g =
                    self.doc.sgroups.get(g).and_then(|s| self.doc.contracted_atom(s)).map(|_| g);
                g.map(Item::SGroup)
            }
            _ => None,
        }
    }

    /// Put a typed label on an atom or in place of a collapsed group.
    pub fn set_typed(&mut self, item: Item, typed: Typed) {
        self.last_label = Some(Label::Typed(typed.clone()));
        match (typed, item) {
            (Typed::Group(template), _) => {
                self.edit_with_tool(&Tool::Group { template, lone: false }, item);
            }
            (Typed::Atom(like), Item::Atom(a)) if !self.doc.label_fits_haptics(a, &like.label) => {}
            (Typed::Atom(like), Item::Atom(a)) => self.edit(|s| {
                s.set_label(a, &like);
                if let Some(a) = s.atoms.get_mut(a) {
                    (a.charge, a.isotope, a.radical) = (like.charge, like.isotope, like.radical);
                }
                s.update_stereo(&[a]);
            }),
            (Typed::Atom(like), _) => self.edit_with_tool(&Tool::Atom(like), item),
        }
    }

    /// Keep what a tool has just put on an atom, to be repeated.
    fn remember_label(&mut self, tool: &Tool) {
        if let Tool::Atom(_) | Tool::Group { .. } = tool {
            self.last_label = Some(Label::Tool(tool.clone()));
        }
    }

    /// Put the last label on what is under the pointer, whether it was typed or
    /// came from a key or a tool. Returns whether there is one yet.
    pub fn repeat_label(&mut self) -> bool {
        let Some(label) = self.last_label.clone() else { return false };
        if let Some(item) = self.labelled_item() {
            match label {
                Label::Typed(typed) => self.set_typed(item, typed),
                Label::Tool(tool) => self.edit_with_tool(&tool, item),
            }
        }
        true
    }

    /// Put the selected molecules in line.
    pub fn arrange(&mut self, how: Arrange) {
        let sel = self.selection.clone();
        self.edit(|s| s.arrange(&sel, how));
    }

    fn edit_with_tool(&mut self, tool: &Tool, item: Item) {
        let before = std::mem::replace(&mut self.tool, tool.clone());
        let base = self.doc.clone();
        self.click(&Pointer::default(), Some(item));
        if self.record(base) {
            self.settle();
        }
        self.tool = before;
    }

    // ---- finding things ----

    /// The closest item at a point, of the kinds wanted.
    pub fn pick(&self, p: Vec2, wanted: &dyn Fn(Item) -> bool) -> Option<Item> {
        self.nearest(p, wanted).map(|found| found.1)
    }

    fn nearest(&self, p: Vec2, wanted: &dyn Fn(Item) -> bool) -> Option<(f64, Item)> {
        let (s, scale) = (&self.doc, self.options.scale);
        // In the sequence layout only the letters are there to be picked.
        if self.options.sequence && !s.monomers.is_empty() {
            let inside = |r: &Rect| r.scale(1.0 / scale).contains(p);
            let found = self.scene.letters.iter().find(|(_, r)| inside(r));
            return found.map(|(id, _)| (0.0, Item::Monomer(*id))).filter(|f| wanted(f.1));
        }
        let mut best: Option<(f64, Item)> = None;
        let mut offer = |d: f64, limit: f64, item: Item| {
            if d < limit && best.is_none_or(|b| d < b.0) {
                best = Some((d, item));
            }
        };
        if wanted(Item::SGroupData(0)) {
            let inside = |r: &Rect| r.scale(1.0 / scale).contains(p);
            if let Some((id, _)) = self.scene.data.iter().find(|(_, r)| inside(r)) {
                return Some((0.0, Item::SGroupData(*id)));
            }
        }
        if wanted(Item::AttachmentGroup(0)) {
            for id in s.attachment_groups.ids() {
                if let Some(c) = s.group_center(id) {
                    offer(c.dist(p), REACH_OF_GROUP, Item::AttachmentGroup(id));
                }
            }
        }
        if wanted(Item::Haptic(0)) {
            let half_width = 0.5 * self.options.font_size / scale;
            for (id, h) in s.haptics.iter() {
                let [Some(a), Some(z)] = h.ends.map(|e| s.haptic_pos(e)) else { continue };
                let within = (p - a).dot(z - a) > 0.0 && (p - z).dot(a - z) > 0.0;
                if within && dist_to_segment(p, a, z) < half_width {
                    offer(p.dist(a.lerp(z, 0.5)), f64::INFINITY, Item::Haptic(id));
                }
            }
        }
        if wanted(Item::Atom(0)) {
            for (id, a) in s.atoms.iter() {
                if a.pos.dist(p) < REACH && s.contracted_group_of(id).is_none() {
                    offer(a.pos.dist(p), REACH, Item::Atom(id));
                }
            }
        }
        if wanted(Item::Bond(0)) {
            let half_width = 0.5 * self.options.font_size / scale;
            for (id, b) in s.bonds.iter() {
                let (a, z) = (self.drawn_pos(b.begin), self.drawn_pos(b.end));
                let within = (p - a).dot(z - a) > 0.0 && (p - z).dot(a - z) > 0.0;
                if within && dist_to_segment(p, a, z) < half_width {
                    offer(p.dist(a.lerp(z, 0.5)), f64::INFINITY, Item::Bond(id));
                }
            }
        }
        if wanted(Item::SGroup(0)) {
            for (id, g) in s.sgroups.iter() {
                if g.is_contracted() {
                    let c = s.contracted_pos(g);
                    let label = s.contracted_atom(g).and_then(|a| self.scene.labels.get(&a));
                    let (x, w) = label.map_or((c.x, 0.0), |r| (r.center().x / scale, r.width()));
                    let r = Rect::centered(v2(x, c.y), w / scale + 0.2, 0.6);
                    if r.contains(p) {
                        offer(p.dist(c).min(REACH / 2.0), REACH, Item::SGroup(id));
                    }
                } else if let Some(pair) = s.brackets_of(g) {
                    for b in pair {
                        let [a, z] = b.ends();
                        // Their middle is for the bond.
                        if b.at.dist(p) > 0.25 {
                            offer(dist_to_segment(p, a, z), 0.2, Item::SGroup(id));
                        }
                    }
                    offer(self.dist_to_text(id, p), REACH_OF_TEXT, Item::SGroup(id));
                } else if self.is_on_subscript(id, p) {
                    offer(self.dist_to_text(id, p), REACH_OF_TEXT, Item::SGroup(id));
                } else if let Some(r) = self.scene.brackets.get(&id) {
                    let r = r.scale(1.0 / scale);
                    if p.y > r.min.y && p.y < r.max.y {
                        let d = (p.x - r.min.x).abs().min((p.x - r.max.x).abs());
                        offer(d, 0.2, Item::SGroup(id));
                    }
                }
            }
        }
        if wanted(Item::Arrow(0)) {
            for (id, a) in s.arrows.iter() {
                let top = curve_top(a);
                let d = dist_to_segment(p, a.pos[0], a.pos[1]).min(top.map_or(9.0, |t| t.dist(p)));
                offer(d, 0.3, Item::Arrow(id));
            }
        }
        if wanted(Item::Multitail(0)) {
            for (id, m) in s.multitail_arrows.iter() {
                let at = |y: f64| v2(m.spine[0].x, y);
                let mut d = dist_to_segment(p, m.spine[0], m.spine[1]);
                d = d.min(dist_to_segment(p, at(m.head.y), m.head));
                for t in &m.tails {
                    d = d.min(dist_to_segment(p, *t, at(t.y)));
                }
                offer(d, 0.3, Item::Multitail(id));
            }
        }
        if wanted(Item::Plus(0)) {
            for (id, c) in s.pluses.iter() {
                offer((p.x - c.x).abs().max((p.y - c.y).abs()), 0.3, Item::Plus(id));
            }
        }
        if wanted(Item::Shape(0)) {
            for (id, x) in s.shapes.iter() {
                offer(dist_to_shape(p, x), 0.3, Item::Shape(id));
            }
        }
        if wanted(Item::Text(0)) {
            for (id, t) in s.texts.iter() {
                let r = Rect::new(t.pos, t.pos + t.size);
                let near = v2(p.x.clamp(r.min.x, r.max.x), p.y.clamp(r.min.y, r.max.y));
                offer(near.dist(p), REACH, Item::Text(id));
            }
        }
        if wanted(Item::RGroup(0)) {
            for m in &self.scene.marks {
                if let (Item::RGroup(n), Form::Text { pos, text, size, style, .. }) =
                    (m.item, &m.form)
                {
                    let w = font::width(text, *size, *style);
                    let r = Rect::new(*pos + v2(0.0, -size), *pos + v2(w, size * 0.3));
                    if r.scale(1.0 / scale).contains(p) {
                        offer(0.0, REACH, Item::RGroup(n));
                    }
                }
            }
        }
        if wanted(Item::Monomer(0)) {
            let expanded: BTreeSet<Id> = s.monomers.ids().filter(|id| s.is_expanded(*id)).collect();
            // One shown as atoms is picked up anywhere on those atoms.
            if !expanded.is_empty() {
                for mark in &self.scene.marks {
                    let Item::Monomer(id) = mark.item else { continue };
                    let Some(r) = mark.form.bounds().filter(|_| expanded.contains(&id)) else {
                        continue;
                    };
                    if r.scale(1.0 / scale).expand(0.1, 0.1).contains(p) {
                        offer(0.05, REACH, Item::Monomer(id));
                    }
                }
            }
            for (id, m) in s.monomers.iter().filter(|(id, _)| !expanded.contains(id)) {
                let d = m.pos.dist(p);
                if d < REACH_OF_MONOMER {
                    // They are large, and cover what is under them.
                    offer(0.1 * d, REACH, Item::Monomer(id));
                }
            }
        }
        if wanted(Item::Link(0)) {
            for (id, route) in &self.scene.routes {
                for w in route.way.windows(2) {
                    offer(dist_to_segment(p, w[0], w[1]), 0.15, Item::Link(*id));
                }
            }
        }
        if best.is_none() && wanted(Item::Image(0)) {
            for (id, m) in s.images.iter() {
                if m.rect.expand(0.1, 0.1).contains(p) {
                    best = Some((0.0, Item::Image(id)));
                }
            }
        }
        best
    }

    /// Bond two monomers, or ask for what is needed to do so.
    fn join(&mut self, a: Id, b: Id, hydrogen: bool) {
        match self.doc.joint(a, b, hydrogen) {
            Joint::Points(p, q) => {
                self.doc.add_link((a, &p), (b, &q), hydrogen);
            }
            Joint::Unclear => self.requests.push(Request::Joint(a, b)),
            Joint::Impossible(why) => self.requests.push(Request::Refuse(why)),
        }
    }

    /// Where a bond to this atom is drawn to.
    fn drawn_pos(&self, atom: Id) -> Vec2 {
        let group = self.doc.contracted_group_of(atom).and_then(|g| self.doc.sgroups.get(g));
        group.map_or_else(|| self.doc.pos(atom), |g| self.doc.contracted_pos(g))
    }

    /// Handles of an item, where they are.
    pub fn handles(&self, item: Item) -> Vec<(Handle, Vec2)> {
        let s = &self.doc;
        match item {
            Item::Arrow(i) => s.arrows.get(i).map_or(Vec::new(), |a| {
                let mut out =
                    vec![(Handle::ArrowEnd(i, 0), a.pos[0]), (Handle::ArrowEnd(i, 1), a.pos[1])];
                out.extend(curve_top(a).map(|t| (Handle::ArrowHeight(i), t)));
                out
            }),
            Item::Shape(i) => s.shapes.get(i).map_or(Vec::new(), |x| {
                let corner =
                    |a: usize, b: usize| (Handle::ShapeCorner(i, a, b), v2(x.pos[a].x, x.pos[b].y));
                match x.mode {
                    ShapeMode::Line => vec![corner(0, 0), corner(1, 1)],
                    _ => vec![corner(0, 0), corner(1, 1), corner(0, 1), corner(1, 0)],
                }
            }),
            Item::Image(i) => s.images.get(i).map_or(Vec::new(), |m| {
                let corners = m.rect.corners().into_iter().enumerate();
                corners.map(|(n, c)| (Handle::ImageCorner(i, n), c)).collect()
            }),
            Item::Multitail(i) => s.multitail_arrows.get(i).map_or(Vec::new(), |m| {
                let mut out = vec![
                    (Handle::MultitailHead(i), m.head),
                    (Handle::MultitailSpine(i, 0), m.spine[0]),
                    (Handle::MultitailSpine(i, 1), m.spine[1]),
                ];
                for (n, t) in m.tails.iter().enumerate() {
                    let outer = t.y == m.spine[0].y || t.y == m.spine[1].y;
                    let kind =
                        if outer { Handle::MultitailTails(i) } else { Handle::MultitailTail(i, n) };
                    out.push((kind, *t));
                }
                out
            }),
            _ => Vec::new(),
        }
    }

    /// Center and grip of the rotation handle, when there is something to turn.
    pub fn rotation_handle(&self) -> Option<(Vec2, Vec2)> {
        let sel = &self.selection;
        if !matches!(self.tool, Tool::Select(_)) || sel.is_empty() {
            return None;
        }
        let turns = |i: &Item| !matches!(i, Item::Image(_) | Item::Multitail(_));
        let atoms = self.doc.atoms_of(sel);
        let others = sel
            .iter()
            .any(|i| matches!(i, Item::Arrow(_) | Item::Shape(_) | Item::Text(_) | Item::Plus(_)));
        if !sel.iter().all(turns) || (atoms.len() < 2 && !others) {
            return None;
        }
        let r = self.selection_box()?;
        Some((self.turning_point(sel)?, v2(r.center().x, r.min.y - 1.2)))
    }

    /// Bounds of what is selected, with the labels of its atoms.
    pub fn selection_box(&self) -> Option<Rect> {
        let mut out = self.doc.selection_bounds(&self.selection)?;
        for id in self.doc.atoms_of(&self.selection) {
            if let Some(b) = self.scene.labels.get(&id) {
                out = out.union(b.scale(1.0 / self.options.scale));
            }
        }
        Some(out)
    }

    /// A selection hanging on the rest by one atom turns around that atom,
    /// anything else around its middle.
    pub fn turning_point(&self, sel: &Selection) -> Option<Vec2> {
        let atoms = self.doc.atoms_of(sel);
        let links: Vec<(Id, &Bond)> = self
            .doc
            .bonds
            .iter()
            .filter(|(_, b)| atoms.contains(&b.begin) != atoms.contains(&b.end))
            .collect();
        let mut inner: Vec<Id> = links
            .iter()
            .map(|(id, b)| {
                // A selected bond brings its far atom along as the center.
                let outside = sel.contains(&Item::Bond(*id));
                if atoms.contains(&b.begin) != outside { b.begin } else { b.end }
            })
            .collect();
        inner.dedup();
        match inner[..] {
            [a] => Some(self.doc.pos(a)),
            _ => self.doc.selection_bounds(sel).map(Rect::center),
        }
    }

    fn wants(&self, item: Item) -> bool {
        use Item::*;
        match &self.tool {
            Tool::Hand | Tool::Image | Tool::Paste(_) | Tool::Monomer(_) => false,
            Tool::Link { .. } => matches!(item, Monomer(_) | Link(_)),
            Tool::Select(_) | Tool::Erase => item != Decoration,
            Tool::Atom(_) | Tool::Template(_) if matches!(item, SGroup(_)) => true,
            Tool::Turn => matches!(item, Atom(_) | Bond(_)),
            Tool::Atom(_) | Tool::Charge(_) | Tool::RGroupLabel => matches!(item, Atom(_)),
            Tool::AttachmentPoint | Tool::Map | Tool::Unmap => matches!(item, Atom(_)),
            Tool::Bond { .. } | Tool::Haptic => {
                matches!(item, Atom(_) | Bond(_) | SGroup(_) | AttachmentGroup(_) | Haptic(_))
            }
            Tool::Template(_) | Tool::Chain => matches!(item, Atom(_) | Bond(_)),
            Tool::Group { .. } => matches!(item, Atom(_) | SGroup(_)),
            Tool::RGroupFragment => matches!(item, Atom(_) | Bond(_) | RGroup(_)),
            Tool::SGroup(_) => matches!(item, Atom(_) | Bond(_) | SGroup(_) | SGroupData(_)),
            Tool::Plus => matches!(item, Plus(_)),
            Tool::Arrow(_) | Tool::MultitailArrow => matches!(item, Arrow(_) | Multitail(_)),
            Tool::Shape(_) => matches!(item, Shape(_)),
            Tool::Text => matches!(item, Text(_)),
        }
    }

    /// Collapsed groups count for tools that attach things, brackets do not.
    fn find(&self, p: Vec2) -> Option<Item> {
        let found = self.pick(p, &|i| self.wants(i));
        let attaches = matches!(
            self.tool,
            Tool::Atom(_)
                | Tool::Bond { .. }
                | Tool::Haptic
                | Tool::Template(_)
                | Tool::Group { .. }
        );
        found.filter(|i| match i {
            Item::SGroup(g) if attaches => {
                self.doc.sgroups.get(*g).is_some_and(SGroup::is_contracted)
            }
            _ => true,
        })
    }

    /// The end of a haptic bond something can be.
    fn end_at(&self, item: Option<Item>) -> Option<HapticEnd> {
        match item {
            Some(Item::AttachmentGroup(g)) => Some(HapticEnd::Group(g)),
            _ => self.atom_of(item).map(HapticEnd::Atom),
        }
    }

    /// The atom to attach to: an atom itself, or a collapsed group's.
    fn atom_of(&self, item: Option<Item>) -> Option<Id> {
        match item? {
            Item::Atom(a) => Some(a),
            Item::SGroup(g) => self.doc.contracted_atom(self.doc.sgroups.get(g)?),
            _ => None,
        }
    }

    /// A bracket that a drag from here takes along, if nothing else is closer.
    fn grip(&self, p: &Pointer) -> Option<Grip> {
        let takes = matches!(self.tool, Tool::Select(_) | Tool::SGroup(_));
        if !takes || p.shift || p.ctrl || p.alt || self.options.sequence {
            return None;
        }
        let selects = matches!(self.tool, Tool::Select(_));
        let at_bond = if selects { REACH_AT_BOND } else { crate::repeat::REACH };
        let (away, grip) = self.doc.grip(p.at, at_bond)?;
        let other =
            self.nearest(p.at, &|i| self.wants(i) && !matches!(i, Item::Bond(_) | Item::SGroup(_)));
        other.is_none_or(|(d, _)| away < d).then_some(grip)
    }

    /// Whether the pointer is on a bracket that can be dragged.
    pub fn is_on_bracket(&self) -> bool {
        self.on_bracket
    }

    // ---- the pointer ----

    /// Move without a button down.
    pub fn hover(&mut self, p: &Pointer) {
        self.at = p.at;
        self.hover = self.find(p.at);
        if self.hover.is_none()
            && let Tool::Arrow(mode) = &self.tool
            && mode.is_arc()
        {
            self.hover = self.doc.holder_at(p.at);
        }
        if matches!(self.tool, Tool::Select(_)) {
            self.hover = self.hover.map(|i| self.group_at(i, p.at));
        }
        let grip = self.grip(p);
        self.on_bracket = grip.is_some();
        if let Some(grip) = grip {
            self.hover = Some(Item::SGroup(grip.group));
        }
        if self.preview.as_ref().is_some_and(|v| self.target() != Some(v.on)) {
            self.preview = None;
        }
        self.ghost = match &self.tool {
            Tool::Template(t) | Tool::Group { template: t, .. } if self.preview.is_none() => {
                let mut s = Struct::default();
                s.stamp(t, p.at, 0.0);
                Some(s)
            }
            Tool::Monomer(s) => {
                let mut s = (**s).clone();
                s.translate(p.at);
                Some(s)
            }
            Tool::Paste(s) => s.bounds().map(|r| {
                let mut s = (**s).clone();
                s.translate(p.at - r.center());
                s
            }),
            _ => None,
        };
        self.merge = Merge::default();
        self.keep_step(p.at);
    }

    /// What the arrow keys went to stays while the pointer rests.
    fn keep_step(&mut self, at: Vec2) {
        self.stepped =
            self.stepped.filter(|(a, p)| p.dist(at) < 1e-6 && self.doc.atoms.contains(*a));
        if let Some((atom, _)) = self.stepped {
            self.hover = Some(Item::Atom(atom));
            self.on_bracket = false;
        }
    }

    pub fn leave(&mut self) {
        self.preview = None;
        self.hover = None;
        self.on_bracket = false;
        self.ghost = None;
        self.keep_step(self.at);
    }

    /// Go from the atom or bond under the pointer to the next atom that way.
    /// Returns whether there is one.
    pub fn step(&mut self, toward: Vec2) -> bool {
        let doc = &self.doc;
        let (from, near) = match self.hover {
            Some(Item::Atom(a)) => {
                let bonds = doc.bonds_of(a).into_iter().filter_map(|b| doc.bonds.get(b));
                (doc.pos(a), bonds.map(|b| b.other(a)).collect())
            }
            Some(Item::Bond(b)) => match doc.bonds.get(b) {
                Some(b) => (doc.pos(b.begin).lerp(doc.pos(b.end), 0.5), vec![b.begin, b.end]),
                None => return false,
            },
            _ => return false,
        };
        let ahead = |a: Id| (doc.pos(a) - from).normalized().dot(toward);
        let near = near.into_iter().filter(|a| doc.contracted_group_of(*a).is_none());
        let best = near.map(|a| (ahead(a), a)).filter(|(d, _)| *d > AHEAD);
        // Of two that are as good, the upper or left one.
        let order = |a: Id| doc.pos(a).x + doc.pos(a).y;
        let best = best.max_by(|a, b| {
            let is_same = (a.0 - b.0).abs() < 1e-3;
            if is_same { order(b.1).total_cmp(&order(a.1)) } else { a.0.total_cmp(&b.0) }
        });
        let Some((_, atom)) = best else { return false };
        self.stepped = Some((atom, self.at));
        self.hover = Some(Item::Atom(atom));
        true
    }

    /// Move what is selected.
    pub fn nudge(&mut self, d: Vec2) {
        let sel = self.selection.clone();
        self.edit(|s| s.move_by(&sel, d));
    }

    pub fn press(&mut self, p: &Pointer) {
        self.cancel();
        let grip = self.grip(p);
        let item = match grip {
            Some(grip) if !self.is_for_bond(grip) => Some(Item::SGroup(grip.group)),
            Some(grip) => Some(Item::Bond(grip.bond)),
            None => self.find(p.at),
        };
        let mut g = Gesture {
            start: p.at,
            base: self.doc.clone(),
            item,
            drag: Drag::Tool,
            moved: false,
            path: vec![p.at],
            kept: Selection::new(),
        };
        let handle = item.and_then(|i| {
            let handles = self.handles(i).into_iter();
            handles
                .map(|(h, at)| (at.dist(p.at), h))
                .filter(|(d, _)| *d < 0.2)
                .min_by(|a, b| a.0.total_cmp(&b.0))
        });
        let reshapes = matches!(
            self.tool,
            Tool::Select(_) | Tool::Arrow(_) | Tool::MultitailArrow | Tool::Shape(_)
        );
        if let (Some((_, h)), true, false) = (handle, reshapes, p.shift) {
            g.drag = Drag::Resize(h);
            self.selection = item.into_iter().collect();
        } else {
            match self.tool {
                Tool::Select(mode) => {
                    let turn = self.rotation_handle().filter(|(_, grip)| grip.dist(p.at) < 0.3);
                    if let Some((center, grip)) = turn {
                        g.drag = Drag::Rotate { center, from: (grip - center).angle() };
                    } else if let Some(i) = item {
                        self.press_item(i, mode == SelectMode::Structure || p.alt, p.shift);
                        // Letters stay in their row; they are not dragged.
                        g.drag = match grip {
                            Some(grip) => Drag::Bracket(grip),
                            None if self.options.sequence => Drag::Idle,
                            None => Drag::Move,
                        };
                    } else {
                        if p.shift {
                            g.kept = self.selection.clone();
                        } else {
                            self.selection.clear();
                        }
                        g.drag = Drag::Marquee;
                    }
                }
                Tool::Erase | Tool::SGroup(_) if item.is_none() => {
                    self.selection.clear();
                    g.drag = Drag::Marquee;
                }
                Tool::SGroup(_) => g.drag = grip.map_or(Drag::Tool, Drag::Bracket),
                Tool::Plus
                | Tool::Arrow(_)
                | Tool::MultitailArrow
                | Tool::Shape(_)
                | Tool::Text
                    if item.is_some() =>
                {
                    self.selection = item.into_iter().collect();
                    g.drag = Drag::Move;
                }
                Tool::Turn => {
                    let parts = self.parts_in_space(item);
                    let mut shape = Box::new(self.doc.clone());
                    g.drag = match shape.add_depth(&parts) {
                        Ok(()) => Drag::Turn { parts, shape },
                        Err(why) => {
                            self.requests.push(Request::Refuse(why.text()));
                            Drag::Idle
                        }
                    };
                }
                Tool::Text | Tool::Image | Tool::Charge(_) | Tool::Unmap => g.drag = Drag::Idle,
                _ => {}
            }
        }
        self.gesture = Some(g);
    }

    /// Whether a click with the S-group tool is for the bond under a
    /// bracket: the next unit of a chain can start where this one ends.
    fn is_for_bond(&self, grip: Grip) -> bool {
        let Tool::SGroup(shape) = self.tool else { return false };
        let has_shape = self.doc.sgroups.get(grip.group).is_some_and(|g| g.brackets == Some(shape));
        let has_first = self.selection.iter().any(|i| matches!(i, Item::Bond(_)));
        grip.is_at_bond && (has_shape || has_first)
    }

    fn press_item(&mut self, item: Item, whole: bool, add: bool) {
        let doc = &self.doc;
        let new = match item {
            Item::Atom(a) if whole => doc.selection_of(&doc.whole_of(a)),
            Item::Bond(b) if whole => {
                let a = doc.bonds.get(b).map_or(0, |b| b.begin);
                doc.selection_of(&doc.whole_of(a))
            }
            Item::Haptic(h) if whole => {
                let a = doc.haptics.get(h).and_then(|h| h.atoms().next());
                doc.selection_of(&doc.whole_of(a.unwrap_or_default()))
            }
            Item::AttachmentGroup(g) if whole => {
                let a = doc.attachment_groups.get(g).and_then(|g| g.atoms.first().copied());
                doc.selection_of(&doc.whole_of(a.unwrap_or_default()))
            }
            // A click on a group always goes back to that group alone.
            Item::AttachmentGroup(g) if !add => {
                self.selection = doc.select_group(g);
                return;
            }
            Item::AttachmentGroup(g) => doc.select_group(g),
            Item::SGroup(_) => doc.selection_of(&doc.atoms_of(&Selection::from([item]))),
            Item::Monomer(m) if whole => doc.select_monomers(&doc.polymer_of(m)),
            // A letter stands for every monomer it is made of.
            Item::Monomer(m) if self.options.sequence => {
                let kinds = crate::monomers::Kinds::of(doc);
                doc.select_monomers(&doc.node_of(m, &kinds).into_iter().collect())
            }
            Item::RGroup(n) => {
                let atoms = doc.atoms.iter().filter(|(_, a)| a.rgroup == Some(n));
                doc.selection_of(&atoms.map(|(id, _)| id).collect())
            }
            _ => Selection::from([item]),
        };
        let inside = new.iter().all(|i| self.selection.contains(i));
        if add && inside {
            self.selection.retain(|i| !new.contains(i));
        } else if add {
            self.selection.extend(new);
        } else if !inside {
            self.selection = new;
        }
    }

    /// Move with the button down. `px` is the size of a pixel in bond lengths.
    pub fn drag(&mut self, p: &Pointer, px: f64) {
        let Some(mut g) = self.gesture.take() else { return };
        if !g.moved
            && g.start.dist(p.at) < DRAG * px
            && matches!(g.drag, Drag::Tool | Drag::Move | Drag::Idle | Drag::Bracket(_))
        {
            self.gesture = Some(g);
            return;
        }
        g.moved = true;
        self.info.clear();
        self.merge = Merge::default();
        match g.drag.clone() {
            Drag::Idle => {}
            Drag::Marquee => {
                g.path.push(p.at);
                self.marquee = match self.tool {
                    Tool::Select(SelectMode::Lasso) | Tool::Erase => g.path.clone(),
                    _ => Rect::new(g.start, p.at).corners().to_vec(),
                };
                self.selection = self.enclosed(&self.marquee, p.alt);
                self.selection.extend(&g.kept);
            }
            Drag::Move => {
                self.doc = g.base.clone();
                if p.ctrl && matches!(self.tool, Tool::Select(_)) {
                    let copy = self.doc.copy(&self.selection);
                    let copied = self.doc.paste(&copy);
                    self.doc.move_by(&copied, p.at - g.start);
                    self.show_merge(&copied);
                } else {
                    self.doc.move_by(&self.selection, p.at - g.start);
                    self.show_merge(&self.selection.clone());
                }
                self.refresh();
            }
            Drag::Turn { parts, shape } => {
                let way = (p.at - g.start) * 0.5;
                self.doc = *shape;
                for part in &parts {
                    self.doc.turn_3d(part, way.x, way.y);
                }
                self.doc.flatten_marked(&parts);
                self.refresh();
            }
            Drag::Rotate { center, from } => {
                let step = self.rotation_step.to_radians();
                let turn = (p.at - center).angle() - from;
                let turn = if p.ctrl { turn } else { snap_angle(turn, step) };
                self.doc = g.base.clone();
                self.doc.rotate(&self.selection, center, turn);
                self.info = degrees(turn);
                self.show_merge(&self.selection.clone());
                self.refresh();
            }
            Drag::Bracket(grip) => {
                self.doc = g.base.clone();
                self.doc.drag_bracket(grip, grip.at + (p.at - g.start));
                if self.has_moved(grip, &g.base) {
                    self.selection.clear();
                }
                self.hover = None;
                self.refresh();
            }
            Drag::Resize(h) => {
                self.doc = g.base.clone();
                resize(&mut self.doc, h, p);
                if let Handle::ArrowEnd(id, end) = h {
                    let held = self.doc.held().into_iter().find(|h| (h.arrow, h.end) == (id, end));
                    self.hover = Some(held.map_or(Item::Arrow(id), |h| h.by));
                }
                self.refresh();
            }
            Drag::Tool => {
                self.doc = g.base.clone();
                self.drag_tool(&g, p);
                self.refresh();
            }
        }
        self.gesture = Some(g);
    }

    /// Whether a bracket is on another bond than it was.
    fn has_moved(&self, grip: Grip, base: &Struct) -> bool {
        let atoms = |s: &Struct| s.sgroups.get(grip.group).map(|g| g.atoms.clone());
        atoms(&self.doc) != atoms(base)
    }

    fn show_merge(&mut self, moved: &Selection) {
        // Abbreviations, salts and solvents never merge with what they land on.
        let atoms = self.doc.atoms_of(moved);
        let group = |g: &SGroup| {
            g.kind == SGroupKind::Superatom && g.atoms.iter().any(|a| atoms.contains(a))
        };
        if !self.doc.sgroups.values().any(group) {
            self.merge = self.doc.find_merge(&atoms);
        }
    }

    fn enclosed(&self, area: &[Vec2], whole: bool) -> Selection {
        let (s, scale) = (&self.doc, self.options.scale);
        let inside = |p: Vec2| in_polygon(p, area);
        let all = |ps: &[Vec2]| ps.iter().all(|p| inside(*p));
        let mut atoms: BTreeSet<Id> =
            s.atoms.ids().filter(|a| inside(self.drawn_pos(*a))).collect();
        if whole || matches!(self.tool, Tool::Select(SelectMode::Structure)) {
            for a in atoms.clone() {
                atoms.extend(s.whole_of(a));
            }
        }
        let mut out: Selection = atoms.into_iter().map(Item::Atom).collect();
        for (id, b) in s.bonds.iter() {
            if inside(self.drawn_pos(b.begin).lerp(self.drawn_pos(b.end), 0.5)) {
                out.insert(Item::Bond(id));
            }
        }
        let middle = |g: &Id| s.group_center(*g).is_some_and(inside);
        out.extend(s.attachment_groups.ids().filter(middle).map(Item::AttachmentGroup));
        for (id, h) in s.haptics.iter() {
            if let [Some(a), Some(b)] = h.ends.map(|e| s.haptic_pos(e))
                && inside(a.lerp(b, 0.5))
            {
                out.insert(Item::Haptic(id));
            }
        }
        out.extend(s.arrows.iter().filter(|(_, a)| all(&a.pos)).map(|(i, _)| Item::Arrow(i)));
        out.extend(s.pluses.iter().filter(|(_, p)| inside(**p)).map(|(i, _)| Item::Plus(i)));
        out.extend(s.shapes.iter().filter(|(_, x)| all(&x.pos)).map(|(i, _)| Item::Shape(i)));
        let mut monomers: BTreeSet<Id> =
            s.monomers.iter().filter(|(_, m)| inside(m.pos)).map(|(i, _)| i).collect();
        if whole || matches!(self.tool, Tool::Select(SelectMode::Structure)) {
            let mut left = monomers.clone();
            while let Some(m) = left.pop_first() {
                let all = s.polymer_of(m);
                left.retain(|m| !all.contains(m));
                monomers.extend(all);
            }
        }
        out.extend(s.select_monomers(&monomers));
        let kinds = Kinds::of(s);
        for (id, l) in s.links.iter() {
            let way = s.link_way(l, &kinds, false);
            if way.len() == 2 && inside(way[0].lerp(way[1], 0.5)) {
                out.insert(Item::Link(id));
            }
        }
        let texts = s.texts.iter().filter(|(_, t)| all(&[t.pos, t.pos + t.size]));
        out.extend(texts.map(|(i, _)| Item::Text(i)));
        let images = s.images.iter().filter(|(_, m)| all(&m.rect.corners()));
        out.extend(images.map(|(i, _)| Item::Image(i)));
        let tails = s.multitail_arrows.iter();
        let tails = tails.filter(|(_, m)| inside(m.head) && all(&m.spine) && all(&m.tails));
        out.extend(tails.map(|(i, _)| Item::Multitail(i)));
        let data = self.scene.data.iter();
        let data = data.filter(|(_, r)| inside(r.scale(1.0 / scale).center()));
        out.extend(data.map(|(i, _)| Item::SGroupData(*i)));
        out
    }

    fn drag_tool(&mut self, g: &Gesture, p: &Pointer) {
        let from = self.atom_of(g.item);
        self.refused = None;
        match self.tool.clone() {
            Tool::Atom(like) => {
                if let Some(a) = from {
                    self.last_label = Some(Label::Tool(self.tool.clone()));
                    let end = bond_end(self.doc.pos(a), p);
                    self.info = degrees((end - self.doc.pos(a)).angle());
                    let single = Bond::new(0, 0, BondKind::Single, BondStereo::None);
                    self.doc.add_bond(End::Atom(a), End::New(Atom { pos: end, ..*like }), &single);
                }
            }
            Tool::Bond { kind, stereo } => {
                if let Some(Item::Bond(_) | Item::Haptic(_)) = g.item {
                    return;
                }
                let start = from.map_or(g.start, |a| self.doc.pos(a));
                let over =
                    self.pick(p.at, &|i| matches!(i, Item::Atom(_) | Item::AttachmentGroup(_)));
                if [g.item, over].iter().any(|i| matches!(i, Some(Item::AttachmentGroup(_)))) {
                    self.refused = Some(ONLY_HAPTIC);
                    return;
                }
                let over = self.atom_of(over).filter(|a| Some(*a) != from);
                let end = bond_end(start, p);
                let to = over.map_or_else(|| End::New(Atom::new("C", end)), End::Atom);
                let begin = from.map_or_else(|| End::New(Atom::new("C", start)), End::Atom);
                self.info = degrees((over.map_or(end, |a| self.doc.pos(a)) - start).angle());
                self.doc.add_bond(begin, to, &Bond::new(0, 0, kind, stereo));
            }
            Tool::Haptic => {
                if let Some(Item::Bond(_) | Item::Haptic(_)) = g.item {
                    return;
                }
                let begin = self.end_at(g.item);
                let start = begin.and_then(|e| self.doc.haptic_pos(e)).unwrap_or(g.start);
                // A group is easier to hit than the atoms around it.
                let group = self.pick(p.at, &|i| matches!(i, Item::AttachmentGroup(_)));
                let over = group.or_else(|| self.pick(p.at, &|i| matches!(i, Item::Atom(_))));
                let over = over.filter(|o| self.end_at(Some(*o)) != begin);
                let to = self.end_at(over);
                let new = start + (bond_end(start, p) - start) * LENGTH;
                let end = to.and_then(|e| self.doc.haptic_pos(e)).unwrap_or(new);
                self.info = degrees((end - start).angle());
                self.hover = over;
                let sides =
                    [begin.map_or(Side::New(start), Side::At), to.map_or(Side::New(end), Side::At)];
                if !self.doc.draw_haptic(sides, begin.is_some()) {
                    self.refused = Some(NOT_HAPTIC);
                    if begin.is_none() {
                        self.doc = g.base.clone();
                    }
                }
            }
            Tool::Chain => {
                if let Some(Item::Bond(_)) = g.item {
                    return;
                }
                let start = from.map_or(g.start, |a| self.doc.pos(a));
                let n = (p.at - start).len().ceil() as usize;
                let angle = (p.at - start).angle();
                let angle = if p.ctrl { angle } else { snap_angle(angle, SNAP) };
                let begin = from.map_or_else(|| End::New(Atom::new("C", start)), End::Atom);
                let new = self.doc.add_chain(begin, start, angle, n);
                self.info = n.to_string();
                let new = new.into_iter().filter(|a| Some(*a) != from).collect();
                self.merge = self.doc.find_merge(&new);
            }
            Tool::Template(t) => self.drag_template(g.item, g.start, p, &t, true),
            Tool::Group { template, lone } => {
                let item = g.item.filter(|_| !lone);
                self.drag_template(item, g.start, p, &template, false);
            }
            Tool::Arrow(mode) => {
                let start = if mode.is_arc() { self.doc.arrow_spot(g.start) } else { g.start };
                self.hover = self.doc.holder_at(p.at).filter(|_| mode.is_arc());
                let end = if self.hover.is_some() {
                    self.doc.arrow_spot(p.at)
                } else {
                    arrow_end(start, p.at, p.ctrl)
                };
                let v = end - start;
                let to = self.hover.filter(|h| Some(*h) != self.doc.holder_at(start));
                let end = match to.and_then(|h| self.doc.hold(h)) {
                    _ if v.len() >= 0.5 => end,
                    // As from a bond to one of its own atoms.
                    Some(near) => near,
                    None => start + Vec2::from_angle(v.angle()),
                };
                self.doc.arrows.add(new_arrow(mode, start, end));
            }
            Tool::MultitailArrow => {
                let r = Rect::new(g.start, p.at);
                self.doc.multitail_arrows.add(new_multitail(r.min, r.max));
            }
            Tool::Shape(mode) => {
                let end = if p.shift { even(g.start, p.at, mode) } else { p.at };
                self.doc.shapes.add(Shape { mode, pos: [g.start, end] });
            }
            Tool::Map => {
                if let Some(a) = from {
                    let over = self.atom_of(self.pick(p.at, &|i| matches!(i, Item::Atom(_))));
                    let end = over.map_or(p.at, |o| self.doc.pos(o));
                    self.link = Some([self.doc.pos(a), end]);
                    self.hover = over.map(Item::Atom);
                }
            }
            Tool::Link { .. } => {
                if let Some(Item::Monomer(a)) = g.item
                    && let Some(from) = self.doc.monomers.get(a).map(|m| m.pos)
                {
                    self.hover = self.pick(p.at, &|i| matches!(i, Item::Monomer(_)));
                    let end = match self.hover {
                        Some(Item::Monomer(m)) => self.doc.monomers.get(m).map(|m| m.pos),
                        _ => None,
                    };
                    self.link = Some([from, end.unwrap_or(p.at)]);
                }
            }
            _ => {}
        }
    }

    fn drag_template(
        &mut self,
        item: Option<Item>,
        start: Vec2,
        p: &Pointer,
        t: &Template,
        bonds: bool,
    ) {
        let snap = |a: f64| if p.ctrl { a } else { snap_angle(a, SNAP) };
        match (self.atom_of(item), item) {
            (Some(a), _) => {
                let v = p.at - self.doc.pos(a);
                let angle = snap(v.angle());
                self.info = degrees(angle);
                let new = self.doc.stamp_on_atom(t, a, Some(angle), v.len() > 1.0);
                self.merge = self.doc.find_merge(&new.into_iter().collect());
            }
            (_, Some(Item::Bond(b))) if bonds => {
                let flip = self.doc.flip_towards(t, b, p.at);
                self.doc.stamp_on_bond(t, b, flip);
            }
            _ => {
                let angle = snap((p.at - start).angle());
                self.info = degrees(angle);
                self.doc.stamp(t, start, angle);
            }
        }
    }

    /// How far this is from a text by the brackets of a group.
    fn dist_to_text(&self, group: Id, p: Vec2) -> f64 {
        let scale = 1.0 / self.options.scale;
        let marks = self.scene.marks.iter().filter(|m| m.item == Item::SGroup(group));
        let texts = marks.filter(|m| matches!(m.form, Form::Text { .. }));
        let away = texts.filter_map(|m| m.form.bounds()).map(|r| {
            let r = r.scale(scale);
            v2(p.x.clamp(r.min.x, r.max.x), p.y.clamp(r.min.y, r.max.y)).dist(p)
        });
        away.fold(f64::INFINITY, f64::min)
    }

    /// Whether this is on the n of a repeating unit, which a click changes.
    fn is_on_subscript(&self, group: Id, p: Vec2) -> bool {
        let Some(g) = self.doc.sgroups.get(group) else { return false };
        let away = self.dist_to_text(group, p);
        // The bracket is right beside it.
        let is_closer = |b: Bracket| {
            let [a, z] = b.ends();
            dist_to_segment(p, a, z) > away
        };
        g.kind == SGroupKind::Sru
            && away < REACH_OF_TEXT
            && self.doc.brackets_of(g).is_none_or(|pair| pair.into_iter().all(is_closer))
    }

    pub fn release(&mut self, p: &Pointer) {
        let Some(mut g) = self.gesture.take() else { return };
        if let Drag::Bracket(grip) = g.drag {
            // One that stays where it was is only clicked.
            g.moved = self.has_moved(grip, &g.base);
        }
        let merge = std::mem::take(&mut self.merge);
        self.info.clear();
        self.link = None;
        let area = std::mem::take(&mut self.marquee);
        if let Some(why) = self.refused.take() {
            self.doc = g.base.clone();
            self.requests.push(Request::Refuse(why));
            self.refresh();
        }
        let copied = p.ctrl && g.drag == Drag::Move && g.moved;
        match (&g.drag, g.moved) {
            (Drag::Marquee, moved) => match self.tool {
                Tool::Erase if moved => {
                    let sel = std::mem::take(&mut self.selection);
                    if self.may_delete(&sel) {
                        self.doc.delete(&sel);
                    } else {
                        self.selection = sel;
                    }
                }
                Tool::SGroup(_) if moved => {
                    let atoms = self.doc.atoms_of(&self.enclosed(&area, false));
                    self.selection = self.doc.selection_of(&atoms);
                    if !atoms.is_empty() {
                        let shape = self.shape();
                        self.requests.push(Request::SGroup { id: None, atoms, shape });
                    }
                }
                _ => {}
            },
            (Drag::Tool, true) if matches!(self.tool, Tool::Link { .. }) => {
                let over = self.pick(p.at, &|i| matches!(i, Item::Monomer(_)));
                if let (Tool::Link { hydrogen }, Some(Item::Monomer(a)), Some(Item::Monomer(b))) =
                    (&self.tool, g.item, over)
                {
                    self.join(a, b, *hydrogen);
                }
            }
            (Drag::Tool, true) if matches!(self.tool, Tool::SGroup(_)) => {
                let over = self.find(p.at);
                if over == g.item {
                    self.click(p, over);
                } else if let (Some(Item::Bond(_)), Some(Item::Bond(_))) = (g.item, over) {
                    // From one bond to the other does for two clicks.
                    self.selection.clear();
                    self.click(p, g.item);
                    self.click(p, over);
                }
            }
            (Drag::Tool, true) if matches!(self.tool, Tool::Map) => {
                let over = self.pick(p.at, &|i| matches!(i, Item::Atom(_)));
                if let (Some(a), Some(b)) = (self.atom_of(g.item), self.atom_of(over)) {
                    map_atoms(&mut self.doc, a, b);
                }
            }
            (_, true) => self.doc.apply_merge(&merge),
            (Drag::Move, false) if matches!(self.tool, Tool::Text) => self.click(p, g.item),
            (Drag::Move | Drag::Bracket(_), false)
                if !p.shift && !p.ctrl && !matches!(self.tool, Tool::SGroup(_)) =>
            {
                if let Some(Item::SGroup(id)) = g.item
                    && self.is_on_subscript(id, p.at)
                    && let Some(group) = self.doc.sgroups.get(id)
                {
                    let atoms = group.atoms.iter().copied().collect();
                    self.requests.push(Request::SGroup { id: Some(id), atoms, shape: None });
                }
            }
            (Drag::Tool | Drag::Idle | Drag::Bracket(_), false) => self.click(p, g.item),
            _ => {}
        }
        if copied {
            // Keep hold of the copy, not of the original.
            let old = g.base.select_all();
            self.selection = self.doc.select_all().difference(&old).copied().collect();
        }
        if self.record(g.base) {
            self.settle();
        }
        self.hover(p);
    }

    /// Whether a click on these brackets is to change their shape, and not to
    /// change the n or the rest.
    fn has_other_shape(&self, group: Id, shape: Brackets, at: Vec2) -> bool {
        let now = self.doc.sgroups.get(group).filter(|g| g.has_brackets()).and_then(|g| g.brackets);
        now.is_some_and(|now| now != shape) && !self.is_on_subscript(group, at)
    }

    /// The shape of the brackets that the tool in hand makes.
    fn shape(&self) -> Option<Brackets> {
        match self.tool {
            Tool::SGroup(shape) => Some(shape),
            _ => None,
        }
    }

    fn ask_for_group(&mut self, item: Option<Item>) {
        let id = match item {
            Some(Item::SGroup(g) | Item::SGroupData(g)) => Some(g),
            _ => None,
        };
        let sel = item.into_iter().collect();
        let atoms = id
            .and_then(|g| self.doc.sgroups.get(g))
            .map_or_else(|| self.doc.atoms_of(&sel), |g| g.atoms.iter().copied().collect());
        if !atoms.is_empty() {
            let shape = self.shape();
            self.requests.push(Request::SGroup { id, atoms, shape });
        }
    }

    /// Press and release in one place.
    fn click(&mut self, p: &Pointer, item: Option<Item>) {
        let atom = self.atom_of(item);
        let tool = self.tool.clone();
        // Most tools leave expanded abbreviations alone.
        let changes = matches!(
            tool,
            Tool::Atom(_)
                | Tool::Bond { .. }
                | Tool::Haptic
                | Tool::Charge(_)
                | Tool::Template(_)
                | Tool::Chain
                | Tool::Group { .. }
                | Tool::RGroupLabel
                | Tool::AttachmentPoint
        );
        let inside = match item {
            Some(Item::Atom(a)) => self.abbreviation_of(a),
            Some(Item::Bond(b)) => self.doc.bonds.get(b).and_then(|b| {
                let begin = self.abbreviation_of(b.begin);
                begin.filter(|g| self.abbreviation_of(b.end) == Some(*g))
            }),
            _ => None,
        };
        if let (Some(g), true) = (inside, changes) {
            return self.requests.push(Request::RemoveAbbreviation(g));
        }
        self.remember_label(&tool);
        match tool {
            Tool::Hand | Tool::Turn | Tool::Select(_) => {}
            Tool::Erase => {
                let sel: Selection = item.into_iter().collect();
                if self.may_delete(&sel) {
                    self.doc.delete(&sel);
                }
            }
            Tool::Atom(like) => match item {
                Some(Item::Atom(a)) => self.doc.set_label(a, &like),
                Some(Item::SGroup(g)) => {
                    if let Some(a) = self.strip_group(g) {
                        self.doc.set_label(a, &like);
                    }
                }
                _ => drop(self.doc.add_atom(Atom { pos: p.at, ..*like })),
            },
            Tool::Charge(d) => {
                if let Some(a) = atom {
                    apply_to_atom(&mut self.doc, &Tool::Charge(d), a);
                }
            }
            Tool::Bond { kind, stereo } => {
                let like = Bond::new(0, 0, kind, stereo);
                match (atom, item) {
                    (_, Some(Item::AttachmentGroup(_))) => {
                        self.requests.push(Request::Refuse(ONLY_HAPTIC));
                    }
                    (_, Some(Item::Haptic(h))) => {
                        let atoms: Vec<Id> =
                            self.doc.haptics.get(h).into_iter().flat_map(Haptic::atoms).collect();
                        match atoms[..] {
                            [a, b] => drop(self.doc.add_bond(End::Atom(a), End::Atom(b), &like)),
                            _ => self.requests.push(Request::Refuse(ONLY_HAPTIC)),
                        }
                    }
                    (Some(a), _) => {
                        let (there, end) = self.doc.new_bond_end(a, kind);
                        let end = there.map_or_else(|| End::New(Atom::new("C", end)), End::Atom);
                        self.doc.add_bond(End::Atom(a), end, &like);
                    }
                    (_, Some(Item::Bond(b))) => self.doc.change_bond(b, &like),
                    _ => {
                        let turn = if kind == BondKind::Single { -PI / 6.0 } else { 0.0 };
                        let half = Vec2::from_angle(turn) * 0.5;
                        let end = |p| End::New(Atom::new("C", p));
                        self.doc.add_bond(end(p.at - half), end(p.at + half), &like);
                    }
                }
            }
            Tool::Haptic => {
                let ends = match item {
                    Some(Item::Bond(b)) => self.doc.bonds.get(b).map(|b| [b.begin, b.end]),
                    _ => None,
                };
                let drawn = if let Some([a, b]) = ends {
                    self.doc.add_haptic([HapticEnd::Atom(a), HapticEnd::Atom(b)]).is_some()
                } else if let Some(begin) = self.end_at(item) {
                    let start = self.doc.haptic_pos(begin).unwrap_or(p.at);
                    let end = match begin {
                        HapticEnd::Atom(a) => self.doc.new_bond_end(a, BondKind::Single).1,
                        HapticEnd::Group(_) => start + v2(1.0, 0.0),
                    };
                    let end = start + (end - start) * LENGTH;
                    let there = self.doc.atom_at(end, 0.1, &BTreeSet::new());
                    let to = there.map_or(Side::New(end), |a| Side::At(HapticEnd::Atom(a)));
                    let before = self.doc.clone();
                    let can = self.doc.draw_haptic([Side::At(begin), to], false);
                    if !can {
                        self.doc = before;
                    }
                    can
                } else {
                    matches!(item, Some(Item::Haptic(_)))
                };
                if !drawn {
                    self.requests.push(Request::Refuse(NOT_HAPTIC));
                }
            }
            Tool::Chain => {
                if let Some(Item::Bond(b)) = item {
                    self.doc.change_bond(b, &Bond::new(0, 0, BondKind::Single, BondStereo::None));
                }
            }
            Tool::Template(_) | Tool::Group { .. } => self.put_template(item, p),
            Tool::SGroup(shape) => {
                let before = std::mem::take(&mut self.selection);
                let first = before.iter().find_map(|i| match i {
                    Item::Bond(b) => Some(*b),
                    _ => None,
                });
                match (item, first) {
                    (Some(Item::SGroup(g)), _) if self.has_other_shape(g, shape, p.at) => {
                        if let Some(g) = self.doc.sgroups.get_mut(g) {
                            g.brackets = Some(shape);
                        }
                    }
                    (Some(Item::Bond(b)), None) => {
                        self.selection = Selection::from([Item::Bond(b)])
                    }
                    (Some(Item::Bond(b)), Some(a)) if a != b => match self.doc.unit_between(a, b) {
                        None => self.requests.push(Request::Refuse(NO_UNIT)),
                        Some(unit) if self.doc.sgroup_overlaps(&unit, &SGroupKind::Sru) => {
                            self.requests.push(Request::Refuse(OVERLAP));
                        }
                        Some(unit) => self.doc.add_unit(&unit, shape),
                    },
                    // The same bond twice is for its bracket, or itself.
                    (Some(Item::Bond(_)), _) => {
                        let group = self.grip(p).map(|grip| Item::SGroup(grip.group));
                        self.ask_for_group(group.or(item));
                    }
                    _ => self.ask_for_group(item),
                }
            }
            Tool::RGroupLabel => {
                let at = p.at;
                self.requests.push(Request::RGroupLabel { atom, at });
            }
            Tool::RGroupFragment => match item {
                Some(Item::RGroup(n)) => self.requests.push(Request::RGroupLogic(n)),
                Some(Item::Atom(a)) => self.requests.push(Request::RGroupFragment(a)),
                Some(Item::Bond(b)) => {
                    let a = self.doc.bonds.get(b).map(|b| b.begin);
                    self.requests.extend(a.map(Request::RGroupFragment));
                }
                _ => {}
            },
            Tool::AttachmentPoint => {
                self.requests.extend(atom.map(Request::AttachmentPoints));
            }
            Tool::Plus => drop(self.doc.pluses.add(p.at)),
            Tool::Arrow(mode) => {
                let start = if mode.is_arc() { self.doc.arrow_spot(p.at) } else { p.at };
                self.doc.arrows.add(new_arrow(mode, start, start + v2(1.0, 0.0)));
            }
            Tool::MultitailArrow => {
                self.doc.multitail_arrows.add(new_multitail(p.at, p.at + v2(1.5, 1.0)));
            }
            Tool::Map => {
                if let Some(a) = atom {
                    map_atoms(&mut self.doc, a, a);
                }
            }
            Tool::Unmap => {
                let aam = atom.and_then(|a| self.doc.atoms.get(a)).map_or(0, |a| a.aam);
                if aam != 0 {
                    let of = self.doc.atoms.values_mut().filter(|a| a.aam == aam);
                    of.for_each(|a| a.aam = 0);
                }
            }
            Tool::Shape(_) => {}
            Tool::Text => {
                let id = if let Some(Item::Text(t)) = item { Some(t) } else { None };
                self.requests.push(Request::Text { id, at: p.at });
            }
            Tool::Image => self.requests.push(Request::Image(p.at)),
            Tool::Monomer(s) => {
                let mut s = (*s).clone();
                s.translate(p.at);
                self.doc.paste(&s);
            }
            Tool::Link { hydrogen } => {
                // On a bond it changes hydrogen bonds into others and back.
                if let Some(Item::Link(l)) = item
                    && let Some(old) = self.doc.links.get(l).cloned()
                    && old.is_hydrogen() != hydrogen
                    && let [Some(a), Some(b)] = [old.ends[0].monomer(), old.ends[1].monomer()]
                {
                    let links = self.doc.links.clone();
                    self.doc.links.remove(l);
                    self.join(a, b, hydrogen);
                    if self.doc.links.len() < links.len() {
                        self.doc.links = links;
                    }
                }
            }
            Tool::Paste(s) => {
                if let Some(r) = s.bounds() {
                    let mut s = (*s).clone();
                    s.translate(p.at - r.center());
                    let new = self.doc.paste(&s);
                    self.show_merge(&new);
                    let merge = std::mem::take(&mut self.merge);
                    self.doc.apply_merge(&merge);
                    self.selection = new;
                }
            }
        }
    }

    /// Direction for a ring on an atom's end: straight on from its only
    /// neighbor. `None` leaves it to the free space around the atom.
    fn outward(&self, atom: Id, free: bool) -> Option<f64> {
        match self.doc.bonds_of(atom)[..] {
            [] => Some(0.0),
            [b] => {
                let near = self.doc.bonds.get(b)?.other(atom);
                let angle = (self.doc.pos(atom) - self.doc.pos(near)).angle();
                Some(if free { angle } else { snap_angle(angle, SNAP) })
            }
            _ => None,
        }
    }

    /// Put the template or group in hand on what was clicked.
    fn put_template(&mut self, item: Option<Item>, p: &Pointer) {
        let atom = self.atom_of(item);
        match self.tool.clone() {
            Tool::Template(t) => match (atom, item) {
                (Some(a), _) => {
                    let angle = self.outward(a, p.ctrl);
                    self.doc.stamp_on_atom(&t, a, angle, false);
                }
                (_, Some(Item::Bond(b))) => {
                    let flip = self.doc.flips_on(&t, b, &self.topology);
                    let new = self.doc.stamp_on_bond(&t, b, flip);
                    let merge = self.doc.find_merge(&new.into_iter().collect());
                    self.doc.apply_merge(&merge);
                }
                _ => drop(self.doc.stamp(&t, p.at, 0.0)),
            },
            Tool::Group { template, lone } => match (atom, item) {
                (Some(a), _) if lone && !self.doc.bonds_of(a).is_empty() => {
                    self.doc.stamp(&template, p.at, 0.0);
                }
                (Some(a), item) => {
                    let a = match item {
                        Some(Item::SGroup(g)) => self.strip_group(g).unwrap_or(a),
                        _ => a,
                    };
                    let angle = self.outward(a, p.ctrl);
                    self.doc.stamp_on_atom(&template, a, angle, false);
                }
                _ => drop(self.doc.stamp(&template, p.at, 0.0)),
            },
            _ => {}
        }
    }

    /// What is under the pointer, if the template or group in hand would be
    /// attached to it.
    pub fn target(&self) -> Option<Item> {
        let item = self.hover.filter(|_| self.gesture.is_none())?;
        let can = match &self.tool {
            Tool::Template(_) => {
                self.atom_of(Some(item)).is_some() || matches!(item, Item::Bond(_))
            }
            Tool::Group { lone, .. } => {
                self.atom_of(Some(item)).is_some_and(|a| !lone || self.doc.bonds_of(a).is_empty())
            }
            _ => false,
        };
        can.then_some(item)
    }

    /// Show how it would look on what is under the pointer. Groups are shown
    /// with their atoms, also those that become a label on clicking.
    pub fn show_preview(&mut self, p: &Pointer) {
        let Some(on) = self.target() else { return };
        let before = self.doc.clone();
        self.put_template(Some(on), p);
        let new: Vec<Id> =
            self.doc.sgroups.ids().filter(|g| !before.sgroups.contains(*g)).collect();
        new.into_iter().for_each(|g| self.doc.set_expanded(g, true));
        let doc = std::mem::replace(&mut self.doc, before);
        let scene = Scene::new(&doc, &self.options);
        self.preview = Some(Preview { on, doc, scene });
        self.ghost = None;
    }

    /// Leave only the attachment atom of a collapsed group.
    fn strip_group(&mut self, group: Id) -> Option<Id> {
        let g = self.doc.sgroups.get(group)?;
        let (keep, at) = (self.doc.contracted_atom(g)?, self.doc.contracted_pos(g));
        let rest = g.atoms.iter().filter(|a| **a != keep).map(|a| Item::Atom(*a)).collect();
        self.doc.sgroups.remove(group);
        self.doc.delete(&rest);
        self.doc.atoms.get_mut(keep)?.pos = at;
        Some(keep)
    }

    /// With a selection tool, open what is under the pointer.
    pub fn double_click(&mut self, p: &Pointer) {
        if !matches!(self.tool, Tool::Select(_)) {
            return;
        }
        self.cancel();
        let chosen = |sel: &Selection, item: Item| {
            let mut out: Vec<Id> = sel
                .iter()
                .filter_map(|i| match (i, item) {
                    (Item::Atom(a), Item::Atom(_)) => Some(*a),
                    (Item::Bond(b), Item::Bond(_)) => Some(*b),
                    _ => None,
                })
                .collect();
            if let Item::Atom(id) | Item::Bond(id) = item
                && !out.contains(&id)
            {
                out = vec![id];
            }
            out
        };
        let Some(item) = self.find(p.at) else { return };
        let request = match item {
            Item::Atom(a) => match self.abbreviation_of(a) {
                Some(g) => Request::RemoveAbbreviation(g),
                None => match self.doc.atoms.get(a) {
                    Some(x) if x.label == "R#" => Request::RGroupLabel { atom: Some(a), at: x.pos },
                    _ => Request::Atoms(chosen(&self.selection, item)),
                },
            },
            Item::Bond(b) => {
                let ends = self.doc.bonds.get(b).map(|b| [b.begin, b.end]);
                let group = ends.and_then(|[a, z]| {
                    self.abbreviation_of(a).filter(|g| self.abbreviation_of(z) == Some(*g))
                });
                match group {
                    Some(g) => Request::RemoveAbbreviation(g),
                    None => Request::Bonds(chosen(&self.selection, item)),
                }
            }
            Item::SGroup(g) | Item::SGroupData(g) => {
                let Some(group) = self.doc.sgroups.get(g) else { return };
                if self.is_on_subscript(g, p.at) {
                    return; // The first click did it.
                }
                if group.is_contracted() {
                    return self.edit(|s| s.set_expanded(g, true));
                }
                let atoms = group.atoms.iter().copied().collect();
                Request::SGroup { id: Some(g), atoms, shape: None }
            }
            Item::Text(t) => Request::Text { id: Some(t), at: p.at },
            Item::RGroup(n) => Request::RGroupLogic(n),
            _ => return,
        };
        self.requests.push(request);
    }

    /// Mirror the selection, or everything.
    pub fn flip(&mut self, vertical: bool) {
        let sel =
            if self.selection.is_empty() { self.doc.select_all() } else { self.selection.clone() };
        if let Some(center) = self.turning_point(&sel) {
            self.edit(|s| s.flip(&sel, center, vertical));
        }
    }
}

fn apply_to_atom(s: &mut Struct, tool: &Tool, id: Id) {
    match tool {
        Tool::Atom(like) => s.set_label(id, like),
        Tool::Charge(d) => {
            let Some(a) = s.atoms.get_mut(id) else { return };
            let known = crate::elements::element(&a.label).is_some();
            if known && a.atom_list.is_none() {
                a.charge = (a.charge + d).clamp(-15, 15);
            }
            s.update_stereo(&[id]);
        }
        _ => {}
    }
}

/// Give two atoms the same mapping number, taking it from any others.
fn map_atoms(s: &mut Struct, a: Id, b: Id) {
    let get = |id: Id| s.atoms.get(id).map_or(0, |a| a.aam);
    let (first, second) = (get(a), get(b));
    if first != 0 && first == second {
        return;
    }
    let number = if first == 0 { s.next_mapping() } else { first };
    for (id, atom) in s.atoms.iter_mut() {
        if id == a || id == b {
            atom.aam = number;
        } else if atom.aam != 0 && (atom.aam == first || atom.aam == second) {
            atom.aam = 0;
        }
    }
}

fn new_arrow(mode: ArrowMode, from: Vec2, to: Vec2) -> Arrow {
    Arrow { height: mode.is_arc().then_some(1.0), mode, pos: [from, to] }
}

/// Smallest sizes a multi-tailed arrow can have.
mod multitail {
    pub const TAIL: f64 = 0.4;
    pub const HEAD: f64 = 0.5;
    pub const HEIGHT: f64 = 0.5;
    pub const EDGE: f64 = 0.15;
    pub const GAP: f64 = 0.35;
}

fn new_multitail(min: Vec2, max: Vec2) -> MultitailArrow {
    let tail = ((max.x - min.x) / 3.0).max(multitail::TAIL);
    let height = (max.y - min.y).max(multitail::HEIGHT);
    let x = min.x + tail;
    let head = v2(max.x.max(x + multitail::HEAD), min.y + height / 2.0);
    let (top, bottom) = (v2(x, min.y), v2(x, min.y + height));
    MultitailArrow {
        head,
        spine: [top, bottom],
        tails: vec![v2(min.x, top.y), v2(min.x, bottom.y)],
    }
}

impl MultitailArrow {
    /// Add a tail in the middle of the widest gap. Returns whether there was room.
    pub fn add_tail(&mut self) -> bool {
        let mut ys: Vec<f64> = self.tails.iter().map(|t| t.y).collect();
        ys.sort_by(f64::total_cmp);
        let gaps = ys.windows(2).map(|w| (w[1] - w[0], (w[0] + w[1]) / 2.0));
        match gaps.max_by(|a, b| a.0.total_cmp(&b.0)) {
            Some((gap, y)) if gap >= 2.0 * multitail::GAP => {
                self.tails.push(v2(self.tails[0].x, y));
                true
            }
            _ => false,
        }
    }

    /// The tail near a point that can be taken away: any but the first and last.
    pub fn tail_at(&self, p: Vec2) -> Option<usize> {
        let (top, bottom) = (self.spine[0].y, self.spine[1].y);
        let (top, bottom) = (top.min(bottom) + 0.01, top.max(bottom) - 0.01);
        self.tails.iter().position(|t| {
            t.y > top
                && t.y < bottom
                && dist_to_segment(p, *t, v2(self.spine[0].x, t.y)) < multitail::GAP / 2.0
        })
    }
}

/// Top of a curved arrow's arc.
fn curve_top(a: &Arrow) -> Option<Vec2> {
    let h = a.height.filter(|_| a.mode.is_arc())?;
    let along = (a.pos[1] - a.pos[0]).normalized();
    Some(a.pos[0].lerp(a.pos[1], 0.5) + v2(along.y, -along.x) * h)
}

/// The end of a circle or square, or of a line at a whole step of 15 degrees.
fn even(from: Vec2, to: Vec2, mode: ShapeMode) -> Vec2 {
    let v = to - from;
    if mode == ShapeMode::Line {
        return from + Vec2::from_angle(snap_angle(v.angle(), SNAP)) * v.len();
    }
    let side = v.x.abs().min(v.y.abs());
    from + v2(side.copysign(v.x), side.copysign(v.y))
}

fn dist_to_shape(p: Vec2, s: &Shape) -> f64 {
    let r = Rect::new(s.pos[0], s.pos[1]);
    match s.mode {
        ShapeMode::Line => dist_to_segment(p, s.pos[0], s.pos[1]),
        ShapeMode::Rectangle => {
            let c = r.corners();
            (0..4).map(|i| dist_to_segment(p, c[i], c[(i + 1) % 4])).fold(f64::INFINITY, f64::min)
        }
        ShapeMode::Ellipse => {
            let (a, b) = (r.width() / 2.0, r.height() / 2.0);
            let v = p - r.center();
            let k = (v.x / a.max(1e-6)).hypot(v.y / b.max(1e-6));
            if k < 1e-9 { a.min(b) } else { (v.len() - v.len() / k).abs() }
        }
    }
}

fn resize(s: &mut Struct, handle: Handle, p: &Pointer) {
    match handle {
        Handle::ArrowEnd(id, end) => {
            let is_arc = s.arrows.get(id).is_some_and(|a| a.mode.is_arc());
            let spot = s.holder_at(p.at).filter(|_| is_arc).map(|_| s.arrow_spot(p.at));
            if let Some(a) = s.arrows.get_mut(id) {
                let to = spot.unwrap_or_else(|| arrow_end(a.pos[1 - end], p.at, p.ctrl));
                if to.dist(a.pos[1 - end]) > 0.1 {
                    a.pos[end] = to;
                }
            }
        }
        Handle::ArrowHeight(id) => {
            if let Some(a) = s.arrows.get_mut(id) {
                let along = (a.pos[1] - a.pos[0]).normalized();
                let mid = a.pos[0].lerp(a.pos[1], 0.5);
                a.height = Some((p.at - mid).dot(v2(along.y, -along.x)));
            }
        }
        Handle::ShapeCorner(id, x, y) => {
            if let Some(shape) = s.shapes.get_mut(id) {
                let fixed = v2(shape.pos[1 - x].x, shape.pos[1 - y].y);
                let to = if p.shift { even(fixed, p.at, shape.mode) } else { p.at };
                (shape.pos[x].x, shape.pos[y].y) = (to.x, to.y);
            }
        }
        Handle::ImageCorner(id, corner) => {
            if let Some(m) = s.images.get_mut(id) {
                // Images keep their proportions.
                let fixed = m.rect.corners()[(corner + 2) % 4];
                let old = m.rect.corners()[corner] - fixed;
                let k = ((p.at - fixed).dot(old) / old.dot(old)).max(0.0);
                let k = k.max(0.4 / old.x.abs().min(old.y.abs()).max(1e-6));
                m.rect = Rect::new(fixed, fixed + old * k);
            }
        }
        Handle::MultitailHead(id) => {
            if let Some(m) = s.multitail_arrows.get_mut(id) {
                let edge = multitail::EDGE;
                m.head.x = p.at.x.max(m.spine[0].x + multitail::HEAD);
                m.head.y = p.at.y.clamp(m.spine[0].y + edge, m.spine[1].y - edge);
            }
        }
        Handle::MultitailSpine(id, end) => {
            if let Some(m) = s.multitail_arrows.get_mut(id) {
                // The outer tail follows; the head and other tails set the limit.
                let old = m.spine[end].y;
                let inner = m.tails.iter().map(|t| t.y).filter(|y| *y != old);
                let y = if end == 0 {
                    let limit = inner.fold(f64::INFINITY, f64::min) - multitail::GAP;
                    p.at.y.min(limit).min(m.head.y - multitail::EDGE)
                } else {
                    let limit = inner.fold(f64::NEG_INFINITY, f64::max) + multitail::GAP;
                    p.at.y.max(limit).max(m.head.y + multitail::EDGE)
                };
                m.tails.iter_mut().filter(|t| t.y == old).for_each(|t| t.y = y);
                m.spine[end].y = y;
            }
        }
        Handle::MultitailTails(id) => {
            if let Some(m) = s.multitail_arrows.get_mut(id) {
                let x = p.at.x.min(m.spine[0].x - multitail::TAIL);
                m.tails.iter_mut().for_each(|t| t.x = x);
            }
        }
        Handle::MultitailTail(id, n) => {
            if let Some(m) = s.multitail_arrows.get_mut(id) {
                let gap = multitail::GAP;
                let own = m.tails[n].y;
                let others = || m.tails.iter().map(|t| t.y);
                let above = others().filter(|y| *y < own).fold(m.spine[0].y, f64::max);
                let below = others().filter(|y| *y > own).fold(m.spine[1].y, f64::min);
                if below - above >= 2.0 * gap {
                    m.tails[n].y = p.at.y.clamp(above + gap, below - gap);
                }
            }
        }
    }
}
