//! Making a new monomer out of a drawn structure.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::edit::Selection;
use crate::elements::element;
use crate::geom::Vec2;
use crate::ket;
use crate::model::{Atom, Bond, BondKind, BondStereo, Id, Struct};
use crate::monomers::{Class, Library, Link, LinkEnd, Monomer};
use crate::topology::{Topology, ValenceMode};

mod nucleotide;
mod several;
pub use nucleotide::{BASE, Nucleotide, PHOSPHATE, Part, SUGAR};
pub use several::Opened;

/// Attachment points go up to R8.
pub const POINTS: u8 = 8;

/// Something that is bonded to the part a monomer is made of.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Outside {
    Atom(Id),
    /// A monomer, by this link.
    Link(Id),
}

/// An attachment point of the new monomer.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    /// 1 for R1 and so on.
    pub number: u8,
    pub atom: Id,
    /// The atom that goes when a bond is made here.
    pub leaving: Id,
    /// What is bonded here in the document now.
    outside: Option<Outside>,
    /// The leaving atom was not drawn.
    is_added: bool,
}

/// A structure on its way to become a monomer.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub part: Struct,
    pub points: Vec<Point>,
    /// The atoms it is made from.
    atoms: BTreeSet<Id>,
    /// The library template this one replaces, when an existing monomer is
    /// being changed rather than a new one made.
    pub editing: Option<String>,
}

/// What the user says about the monomer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct About {
    pub class: Option<Class>,
    pub code: String,
    pub name: String,
    /// One letter; needed for amino acids, bases and nucleotides.
    pub analog: String,
    pub helm: String,
    pub biln: String,
    /// What was changed from the natural monomer, as Ketcher's library says
    /// it: "N-methylation", "Inversion" and so on. At most five.
    pub modifications: Vec<String>,
}

/// The most modification types one monomer may carry, as in Ketcher.
pub const MOST_MODIFICATIONS: usize = 5;

impl About {
    pub fn needs_analog(&self) -> bool {
        matches!(self.class, Some(Class::Peptide | Class::Base | Class::Nucleotide))
    }
}

const NO_STRUCTURE: &str = "Minimal monomer structure is two atoms connected via a single bond.";

fn can_attach(b: &Bond) -> bool {
    b.kind == BondKind::Single
        && [BondStereo::None, BondStereo::Up, BondStereo::Down].contains(&b.stereo)
}

fn neighbors(s: &Struct) -> BTreeMap<Id, Vec<(Id, Id)>> {
    let mut out: BTreeMap<Id, Vec<(Id, Id)>> = BTreeMap::new();
    for (id, b) in s.bonds.iter() {
        out.entry(b.begin).or_default().push((b.end, id));
        out.entry(b.end).or_default().push((b.begin, id));
    }
    out
}

/// What Ketcher calls for in each kind of monomer: R1, R2 and R3 leave these.
fn usual(class: Class) -> (&'static [&'static str], &'static str) {
    match class {
        Class::Peptide => (
            &["H", "O"],
            "Amino acid monomers typically have a hydrogen as the leaving group for R1, and a \
             hydroxyl as a leaving group for R2.",
        ),
        Class::Sugar => (
            &["H", "H", "O"],
            "Sugar monomers typically have a hydrogen as the leaving group for R1 and R2, and a \
             hydroxyl as a leaving group for R3.",
        ),
        Class::Base => {
            (&["H"], "Base monomers typically have a hydrogen as the leaving group for R1.")
        }
        Class::Phosphate => (
            &["O", "O"],
            "Phosphate monomers typically have a hydroxyl as the leaving group for R1 and R2.",
        ),
        Class::Nucleotide => (
            &["H", "O"],
            "Nucleotide monomers typically have a hydrogen as the leaving group for R1, and a \
             hydroxyl as a leaving group for R2.",
        ),
        Class::Chem => (&[], ""),
    }
}

