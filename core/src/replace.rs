//! Monomers and presets of the library in a sequence: in the place of letters
//! that are there, or between two of them. Also breaking a strand.

use std::collections::{BTreeMap, BTreeSet};

use crate::geom::{Vec2, v2};
use crate::model::{Id, Struct};
use crate::monomers::{Class, Entry, Kinds, Library, LinkEnd, Preset, STEP};
use crate::scene::Item;
use crate::strands::{Cell, Node, Sort};

/// Whether letters can be replaced by something.
#[derive(Debug, Clone, PartialEq)]
pub enum Swap {
    Fits,
    /// Something gets lost, so ask first.
    Ask(&'static str),
    Refuse(String),
}

pub const NO_ROOM: &str = "No available attachment points to establish bonds for merge.";

/// What the end of a bond on a letter is.
#[derive(Clone, Copy, PartialEq)]
enum End {
    Start,
    Finish,
    Side,
}

fn end_of(n: &Node, id: Id, point: &str) -> End {
    match point {
        "R1" if id == n.first => End::Start,
        "R2" if id == n.last => End::Finish,
        _ => End::Side,
    }
}

impl Struct {
    /// Whether an entry of the library can take the place of these letters.
    pub fn can_replace(
        &self,
        letters: &[Node],
        entry: &Entry,
        in_sync: bool,
        library: &Library,
    ) -> Swap {
        let ids = letters.iter().map(|n| n.first).collect();
        let base = library.base_of(entry);
        if base.is_some() && in_sync && self.letters_of(&ids).has_pairs {
            return Swap::Refuse(
                "Modification of bases is disabled in sync mode when both the sense and \
                 antisense strands are selected. Go to non-sync mode for base modification."
                    .into(),
            );
        }
        let has = |key: &Option<String>, point: &str| {
            key.as_deref().and_then(|k| library.entry(k)).is_some_and(|e| e.kind.has_point(point))
        };
        let preset = entry.is_preset.then(|| library.preset(&entry.key)).flatten();
        if let Some(p) = &preset {
            let [sugar, _, phosphate] = &p.parts;
            let end = if phosphate.is_some() { phosphate } else { sugar };
            if !has(sugar, "R1") || !has(end, "R2") {
                return Swap::Refuse(NO_ROOM.into());
            }
        }
        let kinds = Kinds::of(self);
        let mut is_side_lost = false;
        for n in letters {
            for (id, point) in self.outer_ends(n) {
                match end_of(n, id, &point) {
                    End::Side => {
                        let class = self.monomers.get(id).map(|m| kinds.get(m).class);
                        is_side_lost |= match &preset {
                            None => !entry.kind.has_point(&point),
                            Some(p) => !has(&part_like(p, class), &point),
                        };
                    }
                    _ if preset.is_none() && !entry.kind.has_point(&point) => {
                        return Swap::Refuse(format!(
                            "The monomer lacks {point} attachment point and cannot be inserted \
                             at current position"
                        ));
                    }
                    _ => {}
                }
            }
        }
        if letters.iter().any(|n| n.sort == Sort::Linker) {
            return Swap::Ask(
                "Symbol @ can represent multiple monomers, all of them are going to be deleted. \
                 Do you want to proceed?",
            );
        }
        if is_side_lost {
            return Swap::Ask(
                "Side chain connections will be deleted during replacement. Do you want to \
                 proceed?",
            );
        }
        Swap::Fits
    }

    /// The bonds that lead out of a letter, by its own end of each.
    fn outer_ends(&self, n: &Node) -> Vec<(Id, String)> {
        let mine = |e: &LinkEnd| e.monomer().is_some_and(|m| n.monomers.contains(&m));
        let mut out = Vec::new();
        for l in self.links.values().filter(|l| !l.is_hydrogen()) {
            for i in 0..2 {
                if let LinkEnd::Monomer(id, point) = &l.ends[i]
                    && mine(&l.ends[i])
                    && !mine(&l.ends[1 - i])
                {
                    out.push((*id, point.clone()));
                }
            }
        }
        out
    }

