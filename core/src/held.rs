//! Curved arrows, as mechanisms are drawn with, hold on to the atom or bond
//! that they start or end at. Nothing is kept about that: an end that is near
//! one is held by it, so files stay as they are.

use std::collections::{BTreeMap, BTreeSet};

use crate::geom::Vec2;
use crate::model::{Id, Struct};
use crate::scene::Item;

/// How near the end of an arrow has to be to an atom, or the middle of a bond.
const REACH: f64 = 0.45;

/// An end of a curved arrow with the atom or bond that has it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    pub arrow: Id,
    pub end: usize,
    pub by: Item,
}

impl Struct {
    /// The atom or bond that the end of a curved arrow would hold on to here.
    pub fn holder_at(&self, p: Vec2) -> Option<Item> {
        let atoms = self.atoms.ids().map(Item::Atom);
        let near = atoms.chain(self.bonds.ids().map(Item::Bond));
        let near = near.filter_map(|i| Some((self.hold(i)?.dist(p), i)));
        near.filter(|(d, _)| *d < REACH).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, i)| i)
    }

    /// The point of an atom or bond that arrows hold on to.
    pub fn hold(&self, item: Item) -> Option<Vec2> {
        match item {
            Item::Atom(a) => self.atoms.contains(a).then(|| self.seen_pos(a)),
            Item::Bond(b) => {
                let b = self.bonds.get(b)?;
                Some(self.seen_pos(b.begin).lerp(self.seen_pos(b.end), 0.5))
            }
            _ => None,
        }
    }

    /// Where the end of a curved arrow goes that is let go here: on the middle
    /// of a bond, but beside an atom, whose label it must not cover.
    pub fn arrow_spot(&self, p: Vec2) -> Vec2 {
        match self.holder_at(p) {
            Some(bond @ Item::Bond(_)) => self.hold(bond).unwrap_or(p),
            _ => p,
        }
    }

    pub fn held(&self) -> Vec<Held> {
        let arcs = self.arrows.iter().filter(|(_, a)| a.mode.is_arc());
        let ends = arcs.flat_map(|(arrow, a)| {
            a.pos.into_iter().enumerate().map(move |(end, p)| (arrow, end, p))
        });
        let held = |(arrow, end, p)| Some(Held { arrow, end, by: self.holder_at(p)? });
        ends.filter_map(held).collect()
    }

    fn atoms_holding(&self, h: &Held) -> Vec<Id> {
        match h.by {
            Item::Atom(a) => vec![a],
            Item::Bond(b) => self.bonds.get(b).map_or(vec![], |b| vec![b.begin, b.end]),
            _ => vec![],
        }
    }

    /// Where the ends of arrows go when these atoms are moved. Of an arrow that
    /// is moved with them, the end at something else stays there.
    pub(crate) fn ends_after(
        &self,
        atoms: &BTreeSet<Id>,
        arrows: &BTreeSet<Id>,
        f: &dyn Fn(Vec2) -> Vec2,
    ) -> Vec<(Held, Vec2)> {
        let held = self.held();
        let is_moved = |h: &Held| self.atoms_holding(h).iter().any(|a| atoms.contains(a));
        let mut out = Vec::new();
        for h in &held {
            let Some(p) = self.arrows.get(h.arrow).map(|a| a.pos[h.end]) else { continue };
            let holding = self.atoms_holding(h);
            let moved = holding.iter().filter(|a| atoms.contains(a)).count();
            let taken = arrows.contains(&h.arrow);
            if moved == holding.len() {
                if !taken {
                    out.push((*h, f(p)));
                }
            } else if moved > 0 {
                // One atom of a bond moves its middle half as far.
                let shift = |a: &&Id| f(self.seen_pos(**a)) - self.seen_pos(**a);
                let shift = holding.iter().filter(|a| atoms.contains(a)).map(|a| shift(&a));
                out.push((*h, shift.fold(p, |p, d| p + d * 0.5)));
            } else if taken && held.iter().any(|o| o.arrow == h.arrow && is_moved(o)) {
                out.push((*h, p));
            }
        }
        out
    }

    /// The drawing without its held arrows. Indigo takes any arrow for that of
    /// a reaction, and makes curved ones straight.
    pub fn without_held(&self) -> Struct {
        let held: BTreeSet<Id> = self.held().iter().map(|h| h.arrow).collect();
        let mut s = self.clone();
        s.arrows.retain(|id, _| !held.contains(&id));
        s
    }

    /// Add the held arrows of the same drawing before Indigo changed it, on
    /// what they held there. An end that was free keeps its place beside the
    /// other end.
    pub fn put_held_back(&mut self, before: &Struct) {
        let now = same_atoms(before, self);
        let mut ends: BTreeMap<Id, [Option<Vec2>; 2]> = BTreeMap::new();
        for h in before.held() {
            let new = ends.entry(h.arrow).or_default();
            let Some(p) = before.arrows.get(h.arrow).map(|a| a.pos[h.end]) else { continue };
            let holder = match h.by {
                Item::Atom(a) => now.get(&a).map(|a| Item::Atom(*a)),
                Item::Bond(b) => before.bonds.get(b).and_then(|b| {
                    self.bond_between(*now.get(&b.begin)?, *now.get(&b.end)?).map(Item::Bond)
                }),
                _ => None,
            };
            let points = holder.and_then(|i| self.hold(i)).zip(before.hold(h.by));
            new[h.end] = points.map(|(to, from)| to + (p - from));
        }
        for (id, new) in ends {
            let Some(mut a) = before.arrows.get(id).cloned() else { continue };
            let across = a.pos[1] - a.pos[0];
            a.pos = match new {
                [Some(from), Some(to)] => [from, to],
                [Some(from), None] => [from, from + across],
                [None, Some(to)] => [to - across, to],
                [None, None] => a.pos,
            };
            self.arrows.add(a);
        }
    }
}

/// The labels of a molecule's atoms, and which of them have bonds.
type Shape = (Vec<String>, BTreeSet<[usize; 2]>);

/// Which atom is which in a drawing that Indigo sent back. Molecules can come in
/// another order, but the atoms of one do not. Hydrogens may come and go.
fn same_atoms(before: &Struct, after: &Struct) -> BTreeMap<Id, Id> {
    let molecules = |s: &Struct| -> Vec<(Vec<Id>, Shape)> {
        let label = |a: &Id| s.atoms.get(*a).map(|a| a.label.clone()).unwrap_or_default();
        let parts = s.components().into_iter().map(|part| {
            let atoms: Vec<Id> = part.into_iter().filter(|a| label(a) != "H").collect();
            let labels = atoms.iter().map(label).collect();
            let place: BTreeMap<Id, usize> =
                atoms.iter().enumerate().map(|(i, a)| (*a, i)).collect();
            let bonds = atoms.iter().flat_map(|a| s.bonds_of(*a)).filter_map(|b| {
                let b = s.bonds.get(b)?;
                let (i, j): (usize, usize) = (*place.get(&b.begin)?, *place.get(&b.end)?);
                Some([i.min(j), i.max(j)])
            });
            let bonds = bonds.collect();
            (atoms, (labels, bonds))
        });
        parts.collect()
    };
    let mut left = molecules(after);
    let mut out = BTreeMap::new();
    for (atoms, shape) in molecules(before) {
        if let Some(i) = left.iter().position(|(_, s)| *s == shape) {
            out.extend(atoms.into_iter().zip(left.remove(i).0));
        }
    }
    out
}
