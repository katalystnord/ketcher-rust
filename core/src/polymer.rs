//! What a polymer chain weighs: its end groups, and its units n times.
//! Indigo does not calculate this: it refuses structures with repeating units.

use std::collections::{BTreeMap, BTreeSet};

use crate::elements;
use crate::model::{Id, SGroupKind, Struct};
use crate::topology::Topology;

/// Average masses, or those of isotopes, are added up.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    counts: BTreeMap<&'static str, u32>,
    pub weight: f64,
}

impl Part {
    fn add(&mut self, label: &'static str, mass: f64, count: u32) {
        if count > 0 {
            *self.counts.entry(label).or_default() += count;
            self.weight += mass * f64::from(count);
        }
    }

    /// Carbon first, then hydrogen, then by the alphabet.
    pub fn formula(&self) -> String {
        let mut all: Vec<_> = self.counts.iter().collect();
        let has_carbon = self.counts.contains_key("C");
        all.sort_by_key(|(label, _)| match **label {
            "C" => (0, **label),
            "H" if has_carbon => (1, **label),
            _ => (2, **label),
        });
        let one = |(label, n): (&&str, &u32)| {
            if *n == 1 { (*label).to_string() } else { format!("{label}{n}") }
        };
        all.into_iter().map(one).collect::<Vec<_>>().join(" ")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    pub group: Id,
    /// The n by its bracket.
    pub label: String,
    /// Without what is in a unit inside of it.
    pub part: Part,
    /// The units this one is in, by their place in the chain's list.
    within: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chain {
    pub units: Vec<Unit>,
    pub ends: Part,
    /// It has ends that are not said to be anything: `*`, which weigh nothing.
    pub is_open: bool,
    /// It has atoms without a weight, such as R groups and query atoms.
    pub is_unknown: bool,
}

impl Chain {
    /// The weight with so many of each unit.
    pub fn weight(&self, n: &[f64]) -> f64 {
        let times = |i: usize| n.get(i).copied().unwrap_or(1.0);
        let of_unit = |(i, u): (usize, &Unit)| {
            u.part.weight * times(i) * u.within.iter().map(|w| times(*w)).product::<f64>()
        };
        self.ends.weight + self.units.iter().enumerate().map(of_unit).sum::<f64>()
    }

    /// How many units give this weight. Only for chains of one kind of unit.
    pub fn n_for(&self, weight: f64) -> Option<f64> {
        let [unit] = &self.units[..] else { return None };
        let n = (weight - self.ends.weight) / unit.part.weight;
        (n.is_finite() && n > 0.0).then_some(n)
    }
}

fn mass_of(label: &str, isotope: Option<i32>) -> Option<(&'static str, f64)> {
    let e = elements::element(label)?;
    let mass = match (e.label, isotope) {
        (_, None | Some(0)) => e.mass,
        ("H", Some(2)) => 2.014_102,
        ("H", Some(3)) => 3.016_049,
        ("C", Some(13)) => 13.003_355,
        // A mass number is within a tenth of the mass, which is well below what
        // is known of the weight of any polymer.
        (_, Some(n)) => f64::from(n),
    };
    Some((e.label, mass))
}

/// The ions that are not in a chain, and so not in its weight, each once.
pub fn ions_left_out(s: &Struct, t: &Topology, chosen: &BTreeSet<Id>) -> Vec<String> {
    let molecules = s.molecules_with_groups(|g| g.kind == SGroupKind::Sru);
    let is_chain = |m: &BTreeSet<Id>| {
        let units = s.sgroups.values().filter(|g| g.kind == SGroupKind::Sru);
        units.flat_map(|g| &g.atoms).any(|a| m.contains(a))
    };
    let mut out: Vec<String> = Vec::new();
    for m in molecules.into_iter().filter(|m| !m.is_disjoint(chosen) && !is_chain(m)) {
        let charge = s.charge_of(&m);
        if charge == 0 {
            continue;
        }
        let mut part = Part::default();
        for (id, atom) in m.iter().filter_map(|id| Some((*id, s.atoms.get(*id)?))) {
            if let Some((label, mass)) = mass_of(&atom.label, atom.isotope) {
                part.add(label, mass, 1);
            }
            part.add("H", 0.0, u32::try_from(t.info(id).implicit_h).unwrap_or(0));
        }
        let count = Some(charge.abs()).filter(|n| *n > 1).map(|n| n.to_string());
        let sign = if charge > 0 { "+" } else { "-" };
        // A number would be taken for one of atoms without a gap: Ca 2+.
        let gap = if count.is_some() { " " } else { "" };
        let formula = part.formula().replace(' ', "");
        let name = format!("{formula}{gap}{}{sign}", count.unwrap_or_default());
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// The molecules that have repeating units, and any of the chosen atoms: a part
/// of a chain is not a polymer.
pub fn chains(s: &Struct, t: &Topology, chosen: &BTreeSet<Id>) -> Vec<Chain> {
    let hydrogen = elements::element("H").map_or(0.0, |e| e.mass);
    let mut out = Vec::new();
    // Ions in the brackets with a chain belong to it.
    let molecules = s.molecules_with_groups(|g| g.kind == SGroupKind::Sru);
    for atoms in molecules.into_iter().filter(|m| !m.is_disjoint(chosen)) {
        let sru = s.sgroups.iter().filter(|(_, g)| g.kind == SGroupKind::Sru);
        let mut groups: Vec<(Id, &str, BTreeSet<Id>)> = sru
            .filter(|(_, g)| g.atoms.iter().any(|a| atoms.contains(a)))
            .map(|(id, g)| (id, g.subscript.as_str(), g.atoms.iter().copied().collect()))
            .collect();
        if groups.is_empty() {
            continue;
        }
        // An outer unit comes before those inside of it, otherwise as drawn.
        groups.sort_by_key(|(id, _, atoms)| (std::cmp::Reverse(atoms.len()), *id));
        let around = |atom: &Id| -> Vec<usize> {
            (0..groups.len()).filter(|i| groups[*i].2.contains(atom)).collect()
        };
        let units = groups.iter().enumerate().map(|(i, (id, label, inside))| {
            let mut within = inside.first().map(around).unwrap_or_default();
            within.retain(|w| groups[*w].2.is_superset(inside) && *w < i);
            let label = if label.is_empty() { "n" } else { label }.to_string();
            Unit { group: *id, label, part: Part::default(), within }
        });
        let units = units.collect();
        let mut chain = Chain { units, ends: Part::default(), is_open: false, is_unknown: false };
        for id in &atoms {
            let Some(atom) = s.atoms.get(*id) else { continue };
            if atom.label == "*" {
                chain.is_open = true;
                continue;
            }
            let Some((label, mass)) = mass_of(&atom.label, atom.isotope) else {
                chain.is_unknown = true;
                continue;
            };
            let part = match around(id).last() {
                Some(innermost) => &mut chain.units[*innermost].part,
                None => &mut chain.ends,
            };
            part.add(label, mass, 1);
            part.add("H", hydrogen, u32::try_from(t.info(*id).implicit_h).unwrap_or(0));
        }
        out.push(chain);
    }
    out
}
