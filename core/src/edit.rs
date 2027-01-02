//! Editing operations. Each works on a [`Struct`] directly; undo is a matter
//! of keeping the structure from before (see [`History`]).

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};

use crate::geom::{Rect, Vec2, v2};
use crate::haptic::{AttachmentGroup, Haptic, HapticEnd};
use crate::model::*;
use crate::monomers::{Link, LinkEnd};
use crate::scene::{Color, Item};
use crate::topology::{Topology, ValenceMode};

pub type Selection = BTreeSet<Item>;

/// How close things must be to act on each other, in bond lengths.
pub const REACH: f64 = 0.4;

/// One end of a new bond: an atom that exists, or one to make.
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)] // short-lived, never stored in bulk
pub enum End {
    Atom(Id),
    New(Atom),
}

/// What dropping a selection would join, as moved to staying.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Merge {
    pub atoms: BTreeMap<Id, Id>,
    pub bonds: BTreeMap<Id, Id>,
}

impl Merge {
    pub fn is_empty(&self) -> bool {
        self.atoms.is_empty() && self.bonds.is_empty()
    }
}

/// A structure to stamp, with the atom and bond it attaches by.
#[derive(Debug, Clone, Default)]
pub struct Template {
    pub name: String,
    pub group: String,
    pub mol: Struct,
    pub atom: Option<Id>,
    pub bond: Option<Id>,
}

impl Template {
    /// Angle from the attachment atom to the middle of the template.
    fn angle(&self) -> f64 {
        self.atom.map_or(0.0, |a| (self.center() - self.mol.pos(a)).angle())
    }
    pub fn center(&self) -> Vec2 {
        middle(self.mol.atoms.values().map(|a| a.pos)).unwrap_or_default()
    }
}

fn middle(points: impl Iterator<Item = Vec2>) -> Option<Vec2> {
    let (sum, n) = points.fold((Vec2::default(), 0), |(s, n), p| (s + p, n + 1));
    (n > 0).then(|| sum * (1.0 / f64::from(n)))
}