    /// Put an entry of the library in the place of each of these letters. The
    /// bonds go over to it as far as it has the points for them, and bases
    /// across follow when both strands are edited.
    pub fn replace_letters(
        &mut self,
        letters: &[Node],
        entry: &Entry,
        in_sync: bool,
        library: &Library,
    ) -> BTreeSet<Id> {
        let base = library.base_of(entry).filter(|_| in_sync);
        let mirrors = base.map(|b| self.mirrors(letters, b, library)).unwrap_or_default();
        let mut out = BTreeSet::new();
        for n in letters {
            let next = self.links.values().find_map(|l| {
                let is_end = |e: &LinkEnd| *e == LinkEnd::Monomer(n.last, "R2".into());
                let i = l.ends.iter().position(is_end)?;
                l.ends[1 - i].monomer()
            });
            let kinds = Kinds::of(self);
            let leads = next
                .and_then(|id| self.monomers.get(id))
                .is_some_and(|m| kinds.get(m).class == Class::Phosphate);
            // A nucleoside before a phosphate of its own keeps that one.
            let is_bare = n.sort == Sort::Nucleoside && leads;
            let Some(pos) = self.monomers.get(n.first).map(|m| m.pos) else { continue };
            let Some(new) = self.place(entry, pos, !is_bare, false, library) else { continue };
            self.hand_over(n, &new, &kinds, entry.is_preset);
            out.extend(new.monomers);
        }
        for m in mirrors {
            self.put_template(m.base, &m.key, library);
        }
        out
    }

    /// Move the bonds of a letter to another one, and take the letter away.
    fn hand_over(&mut self, old: &Node, new: &Node, kinds: &Kinds, is_preset: bool) {
        let class_of = |s: &Struct, id: Id| s.monomers.get(id).map(|m| kinds.get(m).class);
        let now = Kinds::of(self);
        // Which of the new monomers stands for which of the old.
        let mut like: BTreeMap<Id, Id> = BTreeMap::new();
        for id in &old.monomers {
            let same =
                |n: &&Id| self.monomers.get(**n).map(|m| now.get(m).class) == class_of(self, *id);
            let to = if is_preset { new.monomers.iter().find(same) } else { new.monomers.first() };
            to.map(|to| like.insert(*id, *to));
        }
        let mut used: BTreeSet<(Id, String)> = new
            .monomers
            .iter()
            .flat_map(|id| self.points_in_use(*id).into_iter().map(|p| (*id, p)))
            .collect();
        let mine = |e: &LinkEnd| e.monomer().is_some_and(|m| old.monomers.contains(&m));
        // The chain goes first, so that nothing on the side takes its points.
        let on_side = |l: &crate::monomers::Link| {
            l.ends.iter().any(|e| {
                matches!(e, LinkEnd::Monomer(id, p) if mine(e) && end_of(old, *id, p) == End::Side)
            })
        };
        let mut links: Vec<Id> = self
            .links
            .iter()
            .filter(|(_, l)| l.ends.iter().filter(|e| mine(e)).count() == 1)
            .map(|(id, _)| id)
            .collect();
        links.sort_by_key(|id| self.links.get(*id).is_some_and(on_side));
        let mut lost = Vec::new();
        for id in links {
            let Some(l) = self.links.get(id) else { continue };
            let is_hydrogen = l.is_hydrogen();
            let Some(i) = l.ends.iter().position(mine) else { continue };
            let LinkEnd::Monomer(from, point) = l.ends[i].clone() else { continue };
            let to = match end_of(old, from, &point) {
                End::Start if !is_hydrogen => Some(new.first),
                End::Finish if !is_hydrogen => Some(new.last),
                _ => like.get(&from).copied(),
            };
            let fits = |to: &Id| {
                let points = self.monomers.get(*to).map(|m| now.get(m));
                is_hydrogen
                    || points.is_some_and(|k| k.has_point(&point))
                        && used.insert((*to, point.clone()))
            };
            match to.filter(fits) {
                Some(to) => {
                    if let Some(l) = self.links.get_mut(id) {
                        l.ends[i] = LinkEnd::Monomer(to, point);
                    }
                }
                None => lost.push(id),
            }
        }
        for id in lost {
            self.links.remove(id);
        }
        self.delete(&old.monomers.iter().map(|m| Item::Monomer(*m)).collect());
    }