impl Struct {
    /// Whether every atom can be reached from every other.
    fn is_connected(&self) -> bool {
        let near = neighbors(self);
        let mut seen: BTreeSet<Id> = BTreeSet::new();
        let mut stack: Vec<Id> = self.atoms.ids().take(1).collect();
        while let Some(a) = stack.pop() {
            if seen.insert(a) {
                stack.extend(near.get(&a).into_iter().flatten().map(|n| n.0));
            }
        }
        seen.len() == self.atoms.len()
    }
}

/// What is wrong with what was typed. Nothing is no problem here.
fn text_problems(about: &About) -> Vec<&'static str> {
    let plain = |t: &str, more: &str| {
        t.trim().chars().all(|c| c.is_ascii_alphanumeric() || "-_*".contains(c) || more.contains(c))
    };
    let mut out = Vec::new();
    if !plain(&about.code, "") {
        out.push(
            "The monomer code must consist only of uppercase and lowercase letters, numbers, \
             hyphens (-), underscores (_), and asterisks (*).",
        );
    }
    if !plain(&about.name, " ") {
        out.push(
            "The monomer name must consist only of uppercase and lowercase letters, numbers, \
             hyphens (-), underscores (_), asterisks (*), and spaces.",
        );
    }
    if !plain(&about.helm, ".[]()") {
        out.push(
            "The HELM alias must consist only of uppercase and lowercase letters, numbers, \
             underscores (_), asterisks (*), square brackets ([]), parentheses (()), dots (.), \
             and hyphens (-), spaces prohibited.",
        );
    }
    if !plain(&about.biln, "") {
        out.push(
            "The BILN alias must consist only of uppercase and lowercase letters, numbers, \
             hyphens (`-`), underscores (`_`), and asterisks (`*`).",
        );
    }
    out
}

/// The selected atoms, or all of them.
fn chosen(s: &Struct, sel: &Selection) -> BTreeSet<Id> {
    if sel.is_empty() { s.atoms.ids().collect() } else { s.atoms_of(sel) }
}

impl Draft {
    /// Whether a monomer could be made of this part of a document.
    pub fn is_possible(s: &Struct, sel: &Selection) -> bool {
        let atoms = chosen(s, sel);
        if atoms.is_empty() {
            return false;
        }
        let near = neighbors(s);
        let near = |a: Id| near.get(&a).map_or(&[][..], Vec::as_slice);
        let fits = |id: &Id| {
            let Some(a) = s.atoms.get(*id) else { return false };
            let plain = a.attachment_points == 0 && a.rgroup.is_none() && a.atom_list.is_none();
            plain
                && match a.rglabel {
                    None => element(&a.label).is_some(),
                    // An R-group at the end becomes an attachment point.
                    Some(mask) => {
                        mask.count_ones() == 1
                            && matches!(near(*id), [(_, b)] if s.bonds.get(*b).is_some_and(can_attach))
                    }
                }
        };
        let whole = |atoms_of: &[Id]| {
            let inside = atoms_of.iter().filter(|a| atoms.contains(a)).count();
            inside == 0 || inside == atoms_of.len()
        };
        atoms.iter().all(fits)
            && s.sgroups.values().all(|g| whole(&g.atoms))
            && s.bonds
                .values()
                .filter(|b| atoms.contains(&b.begin) != atoms.contains(&b.end))
                .all(can_attach)
            && s.links.values().all(|l| match &l.ends {
                // Bonds to monomers outside can stay, those to groups cannot.
                [LinkEnd::Atoms(a), LinkEnd::Monomer(..)]
                | [LinkEnd::Monomer(..), LinkEnd::Atoms(a)]
                    if a.len() == 1 =>
                {
                    true
                }
                ends => !ends
                    .iter()
                    .any(|e| matches!(e, LinkEnd::Atoms(a) if a.iter().any(|a| atoms.contains(a)))),
            })
    }

