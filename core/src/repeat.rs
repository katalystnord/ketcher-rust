//! Repeating units of polymers: brackets that sit on the two bonds they cut.
//! Ketcher itself only draws a box around the atoms.

use std::collections::BTreeSet;

use crate::geom::{Vec2, dist_to_segment, v2};
use crate::model::{Brackets, Id, SGroup, SGroupKind, Struct};

pub const NO_UNIT: &str = "These two bonds do not enclose a repeating unit.";
pub const OVERLAP: &str = "Partial S-group overlapping is not allowed.";

/// How tall the brackets on bonds are, in bond lengths: the first that keeps
/// clear of other atoms, or else the last.
const HEIGHTS: [f64; 3] = [1.5, 1.2, 0.9];
/// How near an atom may be to a bracket.
const CLEAR: f64 = 0.35;

/// One bracket of a pair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bracket {
    /// Its middle, on the bond it cuts.
    pub at: Vec2,
    /// Away from the unit, of length 1.
    pub out: Vec2,
    pub height: f64,
}

/// A bracket under the pointer, to be taken along.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grip {
    pub group: Id,
    /// The bond it sits on.
    pub bond: Id,
    pub at: Vec2,
    /// Whether this is where it crosses that bond.
    pub is_at_bond: bool,
}

/// How near a bracket the pointer has to be.
pub const REACH: f64 = 0.25;
/// Bonds to try, the nearest first, for a place that a bracket can go to.
const TRIED: usize = 20;

impl Bracket {
    /// Its two ends, the lower one first. Of a lying one that is the right one.
    pub fn ends(&self) -> [Vec2; 2] {
        let along = self.out.turn_left() * (0.5 * self.height);
        let (a, b) = (self.at + along, self.at - along);
        let is_first = if (a.y - b.y).abs() > 1e-6 { a.y > b.y } else { a.x > b.x };
        if is_first { [a, b] } else { [b, a] }
    }
}

impl SGroup {
    /// Whether this kind of group is drawn with brackets that can be placed.
    pub fn has_brackets(&self) -> bool {
        use SGroupKind::{Copolymer, Generic, Multiple, Sru};
        matches!(self.kind, Copolymer | Generic | Multiple | Sru)
    }
}

fn is_crossing(atoms: &BTreeSet<Id>, b: &crate::model::Bond) -> bool {
    atoms.contains(&b.begin) != atoms.contains(&b.end)
}

impl Struct {
    /// Where an atom is seen: those of a collapsed group are all in one place.
    pub(crate) fn seen_pos(&self, atom: Id) -> Vec2 {
        let group = self.contracted_group_of(atom).and_then(|g| self.sgroups.get(g));
        group.map_or_else(|| self.pos(atom), |g| self.contracted_pos(g))
    }

    /// The bonds that lead out of these atoms, each as the atom inside and the
    /// one outside.
    fn ways_out(&self, atoms: &BTreeSet<Id>) -> Vec<[Id; 2]> {
        let way = |b: &crate::model::Bond| match [b.begin, b.end].map(|a| atoms.contains(&a)) {
            [true, false] => Some([b.begin, b.end]),
            [false, true] => Some([b.end, b.begin]),
            _ => None,
        };
        self.bonds.values().filter_map(way).collect()
    }

    /// Whether brackets on bonds can go around these atoms.
    pub fn is_unit(&self, atoms: &BTreeSet<Id>) -> bool {
        self.ways_out(atoms).len() == 2
    }

    /// The atoms between two bonds. Of the two parts of a ring, the smaller.
    pub fn unit_between(&self, a: Id, b: Id) -> Option<BTreeSet<Id>> {
        self.unit_with(a, b, None)
    }