    /// Put an entry on the canvas, as the letter it makes.
    fn place(
        &mut self,
        entry: &Entry,
        at: Vec2,
        with_phosphate: bool,
        with_side: bool,
        library: &Library,
    ) -> Option<Node> {
        let node = |sort, monomers: Vec<Id>, first, last, base| Node {
            sort,
            letter: String::new(),
            monomers,
            first,
            last,
            base,
            modified: [false; 3],
            is_bare: false,
        };
        if !entry.is_preset {
            let id = library.add(self, &entry.key, at)?;
            let sort = match entry.kind.class {
                Class::Peptide => Sort::Peptide,
                Class::Phosphate => Sort::Phosphate,
                Class::Nucleotide => Sort::Whole,
                _ => Sort::Linker,
            };
            return Some(node(sort, vec![id], id, id, None));
        }
        let Preset { parts: [sugar, base, phosphate], is_left, .. } = library.preset(&entry.key)?;
        let sugar = library.add(self, &sugar?, at)?;
        let base = base.and_then(|k| library.add(self, &k, at + v2(0.0, STEP)));
        let is_left = is_left && with_side;
        let beside = at + v2(if is_left { -STEP } else { STEP }, 0.0);
        let phosphate =
            phosphate.filter(|_| with_phosphate).and_then(|k| library.add(self, &k, beside));
        if let Some(b) = base {
            self.add_link((sugar, "R3"), (b, "R1"), false);
        }
        let (mut first, mut last) = (sugar, sugar);
        if let Some(p) = phosphate {
            if is_left {
                self.add_link((p, "R2"), (sugar, "R1"), false);
                first = p;
            } else {
                self.add_link((sugar, "R2"), (p, "R1"), false);
                last = p;
            }
        }
        let monomers = [Some(sugar), phosphate, base].into_iter().flatten().collect();
        let sort = match (base, phosphate) {
            // It brings its own phosphate for what comes before.
            _ if is_left => Sort::Linker,
            (Some(_), Some(_)) => Sort::Nucleotide,
            (Some(_), None) => Sort::Nucleoside,
            _ => Sort::Linker,
        };
        Some(node(sort, monomers, first, last, base))
    }

    /// Put an entry of the library between two letters of a strand, either of
    /// which may be missing.
    pub fn insert_entry(
        &mut self,
        entry: &Entry,
        before: Option<&Node>,
        after: Option<&Node>,
        library: &Library,
    ) -> Result<Node, &'static str> {
        let below = || self.bounds().map_or(v2(1.25, 1.25), |b| v2(b.min.x, b.max.y + 2.0 * STEP));
        let at = before
            .and_then(|n| self.monomers.get(n.last))
            .map_or_else(below, |m| m.pos + v2(STEP, 0.0));
        let missing = "There is no such monomer in the library.";
        let node = self.place(entry, at, true, true, library).ok_or(missing)?;
        self.link_letter(before, &node, after, library)?;
        Ok(node)
    }

    /// Break a strand after a letter. A phosphate that led on goes as well if
    /// asked to.
    pub fn break_after(&mut self, n: &Node, and_phosphate: bool) {
        let is_end = |e: &LinkEnd| *e == LinkEnd::Monomer(n.last, "R2".into());
        self.links.retain(|_, l| l.is_hydrogen() || !l.ends.iter().any(is_end));
        if and_phosphate && n.sort == Sort::Nucleotide {
            self.delete(&[Item::Monomer(n.last)].into());
        }
    }

    /// What the minus key does between two columns of a pair of strands:
    /// close a gap in the lower strand, or break the strand that is not the
    /// one being edited. Returns whether anything changed.
    pub fn break_across(
        &mut self,
        columns: &[[Cell; 2]],
        at: usize,
        is_lower: bool,
        library: &Library,
    ) -> Result<bool, &'static str> {
        let Some(left) = at.checked_sub(1).and_then(|i| columns.get(i)) else { return Ok(false) };
        let rest = columns.get(at..).unwrap_or_default();
        let lower = |c: &[Cell; 2]| !matches!(c[1], Cell::Blank);
        let nucleic = |c: &&[Cell; 2]| c[0].node().is_some_and(Node::is_nucleic);
        if lower(left)
            && rest.first().is_some_and(|c| !lower(c))
            && rest.iter().find(nucleic).is_some_and(|c| !lower(c))
        {
            let next = rest.iter().find(|c| lower(c)).and_then(|c| c[1].node());
            let (Some(from), Some(to)) = (next, left[1].node()) else { return Ok(false) };
            let bare = from.sort == Sort::Nucleoside;
            self.join_nodes((from.last, bare), (to.first, to.is_nucleic()), library)?;
            return Ok(true);
        }
        let on_dash = rest.first().is_some_and(|c| c[0] == Cell::Dash);
        if is_lower
            && lower(left)
            && !on_dash
            && let Some(n) = left[0].node()
        {
            self.break_after(n, false);
            return Ok(true);
        }
        let full = |c: &[Cell; 2]| c.iter().all(|c| *c != Cell::Blank);
        if full(left)
            && let Some(right) = rest.first().filter(|c| full(c))
            && let Some(n) = right[1].node()
        {
            self.break_after(n, false);
            return Ok(true);
        }
        Ok(false)
    }
}

/// The part of a preset that takes over from a monomer of this class.
fn part_like(p: &Preset, class: Option<Class>) -> Option<String> {
    let i = match class? {
        Class::Sugar => 0,
        Class::Base => 1,
        Class::Phosphate => 2,
        _ => return None,
    };
    p.parts[i].clone()
}