    pub fn new(s: &Struct, sel: &Selection) -> Option<Draft> {
        if !Draft::is_possible(s, sel) {
            return None;
        }
        let atoms = chosen(s, sel);
        let (mut part, map) = s.subset(&atoms);
        // Only the chemistry counts, abbreviations show their atoms.
        part.sgroups.retain(|_, _| false);
        let mut out = Draft { part, points: Vec::new(), atoms, editing: None };

        // R-groups give their numbers, with hydrogens in their places.
        let near = neighbors(&out.part);
        let labels = out.part.atoms.iter().filter_map(|(id, a)| Some((a.rglabel?, id)));
        let mut labels: Vec<(u32, Id)> = labels.collect();
        labels.sort_unstable();
        for (mask, leaving) in labels {
            let wanted = mask.trailing_zeros() as u8 + 1;
            let free = wanted <= POINTS && !out.points.iter().any(|p| p.number == wanted);
            let number = if free { wanted } else { out.next(3)? };
            let atom = near.get(&leaving)?.first()?.0;
            if let Some(a) = out.part.atoms.get_mut(leaving) {
                (a.rglabel, a.label) = (None, "H".into());
            }
            out.points.push(Point { number, atom, leaving, outside: None, is_added: false });
        }
        // So do bonds that are cut.
        for b in s.bonds.values() {
            let (inside, outside) = match (map.get(&b.begin), map.get(&b.end)) {
                (Some(a), None) => (*a, b.end),
                (None, Some(a)) => (*a, b.begin),
                _ => continue,
            };
            let number = out.next(3)?;
            let pos = s.pos(outside);
            out.add_hydrogen(inside, pos, number, Some(Outside::Atom(outside)));
        }
        for (id, l) in s.links.iter() {
            let (atom, monomer) = match &l.ends {
                [LinkEnd::Atoms(a), LinkEnd::Monomer(m, _)]
                | [LinkEnd::Monomer(m, _), LinkEnd::Atoms(a)] => (a.first(), *m),
                _ => continue,
            };
            let Some(inside) = atom.and_then(|a| map.get(a)).copied() else { continue };
            let number = out.next(3)?;
            let (from, to) = (out.part.pos(inside), s.monomers.get(monomer)?.pos);
            let pos = from + (to - from).normalized();
            out.add_hydrogen(inside, pos, number, Some(Outside::Link(id)));
        }
        Some(out)
    }

    /// A monomer the library already holds, opened so it can be changed: the
    /// atoms of its template, with an attachment point wherever it has one.
    pub fn of_template(key: &str, template: &Value) -> Option<(Draft, About)> {
        if template["type"] != "monomerTemplate" {
            return None;
        }
        let (part, places) = crate::ket::read_molecule(template, None)?;
        let at = |i: usize| places.get(i).copied().flatten();
        let mut points = Vec::new();
        // The same reading of the names as everywhere else: some templates
        // label their points, others only say which side they are on.
        let names = crate::monomers::point_names(template);
        let listed = template["attachmentPoints"].as_array().into_iter().flatten();
        for (i, p) in listed.enumerate() {
            let name = names.get(i).map(String::as_str).unwrap_or_default();
            let number = name.strip_prefix('R').and_then(|n| n.parse().ok());
            let number = number.unwrap_or(i as u8 + 1);
            let atom = at(p["attachmentAtom"].as_u64()? as usize)?;
            let leaving = p["leavingGroup"]["atoms"].as_array()?.first()?;
            let leaving = at(leaving.as_u64()? as usize)?;
            points.push(Point { number, atom, leaving, outside: None, is_added: false });
        }
        let atoms = part.atoms.ids().collect();
        let draft = Draft { part, points, atoms, editing: Some(key.to_string()) };
        let text = |k: &str| template[k].as_str().unwrap_or_default().to_string();
        let kinds = template["modificationTypes"].as_array().into_iter().flatten();
        let about = About {
            class: Some(crate::monomers::class_of(template)),
            code: text("alias"),
            name: text("fullName"),
            analog: text("naturalAnalogShort"),
            helm: text("aliasHELM"),
            biln: text("aliasBILN"),
            modifications: kinds.filter_map(|k| Some(k.as_str()?.to_string())).collect(),
        };
        Some((draft, about))
    }

    /// The first free number from here on, or before it if there is none.
    fn next(&self, from: u8) -> Option<u8> {
        let free = |n: &u8| !self.points.iter().any(|p| p.number == *n);
        (from..=POINTS).chain(1..from).find(free)
    }

