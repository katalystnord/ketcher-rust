//! Making one monomer out of several that are bonded, and of atoms with them.

use std::collections::{BTreeMap, BTreeSet};

use crate::edit::Selection;
use crate::geom::Vec2;
use crate::model::{Id, Struct};
use crate::monomers::{Kinds, LinkEnd};
use crate::scene::Item;

/// A document in which some monomers were turned into atoms, to make a new one
/// of them. The rest moved to make room and will go back.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened {
    pub doc: Struct,
    /// The atoms the new monomer is made from.
    pub chosen: Selection,
    center: Vec2,
    monomers: BTreeMap<Id, Vec2>,
    atoms: BTreeMap<Id, Vec2>,
}

fn parts(sel: &Selection) -> (BTreeSet<Id>, BTreeSet<Id>) {
    let monomers =
        sel.iter().filter_map(|i| if let Item::Monomer(m) = i { Some(*m) } else { None });
    let atoms = sel.iter().filter_map(|i| if let Item::Atom(a) = i { Some(*a) } else { None });
    (monomers.collect(), atoms.collect())
}

impl Struct {
    /// Whether a new monomer can be made of what is selected: more than one
    /// monomer, or atoms, that all hang together.
    pub fn can_merge_monomers(&self, sel: &Selection) -> bool {
        let (monomers, atoms) = parts(sel);
        let kinds = Kinds::of(self);
        let is_plain = |id: &Id| {
            let kind = self.monomers.get(*id).map(|m| kinds.get(m));
            kind.is_some_and(|k| k.choices == 0 && !k.is_unresolved)
                && self.monomer_atoms(*id).is_some()
        };
        let others = |i: &Item| matches!(i, Item::Arrow(_) | Item::Multitail(_) | Item::Plus(_));
        if atoms.is_empty() && monomers.len() < 2
            || !monomers.iter().all(is_plain)
            || !atoms.iter().all(|a| self.atoms.contains(*a))
            || sel.iter().any(others)
        {
            return false;
        }
        let mut near: BTreeMap<Item, Vec<Item>> = BTreeMap::new();
        let mut join = |a: Item, b: Item| {
            near.entry(a).or_default().push(b);
            near.entry(b).or_default().push(a);
        };
        for b in self.bonds.values() {
            join(Item::Atom(b.begin), Item::Atom(b.end));
        }
        for l in self.links.values().filter(|l| !l.is_hydrogen()) {
            let ends = l.ends.each_ref().map(|e| match e {
                LinkEnd::Monomer(m, _) => Some(Item::Monomer(*m)),
                LinkEnd::Atoms(a) => a.first().map(|a| Item::Atom(*a)),
            });
            if let [Some(a), Some(b)] = ends {
                join(a, b);
            }
        }
        let all: BTreeSet<Item> = monomers
            .iter()
            .map(|m| Item::Monomer(*m))
            .chain(atoms.iter().map(|a| Item::Atom(*a)))
            .collect();
        let mut seen = BTreeSet::new();
        let mut stack: Vec<Item> = all.iter().take(1).copied().collect();
        while let Some(i) = stack.pop() {
            if seen.insert(i) {
                stack.extend(near.get(&i).into_iter().flatten().filter(|i| all.contains(i)));
            }
        }
        seen.len() == all.len()
    }

    /// Turn the selected monomers into atoms, in a copy.
    pub fn open_monomers(&self, sel: &Selection) -> Option<Opened> {
        if !self.can_merge_monomers(sel) {
            return None;
        }
        let (monomers, atoms) = parts(sel);
        let places = monomers.iter().filter_map(|m| Some(self.monomers.get(*m)?.pos));
        let places: Vec<Vec2> = places.chain(atoms.iter().map(|a| self.pos(*a))).collect();
        let sum = places.iter().fold(Vec2::default(), |a, b| a + *b);
        let center = sum * (1.0 / places.len() as f64);
        let mut doc = self.clone();
        for id in &monomers {
            doc.ungroup_monomer(*id);
        }
        let is_new = |id: &Id| atoms.contains(id) || !self.atoms.contains(*id);
        let chosen = doc.atoms.ids().filter(is_new).map(Item::Atom).collect();
        let rest = self.monomers.iter().filter(|(id, _)| !monomers.contains(id));
        let monomers = rest.map(|(id, m)| (id, m.pos)).collect();
        let atoms = self.atoms.iter().map(|(id, a)| (id, a.pos)).collect();
        Some(Opened { doc, chosen, center, monomers, atoms })
    }
}

impl Opened {
    /// Make the monomer, and put it where the old ones were.
    pub fn finish(&self, s: &mut Struct, make: impl FnOnce(&mut Struct)) {
        *s = self.doc.clone();
        make(s);
        let ids: Vec<Id> = s.monomers.ids().collect();
        let new: Vec<Id> = ids.into_iter().filter(|id| !self.monomers.contains_key(id)).collect();
        let places = new.iter().filter_map(|id| Some(s.monomers.get(*id)?.pos));
        let sum = places.fold(Vec2::default(), |a, b| a + b);
        let by = self.center - sum * (1.0 / new.len().max(1) as f64);
        for (id, m) in s.monomers.iter_mut() {
            m.pos = self.monomers.get(&id).copied().unwrap_or(m.pos + by);
        }
        for (id, a) in s.atoms.iter_mut() {
            a.pos = self.atoms.get(&id).copied().unwrap_or(a.pos);
        }
    }
}
