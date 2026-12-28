//! Making a nucleotide preset: a sugar with a base, a phosphate or both, out
//! of one drawn structure. Its atoms are marked as belonging to the parts;
//! each part becomes a monomer that the library does not list by itself.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{About, Draft, NO_STRUCTURE, Point, can_attach, text_problems};
use crate::model::{Atom, Bond, BondKind, BondStereo, Id, Struct};
use crate::monomers::{Class, Library, Link, LinkEnd, Preset};

/// Places of the parts, in the order of the tabs.
pub const BASE: usize = 0;
pub const SUGAR: usize = 1;
pub const PHOSPHATE: usize = 2;

const CLASSES: [Class; 3] = [Class::Base, Class::Sugar, Class::Phosphate];
/// What the codes of the parts end in, after that of the preset.
const ENDINGS: [&str; 3] = ["B", "S", "P"];

/// One part on its way to become a monomer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Part {
    /// The marked atoms.
    pub atoms: BTreeSet<Id>,
    pub about: About,
    /// The code follows that of the preset until the user changes it.
    pub is_own_code: bool,
    /// What leaves where it is joined to another part, if not the usual.
    leaving: BTreeMap<u8, String>,
}

/// What a preset has besides the structure of its [`Draft`].
#[derive(Debug, Clone, PartialEq)]
pub struct Nucleotide {
    pub code: String,
    pub parts: [Part; 3],
    /// The phosphate is at the 5' end of the sugar, on its left.
    pub is_left: bool,
    /// The side the attachment points spoke for last.
    guess: bool,
}

/// A bond between the sugar and another part: the atom and the attachment
/// point at either end, the sugar first.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Joint {
    part: usize,
    atoms: [Id; 2],
    numbers: [u8; 2],
}

impl Default for Nucleotide {
    fn default() -> Nucleotide {
        let part = |class| {
            let about = About { class: Some(class), ..About::default() };
            Part { about, ..Part::default() }
        };
        let parts = CLASSES.map(part);
        Nucleotide { code: String::new(), parts, is_left: false, guess: false }
    }
}

impl Nucleotide {
    /// Atoms of a part. Hydrogens that were added to its atoms go with it.
    pub fn atoms(&self, draft: &Draft, part: usize) -> BTreeSet<Id> {
        let marked = &self.parts[part].atoms;
        let added = draft.points.iter().filter(|p| p.is_added && marked.contains(&p.atom));
        let marked = marked.iter().copied().filter(|a| draft.part.atoms.contains(*a));
        marked.chain(added.map(|p| p.leaving)).collect()
    }

    /// Whether these atoms can be marked: they have to hang together.
    pub fn can_mark(draft: &Draft, atoms: &BTreeSet<Id>) -> bool {
        !atoms.is_empty() && draft.part.subset(atoms).0.is_connected()
    }

    pub fn mark(&mut self, draft: &Draft, part: usize, atoms: BTreeSet<Id>) {
        self.parts[part].atoms = atoms;
        self.follow(draft);
    }

    /// Name the preset; the parts are called after it.
    pub fn name(&mut self, code: &str) {
        self.code = code.into();
        for (part, ending) in self.parts.iter_mut().zip(ENDINGS) {
            if !part.is_own_code {
                let is_empty = code.is_empty();
                part.about.code = if is_empty { String::new() } else { format!("{code}{ending}") };
            }
        }
    }

    /// The attachment points tell on which side the phosphate is. To be called
    /// when they change.
    pub fn follow(&mut self, draft: &Draft) {
        let has = |part: usize, n: u8| self.points(draft, part).iter().any(|p| p.number == n);
        // One that is taken leaves the other for the phosphate.
        let side = |part: usize, when_first: bool| match (has(part, 1), has(part, 2)) {
            (true, false) => Some(when_first),
            (false, true) => Some(!when_first),
            _ => None,
        };
        let guess = match (side(SUGAR, false), side(PHOSPHATE, true)) {
            (Some(a), Some(b)) => a && b,
            (a, b) => a.or(b).unwrap_or(false),
        };
        if guess != self.guess {
            (self.guess, self.is_left) = (guess, guess);
        }
    }