    fn add_hydrogen(&mut self, atom: Id, pos: Vec2, number: u8, outside: Option<Outside>) {
        let leaving = self.part.atoms.add(Atom::new("H", pos));
        self.part.bonds.add(Bond::new(atom, leaving, BondKind::Single, BondStereo::None));
        self.points.push(Point { number, atom, leaving, outside, is_added: true });
    }

    /// What clicking on an atom does. An atom at the end can leave itself, or
    /// lose a hydrogen like any other: clicks go through these in turn, with
    /// the usual one first, and then back to nothing.
    pub fn toggle(&mut self, id: Id) {
        let leaves = self.points.iter().position(|p| p.leaving == id);
        let loses = self.points.iter().position(|p| p.atom == id && p.is_added);
        let now = leaves.or(loses);
        let number = now.map(|i| self.points[i].number).or_else(|| self.next(1));
        if now.is_some_and(|i| self.points[i].outside.is_some()) {
            return;
        }
        let was_added = leaves.is_some_and(|i| self.points[i].is_added);
        if let Some(i) = now {
            self.remove(i);
        }
        let Some(number) = number.filter(|_| !was_added) else { return };

        let near = neighbors(&self.part);
        let end = match near.get(&id).map(Vec::as_slice) {
            Some([(atom, b)]) if self.part.bonds.get(*b).is_some_and(can_attach) => Some(*atom),
            _ => None,
        };
        // A point's own atoms have to stay.
        let end =
            end.filter(|atom| !self.points.iter().any(|p| p.atom == id || p.leaving == *atom));
        let has_hydrogen = Topology::new(&self.part, ValenceMode::Default).info(id).implicit_h > 0;
        let label = self.part.atoms.get(id).map_or("", |a| a.label.as_str());
        let usually_leaves = ["O", "F", "Cl", "Br", "I", "H"].contains(&label);
        let mut ways = Vec::new();
        ways.extend(end.map(|_| true));
        ways.extend(has_hydrogen.then_some(false));
        if !usually_leaves {
            ways.reverse();
        }
        let at = now.map(|_| ways.iter().position(|w| *w == leaves.is_some()));
        let next = match at {
            Some(Some(i)) => i + 1,
            Some(None) => ways.len(),
            None => 0,
        };
        match (ways.get(next), end) {
            (Some(true), Some(atom)) => {
                self.points.push(Point {
                    number,
                    atom,
                    leaving: id,
                    outside: None,
                    is_added: false,
                });
            }
            (Some(false), _) => {
                let free = Topology::new(&self.part, ValenceMode::Default).free_direction(id);
                self.add_hydrogen(id, self.part.pos(id) + free, number, None);
            }
            _ => {}
        }
    }

    pub fn remove(&mut self, i: usize) {
        let p = self.points.remove(i);
        if p.is_added {
            self.part.atoms.remove(p.leaving);
            self.part.bonds.retain(|_, b| b.begin != p.leaving && b.end != p.leaving);
        }
    }

    /// Give a point another number; one that has it gets the old one.
    pub fn renumber(&mut self, i: usize, number: u8) {
        let old = self.points[i].number;
        if let Some(p) = self.points.iter_mut().find(|p| p.number == number) {
            p.number = old;
        }
        self.points[i].number = number;
    }

