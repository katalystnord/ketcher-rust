//! Other sugars, bases and phosphates for the nucleotides of a sequence, as
//! the RNA builder gives them, and the bases across from them.

use std::collections::BTreeSet;

use crate::geom::v2;
use crate::model::{Id, Struct};
use crate::monomers::{Class, Entry, Kinds, Library, STEP};
use crate::strands::{Node, Sort, Typing, complement};

/// The letters of a selection, for the RNA builder.
#[derive(Debug, Clone, PartialEq)]
pub struct Letters {
    pub nodes: Vec<Node>,
    /// Every one has a part the builder can change.
    pub is_only_nucleic: bool,
    /// Bases that pair with each other are both selected.
    pub has_pairs: bool,
}

/// What a base can turn into across from another.
pub(crate) struct Mirror {
    pub(crate) base: Id,
    pub(crate) key: String,
}

fn analog<'a>(alias: &'a str, analog: &'a str, choices: usize) -> &'a str {
    if choices > 0 { alias } else { analog }
}

impl Struct {
    pub fn letters_of(&self, ids: &BTreeSet<Id>) -> Letters {
        let kinds = Kinds::of(self);
        let on = |n: &Node| n.monomers.iter().any(|m| ids.contains(m));
        let chains = self.sequences(&kinds);
        let (mut nodes, mut is_only_nucleic) = (Vec::new(), true);
        for chain in &chains {
            let mut after_sugar = false;
            for n in chain {
                let is_on = on(n);
                // A phosphate counts with the nucleoside it follows.
                let fits = n.is_nucleic() || n.sort == Sort::Phosphate && after_sugar;
                is_only_nucleic &= !is_on || fits;
                after_sugar = is_on && n.sort == Sort::Nucleoside;
                nodes.extend(is_on.then(|| n.clone()));
            }
        }
        let bases: BTreeSet<Id> = nodes.iter().filter_map(|n| n.base).collect();
        let paired = |b: &Id| {
            self.partner(&chains, *b).is_some_and(|p| bases.contains(&p.0))
                && self.in_strand(&chains, *b).is_some()
        };
        let has_pairs = bases.iter().any(paired);
        Letters { nodes, is_only_nucleic, has_pairs }
    }

