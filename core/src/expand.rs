//! Monomers shown as the atoms they are made of.
//!
//! A monomer in a file carries an `expanded` flag, which is what Indigo's
//! `expandMonomers` sets. The atoms themselves are not written out: they come
//! from the monomer's template, which the document carries with it.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::geom::{Vec2, v2};
use crate::ket;
use crate::model::{Bond, BondKind, BondStereo, Id, Struct};
use crate::monomers::LinkEnd;
use crate::scene::Item;

/// Where an attachment point of an expanded monomer leads.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub name: String,
    /// The atom a bond to another monomer starts from.
    pub atom: Id,
    /// The atoms that go away when the point is used.
    pub leaving: Vec<Id>,
}

/// Every monomer shown as atoms, drawn together.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub atoms: Struct,
    /// Which monomer each atom belongs to.
    pub owner: BTreeMap<Id, Id>,
    /// Links that are bonds in here, and so are not drawn on their own.
    pub joined: Vec<Id>,
    /// Where each attachment point of each monomer ended up.
    pub points: BTreeMap<(Id, String), Id>,
}

impl Part {
    /// Where a bond to this attachment point should end.
    pub fn point_at(&self, monomer: Id, name: &str) -> Option<Vec2> {
        let atom = self.points.get(&(monomer, name.to_string()))?;
        Some(self.atoms.atoms.get(*atom)?.pos)
    }

    /// The atoms of one monomer.
    pub fn atoms_of(&self, monomer: Id) -> impl Iterator<Item = Vec2> + '_ {
        let mine = self.owner.iter().filter(move |(_, m)| **m == monomer);
        mine.filter_map(|(a, _)| Some(self.atoms.atoms.get(*a)?.pos))
    }
}

/// Something that hangs on a monomer.
struct Branch {
    /// The attachment point it hangs on.
    point: String,
    monomers: Vec<Id>,
    atoms: Vec<Id>,
}

/// A monomer drawn out: its atoms, its bonds, and its attachment points.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub atoms: Struct,
    pub points: Vec<Point>,
}

impl Struct {
    /// Whether this monomer is shown as atoms.
    pub fn is_expanded(&self, id: Id) -> bool {
        self.monomers.get(id).is_some_and(|m| m.value.get("expanded") == Some(&Value::Bool(true)))
    }

    /// Show a monomer as atoms, or as itself again.
    pub fn set_monomer_expanded(&mut self, id: Id, expanded: bool) {
        if let Some(m) = self.monomers.get_mut(id) {
            m.value.insert("expanded".into(), Value::Bool(expanded));
        }
    }

    /// The template a monomer is made from.
    pub fn template_of(&self, id: Id) -> Option<&Value> {
        let m = self.monomers.get(id)?;
        let key = format!("monomerTemplate-{}", m.template);
        let find = |k: &String| *k == key || *k == m.template;
        self.unknown.defs.iter().find(|(k, _)| find(k)).map(|(_, v)| v)
    }

    /// The atoms a monomer is made of, where they belong on the canvas, with
    /// the leaving groups of every point that is in use already taken out.
    /// Nothing comes back for a monomer whose template holds no atoms, such
    /// as an unresolved one or a choice of several.
    pub fn monomer_atoms(&self, id: Id) -> Option<Drawn> {
        let m = self.monomers.get(id)?;
        let template = self.template_of(id)?;
        if template["type"] != "monomerTemplate" {
            return None;
        }
        let (piece, places) = ket::read_molecule(template, None)?;
        if piece.atoms.is_empty() {
            return None;
        }
        let at = |i: usize| places.get(i).copied().flatten();
        let names = crate::monomers::point_names(template);
        let mut atoms = piece;
        let listed = template["attachmentPoints"].as_array().into_iter().flatten();
        let points: Vec<Point> = listed
            .zip(names)
            .filter_map(|(p, name)| {
                let leaving = p["leavingGroup"]["atoms"].as_array().into_iter().flatten();
                Some(Point {
                    name,
                    atom: at(p["attachmentAtom"].as_u64()? as usize)?,
                    leaving: leaving.filter_map(|a| at(a.as_u64()? as usize)).collect(),
                })
            })
            .collect();

        // Where it sits, with the shift Indigo gives an expanded monomer.
        let shift = m.value.get("transformation").and_then(|t| {
            let s = t.get("shift")?;
            Some(v2(s.get("x")?.as_f64()?, 0.0 - s.get("y")?.as_f64()?))
        });
        let by = m.pos + shift.unwrap_or(Vec2::default());
        for a in atoms.atoms.values_mut() {
            a.pos = a.pos + by;
        }

        // The points that lead somewhere lose their leaving groups.
        let used = self.points_in_use(id);
        let gone: Vec<Id> = points
            .iter()
            .filter(|p| used.contains(&p.name))
            .flat_map(|p| p.leaving.clone())
            .collect();
        let sel = gone.into_iter().map(Item::Atom).collect();
        atoms.delete(&sel);
        Some(Drawn { atoms, points })
    }