    /// Everything that keeps this from becoming a monomer.
    pub fn problems(&self, about: &About, library: &Library) -> Vec<&'static str> {
        let mut out = Vec::new();
        let code = about.code.trim();
        if about.class.is_none()
            || code.is_empty()
            || about.needs_analog() && about.analog.is_empty()
        {
            out.push("Mandatory fields must be filled.");
        }
        out.extend(text_problems(about));
        if let Some(class) = about.class {
            let held =
                |key: &str, text: &str| library.has_but(self.editing.as_deref(), key, text, class);
            if !code.is_empty() && held("alias", code) {
                out.push("The code must be unique amongst peptide, RNA, or CHEM monomers.");
            }
            let taken = |key: &str, t: &str| !t.is_empty() && held(key, t);
            if taken("aliasHELM", about.helm.trim()) {
                out.push("The HELM alias must be unique amongst peptide or RNA monomers.");
            }
            if taken("aliasBILN", about.biln.trim()) {
                out.push("The BILN alias must be unique amongst peptide and CHEM monomers.");
            }
        }
        let kinds: Vec<&str> = about.modifications.iter().map(|m| m.trim()).collect();
        if kinds.iter().any(|m| m.is_empty()) {
            out.push("Each modification type must be filled in, or taken away.");
        }
        if (1..kinds.len()).any(|i| kinds[i..].contains(&kinds[i - 1])) {
            out.push("The same modification type cannot be given twice.");
        }
        if self.points.is_empty() {
            out.push("The monomer must have at least one attachment point.");
        }
        let sides = self.points.iter().filter(|p| p.number > 2).count() as u8;
        if self.points.iter().any(|p| p.number > 2 + sides) {
            out.push("Attachment point numbers must be in order, but R1 and R2 may be skipped.");
        }
        out.extend(self.structure_problems());
        out
    }

    fn structure_problems(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        let stays = |a: Id| !self.points.iter().any(|p| p.leaving == a);
        if !self.part.bonds.values().any(|b| stays(b.begin) && stays(b.end) && can_attach(b)) {
            out.push(NO_STRUCTURE);
        }
        if !self.part.is_connected() {
            out.push("All monomers must have a continuous structure.");
        }
        out
    }

    /// Why this could not take part in the presets of the library any more, for
    /// a monomer that is being changed.
    pub fn preset_problem(&self, about: &About, library: &Library) -> Option<String> {
        let key = self.editing.as_deref()?;
        let needed = library.points_for_presets(key);
        let class = crate::monomers::class_of(library.template(key)?);
        let name = match class {
            Class::Base => "Base",
            Class::Phosphate => "Phosphate",
            _ => "Sugar",
        };
        let has = |r: &String| self.points.iter().any(|p| format!("R{}", p.number) == **r);
        if needed.iter().all(has) && (needed.is_empty() || about.class == Some(class)) {
            return None;
        }
        let needed: Vec<String> = needed.into_iter().collect();
        let points = match &needed[..] {
            [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
            _ => needed.concat(),
        };
        Some(format!(
            "The changes made to the monomer prevent it from participating in a preset. The \
             monomer must be a {name} and contain {points} attachment points."
        ))
    }

    /// The template of a monomer that was changed, with its key. With the same
    /// type and code it takes the place of the old one and keeps its key, so
    /// that presets still find it; otherwise it is another monomer.
    pub fn changed_template(&self, about: &About, library: &Library) -> Option<(String, Value)> {
        let (key, mut new) = self.template(about)?;
        let old_key = self.editing.as_deref()?;
        let old = library.template(old_key)?;
        if new["class"] == old["class"] && new["alias"] == old["alias"] {
            new["id"] = old["id"].clone();
            return Some((old_key.into(), new));
        }
        // Aliases that were not changed belong to the old one.
        for alias in ["aliasHELM", "aliasBILN"] {
            if new[alias] == old[alias]
                && let Some(new) = new.as_object_mut()
            {
                new.remove(alias);
            }
        }
        Some((key, new))
    }

    /// Something unusual that does not stop it.
    pub fn warning(&self, class: Class) -> Option<&'static str> {
        let (labels, text) = usual(class);
        let odd = |p: &Point| {
            let label = self.part.atoms.get(p.leaving).map(|a| a.label.as_str());
            labels.get(usize::from(p.number) - 1).is_some_and(|l| Some(*l) != label)
        };
        self.points.iter().any(odd).then_some(text)
    }

    /// The new template, with its key.
    pub fn template(&self, about: &About) -> Option<(String, Value)> {
        let class = about.class?;
        let ket: Value = serde_json::from_str(&ket::write(&self.part)).ok()?;
        let (mut atoms, bonds) = (ket["mol0"]["atoms"].clone(), ket["mol0"]["bonds"].clone());
        let center = self.part.bounds()?.center();
        for a in atoms.as_array_mut()? {
            let at = |i: usize| a["location"][i].as_f64();
            // Files have y going up.
            let (x, y) = (at(0)? - center.x, at(1)? + center.y);
            let round = |v: f64| (v * 1000.0).round() / 1000.0;
            a["location"] = json!([round(x), round(y), 0]);
        }
        let order = ket::atom_order(&self.part);
        let index = |id: Id| order.iter().position(|a| *a == id);
        let mut points: Vec<&Point> = self.points.iter().collect();
        points.sort_by_key(|p| p.number);
        let mut list = Vec::new();
        for p in points {
            let side = ["left", "right", "side"][usize::from(p.number - 1).min(2)];
            list.push(json!({
                "attachmentAtom": index(p.atom)?,
                "leavingGroup": {"atoms": [index(p.leaving)?]},
                "type": side,
                "label": format!("R{}", p.number),
            }));
        }
        let (name, helm) = match class {
            Class::Peptide => ("AminoAcid", "PEPTIDE"),
            Class::Sugar => ("Sugar", "RNA"),
            Class::Base => ("Base", "RNA"),
            Class::Phosphate => ("Phosphate", "RNA"),
            Class::Nucleotide => ("RNA", "RNA"),
            Class::Chem => ("CHEM", "CHEM"),
        };
        let code = about.code.trim();
        let full = Some(about.name.trim()).filter(|n| !n.is_empty()).unwrap_or(code);
        let id = format!("{code}___{full}");
        let mut out = json!({
            "type": "monomerTemplate",
            "id": id,
            "class": name,
            "classHELM": helm,
            "alias": code,
            "fullName": full,
            "atoms": atoms,
            "bonds": bonds,
            "attachmentPoints": list,
        });
        let analog = match class {
            Class::Sugar => "R",
            Class::Phosphate => "P",
            Class::Chem => "",
            _ => &about.analog,
        };
        let optional = [
            ("naturalAnalogShort", analog),
            ("aliasHELM", about.helm.trim()),
            ("aliasBILN", about.biln.trim()),
        ];
        for (key, text) in optional {
            if !text.is_empty() {
                out[key] = text.into();
            }
        }
        let kinds: Vec<&str> = about.modifications.iter().map(|m| m.trim()).collect();
        let kinds: Vec<&str> = kinds.into_iter().filter(|m| !m.is_empty()).collect();
        if !kinds.is_empty() {
            out["modificationTypes"] = kinds.into();
        }
        Some((format!("monomerTemplate-{id}"), out))
    }

    /// Put the monomer where its atoms were. Bonds to the rest stay.
    pub fn replace(&self, s: &mut Struct, key: &str, template: &Value) -> Id {
        let links = self.outer_links(s);
        s.delete(&s.selection_of(&self.atoms));
        self.put(s, key, template, &links)
    }

    /// Bonds to monomers outside, which would go with the atoms.
    fn outer_links(&self, s: &Struct) -> BTreeMap<Id, Link> {
        let link = |p: &Point| match p.outside? {
            Outside::Link(id) => Some((id, s.links.get(id)?.clone())),
            Outside::Atom(_) => None,
        };
        self.points.iter().filter_map(link).collect()
    }

    /// Add the monomer, with its bonds to what is outside.
    fn put(&self, s: &mut Struct, key: &str, template: &Value, links: &BTreeMap<Id, Link>) -> Id {
        let center = self.part.bounds().map_or(Vec2::default(), |b| b.center());
        s.add_template(key, template);
        let text = |k: &str| template[k].as_str().unwrap_or_default().to_string();
        let mut value = serde_json::Map::new();
        value.insert("type".into(), "monomer".into());
        let new = Monomer { template: text("id"), alias: text("alias"), pos: center, value };
        let id = s.monomers.add(new);
        for p in &self.points {
            let end = LinkEnd::Monomer(id, format!("R{}", p.number));
            match p.outside {
                Some(Outside::Atom(atom)) if s.atoms.contains(atom) => {
                    s.links.add(Link::new([end, LinkEnd::Atoms(vec![atom])], false));
                }
                Some(Outside::Link(link)) => {
                    let Some(mut link) = links.get(&link).cloned() else { continue };
                    for old in link.ends.iter_mut().filter(|e| e.monomer().is_none()) {
                        *old = end.clone();
                    }
                    s.links.add(link);
                }
                _ => {}
            }
        }
        id
    }
}