    /// The letter of a base, if it is one of several in a chain.
    fn in_strand<'a>(&self, chains: &'a [Vec<Node>], base: Id) -> Option<&'a Node> {
        let mut all = chains.iter().filter(|c| c.len() > 1).flatten();
        all.find(|n| n.base == Some(base))
    }

    /// The base across from this one, with its letter.
    fn partner<'a>(&self, chains: &'a [Vec<Node>], base: Id) -> Option<(Id, &'a Node)> {
        let bond = self.links.values().filter(|l| l.is_hydrogen()).find_map(|l| {
            match [l.ends[0].monomer()?, l.ends[1].monomer()?] {
                [a, b] if a == base => Some(b),
                [a, b] if b == base => Some(a),
                _ => None,
            }
        })?;
        Some((bond, self.in_strand(chains, bond)?))
    }

    /// The bases to change so that they still pair, where only one of a pair
    /// is among the letters.
    pub(crate) fn mirrors(&self, letters: &[Node], to: &Entry, library: &Library) -> Vec<Mirror> {
        let kinds = Kinds::of(self);
        let chains = self.sequences(&kinds);
        let chosen: BTreeSet<Id> = letters.iter().filter_map(|n| n.base).collect();
        let new = analog(&to.alias, &to.kind.analog, to.kind.choices);
        let mirror = |n: &Node| {
            let m = self.monomers.get(n.base?)?;
            let old = kinds.get(m);
            if analog(&m.alias, &old.analog, old.choices) == new {
                return None;
            }
            self.in_strand(&chains, n.base?)?;
            let (base, across) = self.partner(&chains, n.base?)?;
            if chosen.contains(&base) || !across.is_nucleic() {
                return None;
            }
            let is_dna = self.monomers.get(across.first)?.alias == "dR";
            let letter = complement(new, is_dna)?;
            let same = self.monomers.get(base)?.alias == letter;
            let key = library.standard(Class::Base, letter, is_dna).filter(|_| !same)?;
            Some(Mirror { base, key })
        };
        letters.iter().filter_map(mirror).collect()
    }

    /// Put a letter between two columns of a pair of strands, given as the
    /// letters above and below, and what pairs with it in the other strand.
    pub fn insert_in_sync(
        &mut self,
        letter: char,
        before: [Option<&Node>; 2],
        after: [Option<&Node>; 2],
        how: Typing,
        library: &Library,
    ) -> Result<(BTreeSet<Id>, Node), &'static str> {
        let (mut new, node) = self.insert_letter(letter, before[0], after[0], how, library)?;
        if before[1].or(after[1]).is_none() {
            return Ok((new, node));
        }
        let upper = letter.to_ascii_uppercase();
        let across = if how == Typing::Peptide || upper == 'P' {
            Some(upper)
        } else {
            complement(&upper.to_string(), how == Typing::Dna).and_then(|l| l.chars().next())
        };
        // The lower strand runs from right to left. Where it has no room, the
        // letter stays alone.
        let lower = across.map(|c| self.insert_letter(c, after[1], before[1], how, library));
        if let Some(Ok((more, under))) = lower {
            new.extend(more);
            if let (Some(a), Some(b)) = (node.base, under.base) {
                self.add_link((a, ""), (b, ""), true);
            }
        }
        Ok((new, node))
    }

    /// How many bases across from these a new base would change as well.
    pub fn mirrored(&self, letters: &[Node], base: Option<&str>, library: &Library) -> usize {
        let entry = base.and_then(|k| library.entry(k));
        entry.map_or(0, |e| self.mirrors(letters, e, library).len())
    }

    /// The monomers of these letters that a part of this class is put in for.
    fn parts_of(letters: &[Node], of: Class) -> Vec<Id> {
        let part = |n: &Node| match (of, n.sort) {
            (Class::Sugar, _) if n.is_nucleic() => Some(n.first),
            (Class::Base, _) if n.is_nucleic() => n.base,
            (Class::Phosphate, Sort::Nucleotide | Sort::Phosphate) => Some(n.last),
            _ => None,
        };
        letters.iter().filter_map(part).collect()
    }

    /// Whether a part can go in everywhere, with the bonds there are.
    pub fn part_fits(&self, letters: &[Node], part: &Entry) -> bool {
        let at = self.at_points();
        let ids = Struct::parts_of(letters, part.kind.class);
        let has = |p: &str| part.kind.choices > 0 || part.kind.points.iter().any(|q| q == p);
        at.keys().filter(|(id, _)| ids.contains(id)).all(|(_, p)| has(p))
    }

    /// Put other parts in these letters: a sugar, a base and a phosphate, each
    /// by its key or left as it is.
    pub fn rebuild(
        &mut self,
        letters: &[Node],
        parts: &[Option<String>; 3],
        in_sync: bool,
        library: &Library,
    ) {
        let entry = parts[1].as_deref().and_then(|k| library.entry(k)).filter(|_| in_sync);
        let mirrors = entry.map(|e| self.mirrors(letters, e, library)).unwrap_or_default();
        for (key, of) in parts.iter().zip([Class::Sugar, Class::Base, Class::Phosphate]) {
            let Some(key) = key else { continue };
            for id in Struct::parts_of(letters, of) {
                self.put_template(id, key, library);
            }
        }
        for m in mirrors {
            self.put_template(m.base, &m.key, library);
        }
        let Some(phosphate) = &parts[2] else { return };
        let chosen: BTreeSet<Id> = letters.iter().map(|n| n.first).collect();
        for n in letters.iter().filter(|n| n.sort == Sort::Nucleoside) {
            self.lead_on(n.first, phosphate, &chosen, library);
        }
    }

    /// Put a phosphate after a sugar that has none, unless the next letter is
    /// a phosphate that is being changed too.
    fn lead_on(&mut self, sugar: Id, key: &str, chosen: &BTreeSet<Id>, library: &Library) {
        let next = self.at_points().get(&(sugar, "R2")).map(|(id, p)| (*id, p.to_string()));
        let kinds = Kinds::of(self);
        let is_phosphate =
            |id: Id| self.monomers.get(id).is_some_and(|m| kinds.get(m).class == Class::Phosphate);
        if next.as_ref().is_some_and(|(id, _)| chosen.contains(id) && is_phosphate(*id)) {
            return;
        }
        let is_free = self.free_points(sugar, &kinds).iter().any(|p| p == "R2");
        if next.is_none() && !is_free {
            return;
        }
        let Some(pos) = self.monomers.get(sugar).map(|m| m.pos + v2(STEP, 0.0)) else { return };
        let Some(new) = library.add(self, key, pos) else { return };
        if let Some((id, point)) = next {
            self.links.retain(|_, l| l.is_hydrogen() || !l.joins(sugar, id));
            self.add_link((new, "R2"), (id, &point), false);
        }
        self.add_link((sugar, "R2"), (new, "R1"), false);
    }
}