    /// Show one monomer as atoms, or as itself again, and make room for it as
    /// Ketcher does: what hangs on it moves aside, along the line for
    /// monomers next to it, and up or down for those above and below.
    pub fn unfold(&mut self, id: Id, expanded: bool) {
        if self.is_expanded(id) == expanded {
            return;
        }
        if let (Some(drawn), Some(center)) =
            (self.monomer_atoms(id), self.monomers.get(id).map(|m| m.pos))
        {
            self.make_room(id, &drawn, center, if expanded { 1.0 } else { -1.0 });
        }
        self.set_monomer_expanded(id, expanded);
    }

    fn make_room(&mut self, id: Id, drawn: &Drawn, center: Vec2, sign: f64) {
        let size = |s: &Struct| s.bounds().map_or(Vec2::default(), |b| b.max - b.min);
        let own = size(&drawn.atoms);
        let branches = self.branches(id);
        let place = |m: &Id| self.monomers.get(*m).map(|m| m.pos - center);
        // Those in line with it, and those on a single bond just off the line.
        let mut line: BTreeSet<Id> = BTreeSet::new();
        for m in branches.iter().flat_map(|b| &b.monomers) {
            let Some(at) = place(m) else { continue };
            let near = || {
                let is_it = |e: &LinkEnd| matches!(e, LinkEnd::Monomer(o, _) if o == m);
                let mut own = self.links.values().filter(|l| l.ends.iter().any(is_it));
                let only = own.next().filter(|_| own.next().is_none());
                let on_line = |e: &LinkEnd| matches!(e, LinkEnd::Monomer(o, _) if line.contains(o));
                only.is_some_and(|l| l.ends.iter().any(on_line))
            };
            if at.y.abs() < 0.5 || at.y.abs() < 2.0 && near() {
                line.insert(*m);
            }
        }
        let open = line.iter().filter(|m| self.is_expanded(**m));
        let tallest = open.filter_map(|m| Some(size(&self.monomer_atoms(*m)?.atoms).y));
        let tall = tallest.fold(0.0, f64::max);
        let (across, down) = (own.x / 2.0, ((own.y - tall) / 2.0).max(0.0));
        let toward = |d: f64| if d == 0.0 { 0.0 } else { d.signum() };
        let mut moves: Vec<(Item, Vec2)> = Vec::new();
        for b in &branches {
            for m in &b.monomers {
                let Some(at) = place(m) else { continue };
                let by = if line.contains(m) {
                    v2(toward(at.x) * across, 0.0)
                } else {
                    v2(0.0, toward(at.y) * down)
                };
                moves.push((Item::Monomer(*m), by));
            }
            // Atoms alone keep their bond as it is; others go along.
            let point = drawn.points.iter().find(|p| p.name == b.point);
            let by = match point.and_then(|p| drawn.atoms.atoms.get(p.atom)) {
                Some(a) if b.monomers.is_empty() => a.pos - center,
                _ => {
                    let sum = b.atoms.iter().fold(Vec2::default(), |s, a| s + self.pos(*a));
                    let mean = sum * (1.0 / b.atoms.len().max(1) as f64) - center;
                    let far = mean.len().max(1e-9);
                    v2(mean.x / far * own.x / 2.0, mean.y / far * own.y / 2.0)
                }
            };
            moves.extend(b.atoms.iter().map(|a| (Item::Atom(*a), by)));
        }
        for (item, by) in moves {
            match item {
                Item::Monomer(m) => {
                    if let Some(m) = self.monomers.get_mut(m) {
                        m.pos = m.pos + by * sign;
                    }
                }
                Item::Atom(a) => {
                    if let Some(a) = self.atoms.get_mut(a) {
                        a.pos = a.pos + by * sign;
                    }
                }
                _ => {}
            }
        }
    }

