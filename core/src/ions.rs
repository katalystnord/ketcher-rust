//! Ions beside a polymer. A sodium next to the oxygen of a repeating unit is a
//! part of that unit, although no bond says so.

use std::collections::BTreeSet;

use crate::model::{Id, SGroupKind, Struct};

/// How far an ion may be from the charge it goes with, in bond lengths.
const REACH: f64 = 1.5;

impl Struct {
    /// The charge of a whole molecule.
    pub fn charge_of(&self, atoms: &BTreeSet<Id>) -> i32 {
        atoms.iter().filter_map(|a| self.atoms.get(*a)).map(|a| a.charge).sum()
    }

    /// The atom of the nearest opposite charge in another molecule.
    fn home_of(&self, ion: &BTreeSet<Id>) -> Option<Id> {
        let sign = self.charge_of(ion).signum();
        if sign == 0 {
            return None;
        }
        let charged =
            |wanted: i32| self.atoms.iter().filter(move |(_, a)| a.charge.signum() == wanted);
        let from: Vec<_> = charged(sign)
            .filter(|(id, _)| ion.contains(id))
            .map(|(id, _)| self.seen_pos(id))
            .collect();
        charged(-sign)
            .filter(|(id, _)| !ion.contains(id))
            .filter_map(|(id, _)| {
                let at = self.seen_pos(id);
                let away = from.iter().map(|p| p.dist(at)).min_by(f64::total_cmp)?;
                (away <= REACH).then_some((away, id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// Give ions that lie next to an opposite charge in a repeating unit to that
    /// unit, and to what is around it.
    pub fn join_ions(&mut self) {
        let is_unit = |kind: &SGroupKind| *kind == SGroupKind::Sru;
        if !self.sgroups.values().any(|g| is_unit(&g.kind)) {
            return;
        }
        let mut ions = self.molecules();
        ions.retain(|m| self.charge_of(m) != 0);
        for ion in ions {
            // One that is a part of a group already is where it was put.
            let is_free = self.sgroups.values().filter(|g| g.kind != SGroupKind::Data).all(|g| {
                let inside = g.atoms.iter().filter(|a| ion.contains(a)).count();
                inside == 0 || (inside == g.atoms.len() && !is_unit(&g.kind))
            });
            let Some(home) = is_free.then(|| self.home_of(&ion)).flatten() else { continue };
            let units = self.sgroups.values().filter(|g| is_unit(&g.kind));
            let around = units.filter(|g| g.atoms.contains(&home)).min_by_key(|g| g.atoms.len());
            let Some(unit) = around.map(|g| g.atoms.clone()) else { continue };
            for g in self.sgroups.values_mut().filter(|g| g.kind != SGroupKind::Data) {
                if unit.iter().all(|a| g.atoms.contains(a)) {
                    g.atoms.extend(&ion);
                }
            }
        }
    }

    /// What of a unit has no bond to its chain, and stays in it when a bracket
    /// goes to another bond: not the ions of a charge that is then outside.
    pub(crate) fn ions_kept(&self, before: &BTreeSet<Id>, unit: &BTreeSet<Id>) -> BTreeSet<Id> {
        let alone = |m: &BTreeSet<Id>| m.is_disjoint(unit) && m.is_subset(before);
        let kept = self.molecules().into_iter().filter(alone);
        kept.filter(|m| self.home_of(m).is_none_or(|home| unit.contains(&home))).flatten().collect()
    }
}