/// Which side of a line a point is on: 1, -1 or 0.
fn side(a: Vec2, b: Vec2, p: Vec2) -> f64 {
    let c = (a - b).cross(p - b);
    if c > 0.0 {
        1.0
    } else if c < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// Copy the drawing attributes of one atom onto another, keeping its place.
fn take_attributes(to: &mut Atom, from: &Atom) {
    let from = from.clone();
    *to = Atom {
        pos: to.pos,
        z: to.z,
        rgroup: to.rgroup,
        stereo_label: from.stereo_label.or(to.stereo_label.take()),
        stereo_parity: to.stereo_parity,
        ..from
    };
}

impl Struct {
    fn neighbors(&self, atom: Id) -> Vec<Id> {
        let of = self.bonds.values().filter(|b| b.begin == atom || b.end == atom);
        of.map(|b| b.other(atom)).collect()
    }

    /// Where a new bond from an atom goes, and the atom already there, if any.
    pub fn new_bond_end(&self, atom: Id, kind: BondKind) -> (Option<Id>, Vec2) {
        let pos = self.pos(atom);
        let near = self.neighbors(atom);
        let previous = near.first().and_then(|n| self.bond_between(atom, *n));
        let previous = previous.and_then(|b| self.bonds.get(b)).map_or(kind, |b| b.kind);
        let mut dirs: Vec<Vec2> =
            near.iter().map(|n| self.pos(*n) - pos).filter(|v| v.len() >= 0.1).collect();
        dirs.sort_by(|a, b| a.angle().total_cmp(&b.angle()));
        let angle = match dirs[..] {
            [] => 0.0,
            [d] if straight(previous, kind) => d.angle() + PI,
            [d] => d.angle() + self.zigzag(atom, near[0]) * TAU / 3.0,
            _ => {
                let gap = |i: usize| {
                    let a = dirs[i].angle_to(dirs[(i + 1) % dirs.len()]);
                    if a < 0.0 { a + TAU } else { a }
                };
                let widest =
                    (0..dirs.len()).fold(0, |best, i| if gap(i) > gap(best) { i } else { best });
                dirs[widest].angle() + gap(widest) / 2.0
            }
        };
        let end = pos + Vec2::from_angle(angle);
        (self.atom_at(end, 0.1, &BTreeSet::new()), end)
    }

    /// Turn direction that continues a chain past `near` as a zigzag.
    fn zigzag(&self, atom: Id, near: Id) -> f64 {
        let center = self.pos(near);
        let from = (self.pos(atom) - center).angle();
        let angles: Vec<f64> = self
            .neighbors(near)
            .into_iter()
            .filter(|n| *n != atom && self.pos(*n).dist(center) >= 0.1)
            .map(|n| ((self.pos(n) - center).angle() - from).rem_euclid(TAU))
            .collect();
        if !angles.is_empty() && angles.iter().all(|a| *a <= 1.01 * PI) { 1.0 } else { -1.0 }
    }

    pub fn atom_at(&self, p: Vec2, reach: f64, except: &BTreeSet<Id>) -> Option<Id> {
        self.atoms
            .iter()
            .filter(|(id, _)| !except.contains(id))
            .map(|(id, a)| (a.pos.dist(p), id))
            .filter(|(d, _)| *d < reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// Put atoms into the S-groups another atom is in.
    pub(crate) fn join_groups(&mut self, atoms: &[Id], of: Id) {
        for g in self.sgroups.values_mut().filter(|g| g.atoms.contains(&of)) {
            let fixed = matches!(g.context.as_deref(), Some("Atom" | "Bond" | "Group"));
            if g.kind == SGroupKind::Data && fixed || g.is_contracted() {
                continue;
            }
            for a in atoms {
                if !g.atoms.contains(a) {
                    g.atoms.push(*a);
                }
            }
        }
    }

    pub fn add_atom(&mut self, atom: Atom) -> Id {
        self.atoms.add(atom)
    }

    /// Add a bond like `like` between two ends. Returns begin, end and bond.
    pub fn add_bond(&mut self, begin: End, end: End, like: &Bond) -> (Id, Id, Id) {
        let group = [&begin, &end].iter().find_map(|e| match e {
            End::Atom(a) => self.atoms.get(*a)?.rgroup,
            End::New(_) => None,
        });
        let (old_begin, old_end) = (known(&begin), known(&end));
        let mut place = |e: End| match e {
            End::Atom(a) => a,
            End::New(a) => self.atoms.add(Atom { rgroup: group, ..a }),
        };
        let (a, b) = (place(begin), place(end));
        match (old_begin, old_end) {
            (Some(old), None) => self.join_groups(&[b], old),
            (None, Some(old)) => self.join_groups(&[a], old),
            _ => {}
        }
        self.haptics.retain(|_, h| !h.joins(HapticEnd::Atom(a), HapticEnd::Atom(b)));
        let bond = match self.bond_between(a, b) {
            Some(existing) => {
                let new = Bond { begin: a, end: b, ..like.clone() };
                *self.bonds.get_mut(existing).expect("just found") = new;
                existing
            }
            None => self.bonds.add(Bond { begin: a, end: b, ..like.clone() }),
        };
        self.same_rgroup(a);
        self.update_stereo(&[a, b]);
        (a, b, bond)
    }

    /// Make a component belong to the R-group of one of its atoms.
    fn same_rgroup(&mut self, atom: Id) {
        let group = self.atoms.get(atom).and_then(|a| a.rgroup);
        if group.is_none() && self.atoms.values().all(|a| a.rgroup.is_none()) {
            return;
        }
        for id in self.component_of(atom) {
            if let Some(a) = self.atoms.get_mut(id) {
                a.rgroup = group;
            }
        }
        self.drop_empty_rgroups();
    }

    /// Forget R-groups that have lost their last fragment.
    pub fn drop_empty_rgroups(&mut self) {
        let used: BTreeSet<u32> = self.atoms.values().filter_map(|a| a.rgroup).collect();
        self.rgroups.retain(|n, _| used.contains(n));
        for g in self.rgroups.values_mut() {
            if !used.contains(&g.if_then) {
                g.if_then = 0;
            }
        }
    }

    /// Label the stereo centers that wedge bonds make, and unlabel the rest,
    /// in the components of the given atoms.
    pub fn update_stereo(&mut self, touched: &[Id]) {
        let any = self.bonds.values().any(|b| b.stereo != BondStereo::None)
            || self.atoms.values().any(|a| a.stereo_label.is_some());
        if !any {
            return;
        }
        let mut atoms = BTreeSet::new();
        for a in touched {
            if !atoms.contains(a) {
                atoms.extend(self.component_of(*a));
            }
        }
        let t = Topology::new(self, ValenceMode::Default);
        let degree = |a: Id| t.neighbors(a).len();
        let mut parity: BTreeMap<Id, i32> = BTreeMap::new();
        for b in
            self.bonds.values().filter(|b| b.stereo != BondStereo::None && atoms.contains(&b.begin))
        {
            let even_h = t.info(b.begin).implicit_h % 2 == 0;
            let dead_end = match degree(b.end) {
                1 => true,
                2 => t.neighbors(b.end).iter().any(|h| {
                    let far = t.half_bonds[*h].end;
                    far != b.begin && degree(far) == 1
                }),
                _ => false,
            };
            if degree(b.begin) == 1 || (degree(b.begin) == 2 && even_h && dead_end) {
                continue;
            }
            parity.entry(b.begin).or_insert(match b.stereo {
                BondStereo::Up => 1,
                BondStereo::Down => 2,
                BondStereo::Either => 3,
                _ => 0,
            });
        }
        // Without wedges, depth may tell what centers are like.
        let by_depth = parity.is_empty() && self.has_depth(&atoms);
        for id in atoms {
            let Some(a) = self.atoms.get_mut(id) else {
                continue;
            };
            match parity.get(&id) {
                None if by_depth && degree(id) > 2 => {}
                Some(p) => {
                    a.stereo_label.get_or_insert_with(|| "abs".into());
                    a.stereo_parity = *p;
                }
                None => {
                    a.stereo_label = None;
                    a.stereo_parity = 0;
                }
            }
        }
    }

    /// Click on a bond with a bond tool: change it, or turn or cycle it when it
    /// already is of that kind.
    pub fn change_bond(&mut self, id: Id, like: &Bond) {
        let Some(b) = self.bonds.get_mut(id) else {
            return;
        };
        let same = b.kind == like.kind && b.stereo == like.stereo;
        let directed = (like.kind == BondKind::Single && like.stereo != BondStereo::None)
            || like.kind == BondKind::Dative;
        let mut kind = like.kind;
        let mut moved_label = None;
        if same && directed {
            (b.begin, b.end) = (b.end, b.begin);
            moved_label = Some((b.end, b.begin));
        } else if like.kind == BondKind::Single
            && like.stereo == BondStereo::None
            && b.stereo == BondStereo::None
        {
            // The plain bond tool steps through single, double and triple.
            kind = match b.kind {
                BondKind::Single => BondKind::Double,
                BondKind::Double => BondKind::Triple,
                _ => BondKind::Single,
            };
        }
        (b.kind, b.stereo) = (kind, like.stereo);
        b.custom_query = like.custom_query.clone();
        let ends = [b.begin, b.end];
        if let Some((from, to)) = moved_label {
            let label = self.atoms.get_mut(from).and_then(|a| a.stereo_label.take());
            if let Some(a) = self.atoms.get_mut(to).filter(|_| label.is_some()) {
                a.stereo_label = label;
            }
        }
        self.update_stereo(&ends);
    }

    /// Turn a bond around, for which end a wedge starts from.
    pub fn turn_bond(&mut self, id: Id) {
        if let Some(like) = self.bonds.get(id).filter(|b| b.has_direction()).cloned() {
            self.change_bond(id, &like);
        }
    }

    /// Put a color behind atoms and bonds, or take it away.
    pub fn highlight(&mut self, sel: &Selection, color: Option<Color>) {
        for item in sel.iter().filter(|i| matches!(i, Item::Atom(_) | Item::Bond(_))) {
            match color {
                Some(color) => drop(self.highlights.insert(*item, color)),
                None => drop(self.highlights.remove(item)),
            }
        }
    }

    /// Give atoms another element or label, dropping what belonged to the old one.
    pub fn set_label(&mut self, id: Id, like: &Atom) {
        if !self.label_fits_haptics(id, &like.label) {
            return;
        }
        if let Some(a) = self.atoms.get_mut(id) {
            a.label = like.label.clone();
            a.atom_list = like.atom_list.clone();
            a.rglabel = like.rglabel;
            a.alias = None;
        }
        self.update_stereo(&[id]);
    }

    /// Two bonds with new carbons, in the widest gap between the bonds there are.
    pub fn add_two_methyls(&mut self, atom: Id) {
        let pos = self.pos(atom);
        let near = self.neighbors(atom);
        let mut angles: Vec<f64> = near.iter().map(|n| (self.pos(*n) - pos).angle()).collect();
        if angles.is_empty() {
            angles.push(PI / 2.0);
        }
        angles.sort_by(f64::total_cmp);
        let next = angles.iter().skip(1).copied().chain([angles[0] + TAU]);
        let gaps = angles.iter().zip(next).map(|(a, b)| (b - a, *a));
        let (gap, from) = gaps.max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((TAU, 0.0));
        let single = Bond::new(0, 0, BondKind::Single, BondStereo::None);
        for third in [1.0, 2.0] {
            let end = pos + Vec2::from_angle(from + gap * third / 3.0);
            self.add_bond(End::Atom(atom), End::New(Atom::new("C", end)), &single);
        }
    }

    /// A zigzag chain of `n` single bonds. Returns the atoms in order.
    pub fn add_chain(&mut self, start: End, at: Vec2, angle: f64, n: usize) -> Vec<Id> {
        let (dx, dy) = ((PI / 6.0).cos(), (PI / 6.0).sin());
        let first = match start {
            End::Atom(a) => a,
            End::New(a) => self.atoms.add(a),
        };
        let mut out = vec![first];
        let single = Bond::new(0, 0, BondKind::Single, BondStereo::None);
        for i in 0..n {
            let step = v2(dx * (i + 1) as f64, if i % 2 == 1 { 0.0 } else { dy });
            let atom = Atom::new("C", at + step.rotate(angle));
            let from = End::Atom(out[i]);
            out.push(self.add_bond(from, End::New(atom), &single).1);
        }
        out
    }

    // ---- templates ----

    /// Stamp a template on empty canvas. Returns the new atoms.
    pub fn stamp(&mut self, t: &Template, at: Vec2, angle: f64) -> Vec<Id> {
        let center = t.center();
        let mut mol = t.mol.clone();
        mol.atoms.values_mut().for_each(|a| a.pos = (a.pos - center).rotate(angle) + at);
        self.merge(&mol).into_values().collect()
    }

    /// Attach a template to an atom, either sharing the atom or through a new
    /// bond. `angle` is the direction it points in, if the user chose one.
    pub fn stamp_on_atom(
        &mut self,
        t: &Template,
        atom: Id,
        angle: Option<f64>,
        extra_bond: bool,
    ) -> Vec<Id> {
        let Some(attach) = t.atom.filter(|a| t.mol.atoms.contains(*a)) else {
            return Vec::new();
        };
        let from = self.pos(atom);
        let free = |s: &Struct| (s.new_bond_end(atom, BondKind::Single).1 - from).angle();
        let angle = angle.unwrap_or_else(|| free(self));
        let on = if extra_bond {
            let new = Atom::new("C", from + Vec2::from_angle(angle));
            let single = Bond::new(0, 0, BondKind::Single, BondStereo::None);
            self.add_bond(End::Atom(atom), End::New(new), &single).1
        } else {
            atom
        };
        let (origin, turn) = (t.mol.pos(attach), angle - t.angle());
        let at = self.pos(on);
        let place = |p: Vec2| (p - origin).rotate(turn) + at;
        self.graft(t, &BTreeMap::from([(attach, on)]), &place, atom)
    }

    /// Fuse a template to a bond. `flip` puts it on the other side.
    pub fn stamp_on_bond(&mut self, t: &Template, bond: Id, flip: bool) -> Vec<Id> {
        let Some(tb) = t.bond.and_then(|b| t.mol.bonds.get(b)).cloned() else {
            return Vec::new();
        };
        let Some(b) = self.bonds.get(bond).cloned() else {
            return Vec::new();
        };
        let ends = if flip { (b.end, b.begin) } else { (b.begin, b.end) };
        let map = BTreeMap::from([(tb.begin, ends.0), (tb.end, ends.1)]);
        let (a, z) = (self.pos(ends.0), self.pos(ends.1));
        let (ta, tz) = (t.mol.pos(tb.begin), t.mol.pos(tb.end));
        let turn = (z - a).angle() - (tz - ta).angle();
        let scale = z.dist(a) / tz.dist(ta).max(1e-9);
        let place = |p: Vec2| (p - ta).rotate(turn) * scale + a;
        let kinds = self.fusing_kinds(t, bond, &b);
        let kept = if tb.kind.number() > b.kind.number() { tb.kind } else { b.kind };
        let new = self.graft(t, &map, &place, b.begin);
        if let Some(shared) = self.bonds.get_mut(bond) {
            shared.kind = kinds.as_ref().map_or(kept, |k| k.0);
        }
        if let Some((_, doubles)) = kinds {
            for (i, x) in t.mol.bonds.values().enumerate() {
                let find = |a: Id| {
                    let p = place(t.mol.pos(a));
                    map.get(&a).copied().or_else(|| self.atom_at(p, 0.1, &BTreeSet::new()))
                };
                let id = find(x.begin).zip(find(x.end)).and_then(|(a, b)| self.bond_between(a, b));
                if let Some(x) = id.filter(|i| *i != bond).and_then(|i| self.bonds.get_mut(i)) {
                    x.kind = if doubles.contains(&i) { BondKind::Double } else { BondKind::Single };
                }
            }
        }
        new
    }

    /// Bond orders that keep a fused benzene or cyclopentadiene conjugated: that
    /// of the shared bond, and which template bonds become double.
    fn fusing_kinds(&self, t: &Template, id: Id, b: &Bond) -> Option<(BondKind, Vec<usize>)> {
        use BondKind::{Double as D, Single as S};
        let beside = |atom: Id| {
            let others: Vec<Id> = self.bonds_of(atom).into_iter().filter(|x| *x != id).collect();
            match others[..] {
                [x] => self.bonds.get(x).map(|x| x.kind),
                _ => None,
            }
        };
        let around = (beside(b.begin)?, b.kind, beside(b.end)?);
        match (t.name.as_str(), around) {
            ("Benzene", (S, D, S)) => Some((D, vec![2, 4])),
            ("Benzene", (D, S, D)) => Some((S, vec![2, 4])),
            ("Cyclopentadiene", (S, D, S)) => Some((D, vec![3])),
            ("Cyclopentadiene", (D, S, D)) => Some((S, vec![3])),
            ("Cyclopentadiene", (D, S, S)) => Some((S, vec![2, 4])),
            ("Cyclopentadiene", (S, S, S)) => Some((S, vec![1, 3])),
            _ => None,
        }
    }

    /// Whether a template lands on the free side of a bond only when flipped.
    pub fn flips_on(&self, t: &Template, bond: Id, topology: &Topology) -> bool {
        let Some(b) = self.bonds.get(bond) else {
            return false;
        };
        let Some(tb) = t.bond.and_then(|b| t.mol.bonds.get(b)) else {
            return false;
        };
        let ring = topology
            .of_bond
            .get(&bond)
            .and_then(|h| topology.half_bonds[*h].ring.or(topology.half_bonds[*h + 1].ring));
        let atoms: Vec<Id> = match ring {
            Some(r) => {
                let half_bonds = &topology.rings[r].half_bonds;
                half_bonds.iter().map(|h| topology.half_bonds[*h].begin).collect()
            }
            None => self.component_of(b.begin).into_iter().collect(),
        };
        let center = middle(atoms.iter().map(|a| self.pos(*a))).unwrap_or_default();
        let here = side(self.pos(b.begin), self.pos(b.end), center);
        let there = side(t.mol.pos(tb.begin), t.mol.pos(tb.end), t.center());
        (if here == 0.0 { 1.0 } else { here }) * there > 0.0
    }

    /// Whether `p` is on the side of a bond where a flipped template would go.
    pub fn flip_towards(&self, t: &Template, bond: Id, p: Vec2) -> bool {
        let Some(b) = self.bonds.get(bond) else {
            return false;
        };
        let Some(tb) = t.bond.and_then(|b| t.mol.bonds.get(b)) else {
            return false;
        };
        let there = side(t.mol.pos(tb.begin), t.mol.pos(tb.end), t.center());
        side(self.pos(b.begin), self.pos(b.end), p) * there < 0.0
    }

    /// Add a template's atoms, bonds and groups, sharing the atoms in `map`.
    fn graft(
        &mut self,
        t: &Template,
        map: &BTreeMap<Id, Id>,
        place: &dyn Fn(Vec2) -> Vec2,
        near: Id,
    ) -> Vec<Id> {
        let group = self.atoms.get(near).and_then(|a| a.rgroup);
        let mut map = map.clone();
        let mut new = Vec::new();
        let before: BTreeSet<Id> = self.atoms.ids().collect();
        for (id, atom) in t.mol.atoms.iter() {
            let pos = place(atom.pos);
            let shared = map.get(&id).copied().or_else(|| {
                let found = self.atom_at(pos, 0.1, &BTreeSet::new());
                found.filter(|a| before.contains(a))
            });
            let to = match shared {
                Some(a) => {
                    if let Some(old) = self.atoms.get_mut(a) {
                        take_attributes(old, atom);
                    }
                    a
                }
                None => {
                    let a = self.atoms.add(Atom { pos, rgroup: group, ..atom.clone() });
                    new.push(a);
                    a
                }
            };
            map.insert(id, to);
        }
        let single_group = t.mol.sgroups.len() == 1
            && t.mol.sgroups.values().all(|g| g.atoms.len() == t.mol.atoms.len());
        if !single_group {
            self.join_groups(&new, near);
        }
        for b in t.mol.bonds.values() {
            let (begin, end) = (map[&b.begin], map[&b.end]);
            if self.bond_between(begin, end).is_none() {
                self.bonds.add(Bond { begin, end, ..b.clone() });
            }
        }
        for g in t.mol.sgroups.values() {
            let mut g = g.clone();
            g.atoms.iter_mut().for_each(|a| *a = map[a]);
            for p in &mut g.attachment_points {
                p.atom = map[&p.atom];
                p.leaving = p.leaving.and_then(|l| map.get(&l).copied());
            }
            self.sgroups.add(g);
        }
        self.update_stereo(&[near]);
        new
    }

    // ---- joining ----

    /// Atoms and bonds among `moved` that lie on ones that stayed.
    pub fn find_merge(&self, moved: &BTreeSet<Id>) -> Merge {
        let hidden = |a: Id| self.contracted_group_of(a).is_some();
        let mut out = Merge::default();
        let mut taken = BTreeSet::new();
        let center = |b: &Bond| self.pos(b.begin).lerp(self.pos(b.end), 0.5);
        for (id, b) in self.bonds.iter() {
            if !moved.contains(&b.begin) || !moved.contains(&b.end) || hidden(b.begin) {
                continue;
            }
            let near = self
                .bonds
                .iter()
                .filter(|(o, x)| {
                    !moved.contains(&x.begin) && !moved.contains(&x.end) && !taken.contains(o)
                })
                .map(|(o, x)| (center(x).dist(center(b)), o))
                .filter(|(d, _)| *d < REACH)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, other)) = near else { continue };
            let Some(x) = self.bonds.get(other) else {
                continue;
            };
            let (d1, d2) =
                (self.pos(b.end) - self.pos(b.begin), self.pos(x.end) - self.pos(x.begin));
            let angle = d1.angle_to(d2).to_degrees().abs();
            let scale = d1.len() / d2.len().max(1e-9);
            if !(10.0..=170.0).contains(&angle) && (0.8..=1.2).contains(&scale) {
                out.bonds.insert(id, other);
                taken.insert(other);
            }
        }
        let by_bond: BTreeSet<Id> = out
            .bonds
            .iter()
            .flat_map(|(a, b)| [*a, *b])
            .filter_map(|b| self.bonds.get(b))
            .flat_map(|b| [b.begin, b.end])
            .collect();
        let mut used = by_bond.clone();
        used.extend(moved);
        for a in moved.iter().filter(|a| !by_bond.contains(a) && !hidden(**a)) {
            let Some(atom) = self.atoms.get(*a) else {
                continue;
            };
            if let Some(on) = self.atom_at(atom.pos, REACH, &used).filter(|o| !hidden(*o)) {
                out.atoms.insert(*a, on);
                used.insert(on);
            }
        }
        out
    }

    pub fn apply_merge(&mut self, m: &Merge) {
        for (from, to) in &m.atoms {
            self.merge_atoms(*from, *to);
        }
        let mut pairs = Vec::new();
        for (from, to) in &m.bonds {
            if let (Some(b), Some(x)) = (self.bonds.get(*from), self.bonds.get(*to)) {
                let along =
                    (self.pos(b.end) - self.pos(b.begin)).dot(self.pos(x.end) - self.pos(x.begin));
                let (p, q) = if along >= 0.0 { (x.begin, x.end) } else { (x.end, x.begin) };
                pairs.extend([(b.begin, p), (b.end, q)]);
            }
        }
        let mut gone: BTreeMap<Id, Id> = BTreeMap::new();
        for (from, to) in pairs {
            let find = |mut a: Id| {
                while let Some(next) = gone.get(&a) {
                    a = *next;
                }
                a
            };
            let (from, to) = (find(from), find(to));
            if from != to {
                self.merge_atoms(from, to);
                gone.insert(from, to);
            }
        }
    }

    /// Replace atom `to` by `from`, which moves into its place with its bonds.
    pub fn merge_atoms(&mut self, from: Id, to: Id) {
        if from == to || !self.atoms.contains(from) || !self.atoms.contains(to) {
            return;
        }
        if !self.can_merge_haptics(from, to) {
            return;
        }
        self.join_groups(&[from], to);
        let near = self.bonds_of(from);
        let lone_star = near.len() == 1;
        for id in near {
            let Some(b) = self.bonds.remove(id) else {
                continue;
            };
            if b.begin == to || b.end == to {
                continue;
            }
            let swap = |a: Id| if a == from { to } else { a };
            let b = Bond { begin: swap(b.begin), end: swap(b.end), ..b };
            match self.bond_between(b.begin, b.end).and_then(|x| self.bonds.get_mut(x)) {
                Some(x) => *x = Bond { begin: x.begin, end: x.end, ..b },
                None => {
                    self.bonds.add(b);
                }
            }
        }
        let Some(mut atom) = self.atoms.remove(from) else {
            return;
        };
        if lone_star && atom.label == "*" {
            atom.label = "C".into();
        }
        if let Some(old) = self.atoms.get_mut(to) {
            take_attributes(old, &Atom { stereo_label: None, ..atom });
        }
        for g in self.sgroups.values_mut() {
            g.atoms.retain(|a| *a != from);
            for p in &mut g.attachment_points {
                p.atom = if p.atom == from { to } else { p.atom };
            }
        }
        self.merge_haptics(from, to);
        for c in &mut self.unknown_mut().connections {
            c.ends.iter_mut().flatten().filter(|a| **a == from).for_each(|a| *a = to);
        }
        self.same_rgroup(to);
        self.update_stereo(&[to]);
    }

    // ---- whole selections ----

    pub fn select_all(&self) -> Selection {
        let mut out: Selection = self.atoms.ids().map(Item::Atom).collect();
        out.extend(self.bonds.ids().map(Item::Bond));
        out.extend(self.arrows.ids().map(Item::Arrow));
        out.extend(self.multitail_arrows.ids().map(Item::Multitail));
        out.extend(self.pluses.ids().map(Item::Plus));
        out.extend(self.shapes.ids().map(Item::Shape));
        out.extend(self.texts.ids().map(Item::Text));
        out.extend(self.images.ids().map(Item::Image));
        out.extend(self.monomers.ids().map(Item::Monomer));
        out.extend(self.links.ids().map(Item::Link));
        out.extend(self.attachment_groups.ids().map(Item::AttachmentGroup));
        out.extend(self.haptics.ids().map(Item::Haptic));
        out
    }

    /// Atoms a selection moves: those in it, at its bonds' ends and in its
    /// groups. A collapsed group always comes whole.
    pub fn atoms_of(&self, sel: &Selection) -> BTreeSet<Id> {
        let mut out = BTreeSet::new();
        for item in sel {
            match item {
                Item::Atom(a) => out.extend(self.atoms.contains(*a).then_some(*a)),
                Item::Bond(b) => {
                    out.extend(self.bonds.get(*b).into_iter().flat_map(|b| [b.begin, b.end]));
                }
                Item::Haptic(h) => out.extend(self.haptics.get(*h).iter().flat_map(|h| h.atoms())),
                Item::AttachmentGroup(g) => {
                    let group = self.attachment_groups.get(*g);
                    out.extend(group.into_iter().flat_map(|g| g.atoms.clone()));
                }
                Item::SGroup(g) => {
                    out.extend(self.sgroups.get(*g).into_iter().flat_map(|g| g.atoms.clone()));
                }
                _ => {}
            }
        }
        for g in self.sgroups.values().filter(|g| g.is_contracted()) {
            if g.atoms.iter().any(|a| out.contains(a)) {
                out.extend(&g.atoms);
            }
        }
        out
    }

    /// Select these atoms with every bond among them.
    pub fn selection_of(&self, atoms: &BTreeSet<Id>) -> Selection {
        let mut out: Selection = atoms.iter().copied().map(Item::Atom).collect();
        let inside = |b: &Bond| atoms.contains(&b.begin) && atoms.contains(&b.end);
        out.extend(self.bonds.iter().filter(|(_, b)| inside(b)).map(|(id, _)| Item::Bond(id)));
        let held = |g: &Id| {
            let g = self.attachment_groups.get(*g);
            g.is_some_and(|g| g.atoms.iter().all(|a| atoms.contains(a)))
        };
        out.extend(self.attachment_groups.ids().filter(held).map(Item::AttachmentGroup));
        for (id, h) in self.haptics.iter() {
            if h.atoms().all(|a| atoms.contains(&a)) && h.group().iter().all(held) {
                out.insert(Item::Haptic(id));
            }
        }
        out
    }

    /// The atoms that go when a selection is deleted.
    fn atoms_deleted_with(&self, sel: &Selection) -> BTreeSet<Id> {
        // Of a selected group only a collapsed one takes its atoms along.
        let mut atoms: BTreeSet<Id> = BTreeSet::new();
        for item in sel {
            match item {
                Item::Atom(a) => match self.contracted_group_of(*a) {
                    Some(g) => atoms.extend(self.sgroups.get(g).into_iter().flat_map(|g| &g.atoms)),
                    None => atoms.extend([*a]),
                },
                Item::SGroup(g) => {
                    if self.sgroups.get(*g).is_some_and(SGroup::is_contracted) {
                        atoms.extend(self.sgroups.get(*g).into_iter().flat_map(|g| &g.atoms));
                    }
                }
                _ => {}
            }
        }
        atoms
    }

    /// The attachment groups that go because deleting this breaks them up.
    pub fn groups_split(&self, sel: &Selection) -> Vec<Id> {
        let bonds = sel.iter().filter_map(|i| if let Item::Bond(b) = i { Some(*b) } else { None });
        let mut split = self.groups_split_by(&self.atoms_deleted_with(sel), &bonds.collect());
        split.retain(|g| !sel.contains(&Item::AttachmentGroup(*g)));
        split
    }

    pub fn delete(&mut self, sel: &Selection) {
        let atoms = self.atoms_deleted_with(sel);
        let mut touched = Vec::new();
        for g in self.groups_split(sel) {
            self.remove_attachment_group(g);
        }
        for item in sel {
            match item {
                Item::AttachmentGroup(g) => self.remove_attachment_group(*g),
                Item::Haptic(h) => drop(self.haptics.remove(*h)),
                Item::Bond(b) => {
                    touched
                        .extend(self.bonds.remove(*b).into_iter().flat_map(|b| [b.begin, b.end]));
                }
                Item::SGroup(g) | Item::SGroupData(g) => drop(self.sgroups.remove(*g)),
                Item::RGroup(n) => {
                    let of = self.atoms.values_mut().filter(|a| a.rgroup == Some(*n));
                    of.for_each(|a| a.rgroup = None);
                }
                Item::Arrow(i) => drop(self.arrows.remove(*i)),
                Item::Multitail(i) => drop(self.multitail_arrows.remove(*i)),
                Item::Plus(i) => drop(self.pluses.remove(*i)),
                Item::Shape(i) => drop(self.shapes.remove(*i)),
                Item::Text(i) => drop(self.texts.remove(*i)),
                Item::Image(i) => drop(self.images.remove(*i)),
                Item::Monomer(i) => drop(self.monomers.remove(*i)),
                Item::Link(i) => drop(self.links.remove(*i)),
                Item::Atom(_) | Item::Decoration => {}
            }
        }
        self.bonds.retain(|_, b| {
            let keep = !atoms.contains(&b.begin) && !atoms.contains(&b.end);
            if !keep {
                touched.extend([b.begin, b.end]);
            }
            keep
        });
        atoms.iter().for_each(|a| drop(self.atoms.remove(*a)));
        self.tidy_haptics();
        let monomers = &self.monomers;
        self.links.retain(|_, l| {
            l.ends.iter().all(|e| match e {
                LinkEnd::Monomer(m, _) => monomers.contains(*m),
                LinkEnd::Atoms(a) => !a.iter().any(|a| atoms.contains(a)),
            })
        });
        self.sgroups.retain(|_, g| {
            g.atoms.retain(|a| !atoms.contains(a));
            g.attachment_points.retain(|p| !atoms.contains(&p.atom));
            !g.atoms.is_empty()
        });
        touched.retain(|a| self.atoms.contains(*a));
        self.update_stereo(&touched);
        self.drop_empty_rgroups();
    }

    /// Move every point of a selection.
    fn map_selection(&mut self, sel: &Selection, f: &dyn Fn(Vec2) -> Vec2) {
        let atoms = self.atoms_of(sel);
        let arrow = |i: &Item| if let Item::Arrow(a) = i { Some(*a) } else { None };
        let ends = self.ends_after(&atoms, &sel.iter().filter_map(arrow).collect(), f);
        for a in &atoms {
            if let Some(a) = self.atoms.get_mut(*a) {
                a.pos = f(a.pos);
            }
        }
        for (id, g) in self.sgroups.iter_mut() {
            let whole = !g.atoms.is_empty() && g.atoms.iter().all(|a| atoms.contains(a));
            if whole || sel.contains(&Item::SGroupData(id)) {
                g.label_pos = g.label_pos.map(f);
            }
        }
        for item in sel {
            match item {
                Item::Arrow(i) => {
                    if let Some(a) = self.arrows.get_mut(*i) {
                        a.pos = a.pos.map(f);
                    }
                }
                Item::Plus(i) => self.pluses.get_mut(*i).into_iter().for_each(|p| *p = f(*p)),
                Item::Shape(i) => {
                    if let Some(s) = self.shapes.get_mut(*i) {
                        s.pos = s.pos.map(f);
                    }
                }
                Item::Monomer(i) => {
                    if let Some(m) = self.monomers.get_mut(*i) {
                        m.pos = f(m.pos);
                    }
                }
                Item::Text(i) => {
                    if let Some(t) = self.texts.get_mut(*i) {
                        let half = t.size * 0.5;
                        t.pos = f(t.pos + half) - half;
                    }
                }
                Item::Image(i) => {
                    if let Some(m) = self.images.get_mut(*i) {
                        let c = m.rect.center();
                        m.rect = m.rect.translate(f(c) - c);
                    }
                }
                Item::Multitail(i) => {
                    if let Some(m) = self.multitail_arrows.get_mut(*i) {
                        // These arrows only come upright.
                        let c = m.spine[0].lerp(m.spine[1], 0.5);
                        let d = f(c) - c;
                        m.head = m.head + d;
                        m.spine = m.spine.map(|p| p + d);
                        m.tails.iter_mut().for_each(|t| *t = *t + d);
                    }
                }
                _ => {}
            }
        }
        for (held, to) in ends {
            if let Some(a) = self.arrows.get_mut(held.arrow) {
                a.pos[held.end] = to;
            }
        }
    }

    pub fn move_by(&mut self, sel: &Selection, d: Vec2) {
        self.map_selection(sel, &|p| p + d);
    }

    pub fn rotate(&mut self, sel: &Selection, center: Vec2, angle: f64) {
        self.map_selection(sel, &|p| p.rotate_around(center, angle));
    }

    /// Mirror a selection left to right, or top to bottom.
    pub fn flip(&mut self, sel: &Selection, center: Vec2, vertical: bool) {
        let mirror = |p: Vec2| {
            if vertical { v2(p.x, 2.0 * center.y - p.y) } else { v2(2.0 * center.x - p.x, p.y) }
        };
        self.shift_selection(sel, &mirror, true);
    }

    /// Move every point of a selection, which may be mirrored by that.
    pub(crate) fn shift_selection(
        &mut self,
        sel: &Selection,
        f: &dyn Fn(Vec2) -> Vec2,
        mirrored: bool,
    ) {
        let atoms = self.atoms_of(sel);
        // Mirroring reverses which side a curved arrow bends to.
        let mut arrows: BTreeSet<Id> = BTreeSet::new();
        if mirrored {
            let none = BTreeSet::new();
            let ends: Vec<Id> =
                self.ends_after(&atoms, &none, f).into_iter().map(|(h, _)| h.arrow).collect();
            let has_both = |a: &&Id| ends.iter().filter(|e| e == a).count() == 2;
            arrows.extend(ends.iter().filter(has_both));
            arrows.extend(sel.iter().filter_map(|i| match i {
                Item::Arrow(a) => Some(*a),
                _ => None,
            }));
        }
        self.map_selection(sel, f);
        if !mirrored {
            return;
        }
        // What is in front goes to the back, like the wedges.
        for id in &atoms {
            if let Some(a) = self.atoms.get_mut(*id).filter(|a| a.z != 0.0) {
                a.z = -a.z;
            }
        }
        for b in self.bonds.values_mut() {
            let inside = atoms.contains(&b.begin) && atoms.contains(&b.end);
            if inside && b.kind == BondKind::Single {
                b.stereo = b.stereo.mirrored();
            }
        }
        for i in arrows {
            if let Some(a) = self.arrows.get_mut(i) {
                a.height = a.height.map(|h| -h);
            }
        }
    }

    pub fn selection_bounds(&self, sel: &Selection) -> Option<Rect> {
        self.copy(sel).bounds()
    }

    /// The selected part as a structure of its own.
    pub fn copy(&self, sel: &Selection) -> Struct {
        // A bond to a group is not copied without the atoms of that group.
        let mut atoms = self.atoms_of(sel);
        for item in sel {
            if let Item::Haptic(h) = item
                && let Some(g) = self.haptics.get(*h).and_then(Haptic::group)
            {
                atoms.extend(self.atoms_of(&Selection::from([Item::AttachmentGroup(g)])));
            }
        }
        let (mut out, map) = self.subset(&atoms);
        out.attachment_groups = Pool::default();
        out.haptics = Pool::default();
        // A bond that is not selected stays behind unless both its atoms are.
        let kept: Vec<(Id, Id)> = self
            .bonds
            .iter()
            .filter(|(id, b)| {
                let picked = |a| sel.contains(&Item::Atom(a));
                sel.contains(&Item::Bond(*id))
                    || (picked(b.begin) && picked(b.end))
                    || self.contracted_group_of(b.begin).is_some()
                    || self.contracted_group_of(b.end).is_some()
                    || self.sgroups.iter().any(|(g, group)| {
                        sel.contains(&Item::SGroup(g))
                            && group.atoms.contains(&b.begin)
                            && group.atoms.contains(&b.end)
                    })
            })
            .filter_map(|(_, b)| map.get(&b.begin).copied().zip(map.get(&b.end).copied()))
            .collect();
        out.bonds.retain(|_, b| kept.contains(&(b.begin, b.end)));
        for item in sel {
            match item {
                Item::Arrow(i) => copy_item(&self.arrows, *i, &mut out.arrows),
                Item::Multitail(i) => {
                    copy_item(&self.multitail_arrows, *i, &mut out.multitail_arrows);
                }
                Item::Plus(i) => copy_item(&self.pluses, *i, &mut out.pluses),
                Item::Shape(i) => copy_item(&self.shapes, *i, &mut out.shapes),
                Item::Text(i) => copy_item(&self.texts, *i, &mut out.texts),
                Item::Image(i) => copy_item(&self.images, *i, &mut out.images),
                _ => {}
            }
        }
        // Groups and haptic bonds come along when they are selected, with the
        // group a selected bond ends in.
        let bonds: Vec<&Haptic> = self
            .haptics
            .iter()
            .filter(|(id, h)| {
                sel.contains(&Item::Haptic(*id))
                    || h.atoms().all(|a| sel.contains(&Item::Atom(a)))
                        && h.group().iter().all(|g| sel.contains(&Item::AttachmentGroup(*g)))
            })
            .map(|(_, h)| h)
            .collect();
        let mut groups = BTreeMap::new();
        for (id, g) in self.attachment_groups.iter() {
            let wanted = sel.contains(&Item::AttachmentGroup(id))
                || bonds.iter().any(|h| h.group() == Some(id));
            let atoms: Vec<Id> = g.atoms.iter().filter_map(|a| map.get(a).copied()).collect();
            if wanted && atoms.len() == g.atoms.len() {
                groups.insert(id, out.attachment_groups.add(AttachmentGroup { atoms }));
            }
        }
        for h in bonds {
            let end = |e: HapticEnd| match e {
                HapticEnd::Atom(a) => map.get(&a).copied().map(HapticEnd::Atom),
                HapticEnd::Group(g) => groups.get(&g).copied().map(HapticEnd::Group),
            };
            if let [Some(a), Some(b)] = h.ends.map(end) {
                out.haptics.add(Haptic { ends: [a, b] });
            }
        }
        self.copy_monomers(sel, &map, &mut out);
        out
    }

    fn copy_monomers(&self, sel: &Selection, atoms: &BTreeMap<Id, Id>, out: &mut Struct) {
        let mut map = BTreeMap::new();
        let mut templates = BTreeSet::new();
        for (id, m) in self.monomers.iter().filter(|(id, _)| sel.contains(&Item::Monomer(*id))) {
            map.insert(id, out.monomers.add(m.clone()));
            templates.insert(m.template.as_str());
        }
        out.adopt_templates(self, &templates);
        for l in self.links.values() {
            let end = |e: &LinkEnd| match e {
                LinkEnd::Monomer(id, p) => Some(LinkEnd::Monomer(*map.get(id)?, p.clone())),
                LinkEnd::Atoms(a) => {
                    let new: Option<Vec<Id>> = a.iter().map(|a| atoms.get(a).copied()).collect();
                    new.map(LinkEnd::Atoms)
                }
            };
            if let (Some(a), Some(b)) = (end(&l.ends[0]), end(&l.ends[1])) {
                out.links.add(Link { ends: [a, b], value: l.value.clone() });
            }
        }
    }

    /// Add another structure and return a selection of what was added.
    pub fn paste(&mut self, other: &Struct) -> Selection {
        let before = self.select_all();
        self.merge(other);
        self.select_all().difference(&before).copied().collect()
    }

    // ---- groups ----

    /// Put the fragments of these atoms in an R-group, or take them out.
    pub fn set_rgroup(&mut self, atoms: &BTreeSet<Id>, group: Option<u32>) {
        for part in self.components() {
            if part.is_disjoint(atoms) {
                continue;
            }
            for a in part {
                if let Some(a) = self.atoms.get_mut(a) {
                    a.rgroup = group;
                }
            }
        }
        if let Some(n) = group {
            self.rgroups.entry(n).or_default();
        }
        self.drop_empty_rgroups();
    }

    /// Add, or with `id` replace, an S-group.
    pub fn set_sgroup(&mut self, id: Option<Id>, group: SGroup) -> Id {
        if let Some(old) = id.and_then(|id| self.sgroups.get_mut(id)) {
            *old = group;
            return id.unwrap_or_default();
        }
        self.sgroups.add(group)
    }

    /// Add an S-group for a selection. Data groups with a context become one
    /// group for each atom, bond or molecule; a query component always covers
    /// whole molecules.
    pub fn add_sgroups(&mut self, sel: &Selection, like: &SGroup) -> Vec<Id> {
        let atoms = self.atoms_of(sel);
        let context = like.context.as_deref().filter(|_| like.kind == SGroupKind::Data);
        let parts = || self.components().into_iter().filter(|p| !p.is_disjoint(&atoms));
        let sets: Vec<BTreeSet<Id>> = match context {
            _ if like.kind == SGroupKind::QueryComponent => vec![parts().flatten().collect()],
            Some("Atom") => atoms.iter().map(|a| BTreeSet::from([*a])).collect(),
            Some("Bond") => {
                let chosen = |id: Id, b: &Bond| {
                    sel.contains(&Item::Bond(id))
                        || atoms.contains(&b.begin) && atoms.contains(&b.end)
                };
                let bonds = self.bonds.iter().filter(|(id, b)| chosen(*id, b));
                bonds.map(|(_, b)| BTreeSet::from([b.begin, b.end])).collect()
            }
            Some("Fragment") => parts().collect(),
            Some("Group") => parts().map(|p| p.intersection(&atoms).copied().collect()).collect(),
            _ => vec![atoms],
        };
        let group = |set: BTreeSet<Id>| SGroup { atoms: set.into_iter().collect(), ..like.clone() };
        let groups = sets.into_iter().filter(|s| !s.is_empty()).map(group).collect::<Vec<_>>();
        groups.into_iter().map(|g| self.sgroups.add(g)).collect()
    }

    /// The context a data group of this selection most likely has.
    pub fn context_of(&self, sel: &Selection) -> &'static str {
        let atoms = self.atoms_of(sel);
        let parts: Vec<_> =
            self.components().into_iter().filter(|p| !p.is_disjoint(&atoms)).collect();
        let bonds =
            self.bonds.values().filter(|b| atoms.contains(&b.begin) && atoms.contains(&b.end));
        match (atoms.len(), parts.len(), bonds.count()) {
            (0 | 1, ..) => "Atom",
            (_, 2.., _) => "Multifragment",
            (n, _, _) if parts[0].len() == n => "Fragment",
            (_, _, 1) => "Bond",
            _ => "Group",
        }
    }

    /// Whether a new S-group of these atoms would partly overlap another.
    pub fn sgroup_overlaps(&self, atoms: &BTreeSet<Id>, kind: &SGroupKind) -> bool {
        *kind != SGroupKind::Data
            && self.sgroups.values().filter(|g| g.kind != SGroupKind::Data).any(|g| {
                let other: BTreeSet<Id> = g.atoms.iter().copied().collect();
                !other.is_disjoint(atoms) && !other.is_superset(atoms) && !other.is_subset(atoms)
            })
    }

    pub fn set_expanded(&mut self, group: Id, expanded: bool) {
        if let Some(g) = self.sgroups.get_mut(group).filter(|g| g.kind == SGroupKind::Superatom) {
            g.expanded = Some(expanded);
        }
    }

    /// The lowest mapping number not in use.
    pub fn next_mapping(&self) -> i32 {
        self.atoms.values().map(|a| a.aam).max().unwrap_or(0).saturating_add(1)
    }
}

