//! Replacing amino acids by modified ones, or modified ones by natural ones.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::model::{Id, Struct};
use crate::monomers::{Class, Kind, Kinds, Library, LinkEnd};

/// Ketcher lists this one before the others.
const NATURAL: &str = "Natural amino acid";

/// An amino acid of the library, and the types of modification it is.
struct Variant<'a> {
    key: &'a str,
    alias: &'a str,
    types: Vec<&'a str>,
    kind: Kind,
}

fn variants(library: &Library) -> Vec<Variant<'_>> {
    let mut out = Vec::new();
    for (key, v, kind) in library.templates().filter(|t| !t.2.analog.is_empty()) {
        let Some(types) = v["modificationTypes"].as_array() else { continue };
        let types = types.iter().filter_map(Value::as_str).collect();
        out.push(Variant { key, alias: v["alias"].as_str().unwrap_or_default(), types, kind });
    }
    out
}

/// An end of a chain may stay as it is, but a bond along it has to stay possible.
fn fits(free: &[String], new: &Kind) -> bool {
    ["R1", "R2"].iter().all(|p| free.iter().chain(&new.points).any(|q| q == p))
}

impl Struct {
    fn amino_acids(&self, ids: &BTreeSet<Id>, kinds: &Kinds) -> Vec<(Id, Kind)> {
        let kind = |id: &Id| Some((*id, kinds.get(self.monomers.get(*id)?)));
        let fits = |k: &Kind| k.class == Class::Peptide && k.choices == 0 && !k.analog.is_empty();
        ids.iter().filter_map(kind).filter(|(_, k)| fits(k)).collect()
    }

    /// The types of modification to offer for these monomers.
    pub fn modifications(&self, ids: &BTreeSet<Id>, library: &Library) -> Vec<String> {
        let kinds = Kinds::of(self);
        let mut by_letter: BTreeMap<String, Vec<(&str, Vec<String>)>> = BTreeMap::new();
        for (id, kind) in self.amino_acids(ids, &kinds) {
            let Some(m) = self.monomers.get(id) else { continue };
            let free = self.free_points(id, &kinds);
            by_letter.entry(kind.analog).or_default().push((&m.alias, free));
        }
        if by_letter.is_empty() {
            return Vec::new();
        }
        let (mut offered, mut impossible) = (BTreeSet::new(), BTreeSet::new());
        for v in variants(library) {
            let Some(chosen) = by_letter.get(&v.kind.analog) else { continue };
            let mut others = chosen.iter().filter(|(alias, _)| *alias != v.alias).peekable();
            if others.peek().is_none() {
                continue;
            }
            let list =
                if others.any(|(_, f)| fits(f, &v.kind)) { &mut offered } else { &mut impossible };
            list.extend(v.types);
        }
        let mut out: Vec<String> = offered.difference(&impossible).map(|t| t.to_string()).collect();
        out.sort_by_key(|t| (t != NATURAL, t.to_lowercase()));
        out
    }

    /// Which of these monomers would change.
    pub fn modified(&self, ids: &BTreeSet<Id>, how: &str, library: &Library) -> BTreeSet<Id> {
        self.replacements(ids, how, library).into_iter().map(|r| r.0).collect()
    }

    /// What each of these monomers becomes: the key of a template.
    fn replacements(
        &self,
        ids: &BTreeSet<Id>,
        modification: &str,
        library: &Library,
    ) -> Vec<(Id, String, Kind)> {
        let kinds = Kinds::of(self);
        let all = variants(library);
        let new = |(id, kind): (Id, Kind)| {
            let is = |v: &&Variant| v.types.contains(&modification) && v.kind.analog == kind.analog;
            let v = all.iter().rfind(is)?;
            let same = self.monomers.get(id)?.alias == v.alias;
            let ok = !same && fits(&self.free_points(id, &kinds), &v.kind);
            ok.then(|| (id, v.key.to_string(), v.kind.clone()))
        };
        self.amino_acids(ids, &kinds).into_iter().filter_map(new).collect()
    }

    /// Bonds at attachment points the new monomers would not have.
    fn lost_links(&self, new: &[(Id, String, Kind)]) -> Vec<Id> {
        let lost = |e: &LinkEnd| {
            let LinkEnd::Monomer(id, point) = e else { return false };
            new.iter().any(|(n, _, kind)| n == id && !kind.points.contains(point))
        };
        let links = self.links.iter().filter(|(_, l)| !l.is_hydrogen());
        links.filter(|(_, l)| l.ends.iter().any(lost)).map(|(id, _)| id).collect()
    }

    /// Whether modifying these would take side chain bonds away.
    pub fn modifying_cuts(&self, ids: &BTreeSet<Id>, how: &str, library: &Library) -> bool {
        !self.lost_links(&self.replacements(ids, how, library)).is_empty()
    }

    /// Replace these amino acids by the library's of one type of modification.
    pub fn modify_amino_acids(&mut self, ids: &BTreeSet<Id>, how: &str, library: &Library) {
        let new = self.replacements(ids, how, library);
        for id in self.lost_links(&new) {
            self.links.remove(id);
        }
        for (id, key, _) in new {
            self.put_template(id, &key, library);
        }
    }
}