    /// The same, but of a ring the part with this atom.
    fn unit_with(&self, a: Id, b: Id, wanted: Option<Id>) -> Option<BTreeSet<Id>> {
        if a == b {
            return None;
        }
        let cut = [self.bonds.get(a)?, self.bonds.get(b)?].map(|b| [b.begin, b.end]);
        let part_of = |start: Id| {
            let (mut part, mut todo) = (BTreeSet::new(), vec![start]);
            while let Some(atom) = todo.pop() {
                if !part.insert(atom) {
                    continue;
                }
                for (_, bond) in self.bonds.iter().filter(|(id, _)| *id != a && *id != b) {
                    if bond.begin == atom {
                        todo.push(bond.end);
                    } else if bond.end == atom {
                        todo.push(bond.begin);
                    }
                }
            }
            part
        };
        // Each bond has one end in the unit and one outside.
        let is_cut = |part: &BTreeSet<Id>| {
            cut.iter().all(|ends| ends.iter().filter(|e| part.contains(e)).count() == 1)
        };
        cut[0].map(part_of).into_iter().filter(is_cut).min_by_key(|part| {
            let is_other = wanted.is_some_and(|atom| !part.contains(&atom));
            (is_other, part.len())
        })
    }

    /// The bracket of a unit that is here, and how far away. Two units may have
    /// one at the same place: then it is that of the unit on this side. Where it
    /// crosses its bond, that may have to be reached beside it.
    pub fn grip(&self, p: Vec2, reach_at_bond: f64) -> Option<(f64, Grip)> {
        let mut best: Option<(f64, Grip)> = None;
        for (group, g) in self.sgroups.iter().filter(|(_, g)| !g.is_contracted()) {
            let Some(pair) = self.brackets_of(g) else { continue };
            let atoms: BTreeSet<Id> = g.atoms.iter().copied().collect();
            for b in pair {
                let is_at_bond = b.at.dist(p) < REACH;
                let [a, z] = b.ends();
                let away = dist_to_segment(p, a, z);
                let behind = if (p - b.at).dot(b.out) > 0.0 { 1e-3 } else { 0.0 };
                if away >= if is_at_bond { reach_at_bond } else { REACH }
                    || best.is_some_and(|best| away + behind >= best.0)
                    || !self.is_unit(&atoms)
                {
                    continue;
                }
                let off = |b2: &crate::model::Bond| {
                    self.seen_pos(b2.begin).lerp(self.seen_pos(b2.end), 0.5).dist(b.at)
                };
                let cut = self.bonds.iter().filter(|(_, b)| is_crossing(&atoms, b));
                let bond = cut.min_by(|(_, a), (_, b)| off(a).total_cmp(&off(b)));
                if let Some((bond, _)) = bond {
                    best = Some((away + behind, Grip { group, bond, at: b.at, is_at_bond }));
                }
            }
        }
        best
    }