    /// Attachment points of a part that lead out of the preset.
    pub fn points<'a>(&self, draft: &'a Draft, part: usize) -> Vec<&'a Point> {
        let atoms = self.atoms(draft, part);
        draft.points.iter().filter(|p| atoms.contains(&p.atom)).collect()
    }

    fn bonds_between<'a>(&self, draft: &'a Draft, a: usize, b: usize) -> Vec<&'a Bond> {
        let (a, b) = (self.atoms(draft, a), self.atoms(draft, b));
        let has = |s: &BTreeSet<Id>, bond: &Bond| s.contains(&bond.begin) || s.contains(&bond.end);
        draft.part.bonds.values().filter(|bond| has(&a, bond) && has(&b, bond)).collect()
    }

    fn joints(&self, draft: &Draft) -> Vec<Joint> {
        let sugar = self.atoms(draft, SUGAR);
        let to_phosphate = if self.is_left { [1, 2] } else { [2, 1] };
        let joint = |(part, numbers)| {
            let b = *self.bonds_between(draft, SUGAR, part).first()?;
            let is_begin = sugar.contains(&b.begin);
            let atoms = if is_begin { [b.begin, b.end] } else { [b.end, b.begin] };
            Some(Joint { part, atoms, numbers })
        };
        [(BASE, [3, 1]), (PHOSPHATE, to_phosphate)].into_iter().filter_map(joint).collect()
    }

    /// Attachment points where a part is joined to another, with what leaves.
    pub fn inner_points(&self, draft: &Draft, part: usize) -> Vec<(u8, String)> {
        let at = |j: Joint| match part {
            SUGAR => Some(j.numbers[0]),
            _ => (j.part == part).then_some(j.numbers[1]),
        };
        let numbers = self.joints(draft).into_iter().filter_map(at);
        numbers.map(|n| (n, self.leaving(part, n).to_string())).collect()
    }

    /// Where to write the numbers of those points: at the first atom, on the
    /// side of the second.
    pub fn inner_labels(&self, draft: &Draft) -> Vec<([Id; 2], u8)> {
        let both = |j: Joint| {
            let [a, b] = j.atoms;
            [([a, b], j.numbers[0]), ([b, a], j.numbers[1])]
        };
        self.joints(draft).into_iter().flat_map(both).collect()
    }

    fn leaving(&self, part: usize, number: u8) -> &str {
        let usual = match (part, number) {
            (SUGAR, 3) | (PHOSPHATE, _) => "O",
            _ => "H",
        };
        self.parts[part].leaving.get(&number).map_or(usual, String::as_str)
    }

    pub fn set_leaving(&mut self, part: usize, number: u8, label: &str) {
        self.parts[part].leaving.insert(number, label.into());
    }

    /// Whether a part is what is missing.
    pub fn lacks(&self, part: usize) -> bool {
        let is_there = |i: usize| !self.parts[i].atoms.is_empty();
        let is_enough = is_there(SUGAR) && (is_there(BASE) || is_there(PHOSPHATE));
        !is_enough && !is_there(part)
    }

    /// Atoms that no part has, or that more than one has.
    pub fn wrong_atoms(&self, draft: &Draft) -> BTreeSet<Id> {
        let parts = [0, 1, 2].map(|i| self.atoms(draft, i));
        let count = |id: &Id| parts.iter().filter(|p| p.contains(id)).count();
        draft.part.atoms.ids().filter(|id| count(id) != 1).collect()
    }

    /// What is wrong with the fields of a part. Empty ones will be filled in.
    pub fn text_problems(&self, part: usize) -> Vec<&'static str> {
        text_problems(&self.parts[part].about)
    }

    /// Everything that keeps this from becoming a preset.
    pub fn problems(&self, draft: &Draft, library: &Library) -> Vec<&'static str> {
        let mut out = Vec::new();
        let parts = [0, 1, 2].map(|i| self.atoms(draft, i));
        let count = |id: Id| parts.iter().filter(|p| p.contains(&id)).count();
        if draft.part.atoms.ids().any(|id| count(id) > 1) {
            out.push("Some atoms belong to multiple nucleotide components.");
        }
        if draft.part.atoms.ids().any(|id| count(id) == 0) {
            out.push(
                "Some atoms do not belong to any nucleotide component (sugar, base, or \
                 phosphate).",
            );
        }
        if [0, 1, 2].iter().any(|i| self.lacks(*i)) {
            out.push("Preset must contain at least two components, with sugar being one of them.");
        }
        let is_joined = |part: usize| {
            let bonds = self.bonds_between(draft, SUGAR, part);
            parts[part].is_empty() || matches!(bonds[..], [b] if can_attach(b))
        };
        if !is_joined(BASE) || !is_joined(PHOSPHATE) {
            out.push(
                "Sugar can only have one single bond with base and one single bond with \
                 phosphate.",
            );
        }
        if !self.bonds_between(draft, BASE, PHOSPHATE).is_empty() {
            out.push("Phosphate and base mustn't have a bond.");
        }
        let has = |part: usize, n: u8| self.points(draft, part).iter().any(|p| p.number == n);
        for j in self.joints(draft) {
            if has(SUGAR, j.numbers[0]) || has(j.part, j.numbers[1]) {
                out.push(if j.part == BASE {
                    "The bond between sugar and base must be established between R3 of the sugar \
                     and R1 of the base."
                } else {
                    "The bond between sugar and phosphate must be established between R2 of one \
                     monomer and R1 of the other."
                });
            }
        }
        let code = self.code.trim();
        if code.is_empty() {
            out.push("Mandatory fields must be filled.");
        } else if !code.chars().all(|c| c.is_ascii_alphanumeric() || "-_*".contains(c)) {
            out.push(
                "The preset code must consist only of uppercase and lowercase letters, numbers, \
                 hyphens (-), underscores (_), and asterisks (*).",
            );
        } else if library.has_preset(code) {
            out.push("The preset code must be unique amongst other presets.");
        }
        for part in (0..3).filter(|i| !parts[*i].is_empty()) {
            let more = match self.part(draft, part, false) {
                Some(d) => [self.text_problems(part), d.structure_problems()].concat(),
                None => vec![NO_STRUCTURE],
            };
            out.extend(more);
        }
        let mut seen = BTreeSet::new();
        out.retain(|p| seen.insert(*p));
        out
    }

    /// A part by itself, with attachment points where it was joined if asked.
    fn part(&self, draft: &Draft, part: usize, is_joined: bool) -> Option<Draft> {
        let atoms = self.atoms(draft, part);
        let (alone, map) = draft.part.subset(&atoms);
        let points = draft.points.iter().filter_map(|p| {
            let (atom, leaving) = (*map.get(&p.atom)?, *map.get(&p.leaving)?);
            Some(Point { atom, leaving, ..p.clone() })
        });
        let points = points.collect();
        let mut out = Draft { part: alone, points, atoms: BTreeSet::new(), editing: None };
        for j in self.joints(draft).into_iter().filter(|_| is_joined) {
            let end = match part {
                SUGAR => 0,
                _ if j.part == part => 1,
                _ => continue,
            };
            let (atom, number) = (*map.get(&j.atoms[end])?, j.numbers[end]);
            let new = Atom::new(self.leaving(part, number), draft.part.pos(j.atoms[1 - end]));
            let leaving = out.part.atoms.add(new);
            out.part.bonds.add(Bond::new(atom, leaving, BondKind::Single, BondStereo::None));
            out.points.push(Point { number, atom, leaving, outside: None, is_added: true });
        }
        Some(out)
    }

    /// Put the preset in the library, and its monomers where their atoms were.
    pub fn save(&self, draft: &Draft, library: &mut Library, s: &mut Struct) -> Option<()> {
        let code = self.code.trim();
        let mut made: [Option<(Draft, String, Value)>; 3] = [None, None, None];
        for (i, made) in made.iter_mut().enumerate() {
            if self.parts[i].atoms.is_empty() {
                continue;
            }
            let mut about = self.parts[i].about.clone();
            let instead = format!("{code}{}", ENDINGS[i]);
            for text in [&mut about.code, &mut about.name] {
                if text.trim().is_empty() {
                    text.clone_from(&instead);
                }
            }
            if i == BASE && about.analog.trim().is_empty() {
                about.analog = "X".into();
            }
            let part = self.part(draft, i, true)?;
            let (key, mut template) = part.template(&about)?;
            template["id"] = format!("{}___hidden", template["id"].as_str()?).into();
            template["hidden"] = true.into();
            *made = Some((part, format!("{key}___hidden"), template));
        }
        let links = draft.outer_links(s);
        s.delete(&s.selection_of(&draft.atoms));
        let mut new = [None; 3];
        for (new, made) in new.iter_mut().zip(&made) {
            let Some((part, key, template)) = made else { continue };
            library.add_own(key, template.clone());
            *new = Some(part.put(s, key, template, &links));
        }
        for j in self.joints(draft) {
            let ends = [(new[SUGAR]?, j.numbers[0]), (new[j.part]?, j.numbers[1])];
            let ends = ends.map(|(id, n)| LinkEnd::Monomer(id, format!("R{n}")));
            s.links.add(Link::new(ends, false));
        }
        let key = |i: usize| made[i].as_ref().map(|m| m.1.clone());
        let parts = [key(SUGAR), key(BASE), key(PHOSPHATE)];
        library.add_preset(&Preset { name: code.into(), parts, is_left: self.is_left });
        Some(())
    }
}