    /// What hangs on a monomer, one part for each bond unless they meet again.
    fn branches(&self, id: Id) -> Vec<Branch> {
        let mut near: BTreeMap<Item, Vec<Item>> = BTreeMap::new();
        let mut join = |a: Item, b: Item| {
            near.entry(a).or_default().push(b);
            near.entry(b).or_default().push(a);
        };
        for b in self.bonds.values() {
            join(Item::Atom(b.begin), Item::Atom(b.end));
        }
        let items = |e: &LinkEnd| match e {
            LinkEnd::Monomer(m, _) => vec![Item::Monomer(*m)],
            LinkEnd::Atoms(atoms) => atoms.iter().map(|a| Item::Atom(*a)).collect(),
        };
        let mut starts = Vec::new();
        for l in self.links.values() {
            let [a, b] = &l.ends;
            for (one, other) in [(a, b), (b, a)] {
                if let LinkEnd::Monomer(m, point) = one
                    && *m == id
                {
                    starts.push((point.clone(), items(other)));
                }
            }
            for a in items(a) {
                items(b).into_iter().for_each(|b| join(a, b));
            }
        }
        let mut seen = BTreeSet::from([Item::Monomer(id)]);
        let mut out = Vec::new();
        for (point, start) in starts {
            let mut branch = Branch { point, monomers: Vec::new(), atoms: Vec::new() };
            let mut queue = std::collections::VecDeque::from(start);
            while let Some(i) = queue.pop_front() {
                if !seen.insert(i) {
                    continue;
                }
                match i {
                    Item::Monomer(m) => branch.monomers.push(m),
                    Item::Atom(a) => branch.atoms.push(a),
                    _ => {}
                }
                queue.extend(near.get(&i).into_iter().flatten().copied());
            }
            out.push(branch);
        }
        out
    }

    /// Turn a monomer into plain atoms and bonds for good.
    pub fn ungroup_monomer(&mut self, id: Id) {
        self.unfold(id, true);
        let Some(drawn) = self.monomer_atoms(id) else { return };
        let map = self.merge(&drawn.atoms);
        let at = |name: &str| {
            let p = drawn.points.iter().find(|p| p.name == name)?;
            map.get(&p.atom).copied()
        };
        for link in self.links.ids().collect::<Vec<_>>() {
            let Some(l) = self.links.get_mut(link) else { continue };
            let mut is_lost = false;
            for end in &mut l.ends {
                if let LinkEnd::Monomer(m, point) = end
                    && *m == id
                {
                    match at(point) {
                        Some(atom) => *end = LinkEnd::Atoms(vec![atom]),
                        None => is_lost = true,
                    }
                }
            }
            let plain = match &l.ends {
                [LinkEnd::Atoms(a), LinkEnd::Atoms(b)] => match (&a[..], &b[..]) {
                    ([a], [b]) => Some((*a, *b)),
                    _ => None,
                },
                _ => None,
            };
            if is_lost || plain.is_some() {
                self.links.remove(link);
            }
            if let Some((a, b)) = plain {
                self.bonds.add(Bond::new(a, b, BondKind::Single, BondStereo::None));
            }
        }
        self.monomers.remove(id);
    }

    /// Which attachment points of a monomer have a bond on them.
    pub fn points_in_use(&self, id: Id) -> Vec<String> {
        let ends = self.links.values().filter(|l| !l.is_hydrogen()).flat_map(|l| l.ends.clone());
        ends.filter_map(|e| match e {
            LinkEnd::Monomer(m, point) if m == id => Some(point),
            _ => None,
        })
        .collect()
    }

    /// Every monomer that is shown as atoms, with those atoms.
    pub fn expanded_monomers(&self) -> BTreeMap<Id, Drawn> {
        let ids = self.monomers.ids().filter(|id| self.is_expanded(*id));
        ids.filter_map(|id| Some((id, self.monomer_atoms(id)?))).collect()
    }

    /// All the monomers that are shown as atoms, as one molecule: the bonds
    /// between two of them are real bonds there, so the atoms they join count
    /// their hydrogens the way they should. Also says which monomer each atom
    /// and bond came from, and which links have become bonds.
    pub fn expanded_part(&self) -> Option<Part> {
        let drawn = self.expanded_monomers();
        if drawn.is_empty() {
            return None;
        }
        let mut whole = Struct::default();
        let mut owner: BTreeMap<Id, Id> = BTreeMap::new();
        // Where each monomer's attachment points ended up in the whole.
        let mut points: BTreeMap<(Id, String), Id> = BTreeMap::new();
        for (id, d) in &drawn {
            let map = whole.merge(&d.atoms);
            owner.extend(map.values().map(|a| (*a, *id)));
            for p in &d.points {
                if let Some(atom) = map.get(&p.atom) {
                    points.insert((*id, p.name.clone()), *atom);
                }
            }
        }
        let mut joined = Vec::new();
        for (link, l) in self.links.iter().filter(|(_, l)| !l.is_hydrogen()) {
            let ends: Vec<Option<&Id>> = l
                .ends
                .iter()
                .map(|e| match e {
                    LinkEnd::Monomer(m, point) => points.get(&(*m, point.clone())),
                    LinkEnd::Atoms(_) => None,
                })
                .collect();
            if let (Some(Some(a)), Some(Some(b))) = (ends.first(), ends.get(1)) {
                whole.bonds.add(Bond::new(**a, **b, BondKind::Single, BondStereo::None));
                joined.push(link);
            }
        }
        Some(Part { atoms: whole, owner, joined, points })
    }
}