    /// Take a bracket to the bond nearest to here that it can sit on, which may
    /// be the one where it is.
    pub fn drag_bracket(&mut self, grip: Grip, to: Vec2) {
        let off = |b: &crate::model::Bond| self.pos(b.begin).lerp(self.pos(b.end), 0.5).dist(to);
        let mut bonds: Vec<(f64, Id)> = self.bonds.iter().map(|(id, b)| (off(b), id)).collect();
        bonds.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, bond) in bonds.into_iter().take(TRIED) {
            if bond == grip.bond || self.move_bracket(grip.group, grip.bond, bond).is_ok() {
                return;
            }
        }
    }

    /// Take the bracket of a unit from one bond to another.
    pub fn move_bracket(&mut self, group: Id, from: Id, to: Id) -> Result<(), &'static str> {
        let g = self.sgroups.get(group).ok_or(NO_UNIT)?;
        let (kind, atoms) = (g.kind.clone(), g.atoms.iter().copied().collect());
        let atoms: BTreeSet<Id> = atoms;
        let mut others = self.bonds.iter().filter(|(id, b)| *id != from && is_crossing(&atoms, b));
        let (Some((other, b)), None) = (others.next(), others.next()) else {
            return Err(NO_UNIT);
        };
        let inside = if atoms.contains(&b.begin) { b.begin } else { b.end };
        let mut unit = self.unit_with(other, to, Some(inside)).ok_or(NO_UNIT)?;
        unit.extend(self.ions_kept(&atoms, &unit));
        // The group itself is not in its own way.
        let mut rest = self.clone();
        rest.sgroups.remove(group);
        if rest.sgroup_overlaps(&unit, &kind) {
            return Err(OVERLAP);
        }
        if let Some(g) = self.sgroups.get_mut(group) {
            g.atoms = unit.into_iter().collect();
        }
        Ok(())
    }

    /// Put brackets of this shape around a repeating unit. One that is there
    /// already only changes its shape.
    pub fn add_unit(&mut self, atoms: &BTreeSet<Id>, shape: Brackets) {
        // Ions in it do not make it another one.
        let molecules = self.molecules();
        let bonded = |a: &Id| molecules.iter().any(|m| m.contains(a) && !m.is_disjoint(atoms));
        let same = |g: &&mut SGroup| {
            let chain: BTreeSet<Id> = g.atoms.iter().copied().filter(|a| bonded(a)).collect();
            g.kind == SGroupKind::Sru && chain == *atoms
        };
        if let Some(g) = self.sgroups.values_mut().find(same) {
            g.brackets = Some(shape);
            return;
        }
        let group = SGroup::new(SGroupKind::Sru, atoms.iter().copied().collect());
        self.sgroups.add(SGroup { brackets: Some(shape), ..group });
    }

    /// The brackets of a group that has a shape for them: on the two bonds that
    /// lead out of it, or left and right of its atoms when it has not got two.
    pub fn brackets_of(&self, g: &SGroup) -> Option<[Bracket; 2]> {
        if g.brackets.is_none() || !g.has_brackets() {
            return None;
        }
        let ways = self.ways_out(&g.atoms.iter().copied().collect());
        if let [a, b] = ways[..] {
            let ends = [a, b].map(|w| w.map(|atom| self.seen_pos(atom)));
            let middle = ends.map(|[inside, outside]| inside.lerp(outside, 0.5));
            let axis = (middle[1] - middle[0]).normalized();
            // Both stand across the chain, unless it turns back on itself.
            let bracket = |i: usize, along: Vec2| {
                let bond = (ends[i][1] - ends[i][0]).normalized();
                let out = if along.dot(bond) < 0.5 { bond } else { along };
                Bracket { at: middle[i], out, height: HEIGHTS[0] }
            };
            let mut pair = [bracket(0, axis * -1.0), bracket(1, axis)];
            for height in HEIGHTS {
                pair.iter_mut().for_each(|b| b.height = height);
                if pair.iter().zip([a, b]).all(|(b, ends)| self.is_clear(b, ends)) {
                    break;
                }
            }
            return Some(pair);
        }
        let r = self.atom_bounds(g.atoms.iter().copied())?.expand(0.35, 0.55);
        let side = |x: f64, out: f64| Bracket {
            at: v2(x, r.center().y),
            out: v2(out, 0.0),
            height: r.height(),
        };
        Some([side(r.min.x, -1.0), side(r.max.x, 1.0)])
    }

    /// Whether no atom but those of its own bond is in the way of a bracket.
    fn is_clear(&self, b: &Bracket, bond: [Id; 2]) -> bool {
        let [p, q] = b.ends();
        let mut others = self.atoms.iter().filter(|(id, _)| !bond.contains(id));
        others.all(|(_, a)| dist_to_segment(a.pos, p, q) > CLEAR)
    }

    /// Take over the shapes of brackets from the same drawing before Indigo
    /// had it, which does not hand them back.
    pub fn keep_brackets(&mut self, before: &Struct) {
        let shaped = |s: &Struct| s.sgroups.values().filter(|g| g.has_brackets()).count();
        if shaped(before) != shaped(self) {
            return;
        }
        let old = before.sgroups.values().filter(|g| g.has_brackets());
        let new = self.sgroups.values_mut().filter(|g| g.has_brackets());
        for (new, old) in new.zip(old) {
            if new.kind == old.kind && new.brackets.is_none() {
                new.brackets = old.brackets;
            }
        }
    }
}