fn copy_item<T: Clone>(from: &Pool<T>, id: Id, to: &mut Pool<T>) {
    if let Some(item) = from.get(id) {
        to.add(item.clone());
    }
}

fn known(e: &End) -> Option<Id> {
    match e {
        End::Atom(a) => Some(*a),
        End::New(_) => None,
    }
}

/// Whether two bonds at an atom make it linear.
fn straight(previous: BondKind, kind: BondKind) -> bool {
    use BondKind::{Double, Single, Triple};
    matches!(
        (previous, kind),
        (Double, Double) | (Triple, Triple) | (Single, Triple) | (Triple, Single)
    )
}

/// Undo and redo, by keeping whole structures, which share what is the same.
#[derive(Debug, Clone, Default)]
pub struct History {
    past: Vec<Struct>,
    future: Vec<Struct>,
}

impl History {
    const LIMIT: usize = 128;

    /// Remember `before`, unless nothing changed.
    pub fn record(&mut self, before: Struct, now: &mut Struct) -> bool {
        if before == *now {
            return false;
        }
        now.share(&before);
        self.past.push(before);
        if self.past.len() > Self::LIMIT {
            self.past.remove(0);
        }
        self.future.clear();
        true
    }
    pub fn undo(&mut self, now: &mut Struct) -> bool {
        step(&mut self.past, &mut self.future, now)
    }
    pub fn redo(&mut self, now: &mut Struct) -> bool {
        step(&mut self.future, &mut self.past, now)
    }
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
    pub fn clear(&mut self) {
        *self = History::default();
    }
}

fn step(from: &mut Vec<Struct>, to: &mut Vec<Struct>, now: &mut Struct) -> bool {
    match from.pop() {
        Some(s) => {
            to.push(std::mem::replace(now, s));
            true
        }
        None => false,
    }
}
