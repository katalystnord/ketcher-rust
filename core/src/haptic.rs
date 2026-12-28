//! Haptic bonds and attachment groups.
//!
//! In ferrocene the iron is bonded to each ring as a whole, not to one of its
//! atoms. Ketcher draws that as a bond that ends in the middle of an attachment
//! group: two or more atoms that are bonded to each other. A haptic bond can
//! also join two atoms, if exactly one of them is a metal of the right kind.
//!
//! They are kept apart from the ordinary bonds, so that rings, stereochemistry
//! and the length of a bond are worked out without them.

use std::collections::{BTreeMap, BTreeSet};

use crate::edit::Selection;
use crate::geom::{Rect, Vec2};
use crate::model::{Atom, Bond, BondStereo, Id, Pool, Struct};
use crate::scene::Item;

/// Atoms that a haptic bond holds on to together.
#[derive(Debug, Clone, PartialEq)]
pub struct AttachmentGroup {
    pub atoms: Vec<Id>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HapticEnd {
    Atom(Id),
    Group(Id),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Haptic {
    pub ends: [HapticEnd; 2],
}

/// One side of a haptic bond being drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Side {
    At(HapticEnd),
    /// A new carbon atom.
    New(Vec2),
}

/// The type Ketcher gives haptic bonds in molfiles, which have none for them.
const IN_MOLFILES: u8 = 11;

/// How much longer than others a new haptic bond is.
pub const LENGTH: f64 = 1.5;

pub const NOT_HAPTIC: &str = "Haptic bonds are permitted only between an attachment group and a \
    central atom, or between an atom and an element belonging to the transition metals, \
    lanthanoids, or actinoids.";
pub const ONLY_HAPTIC: &str = "Attachment groups can only participate in haptic bonds.";

const METALS: &str = "Sc Ti V Cr Mn Fe Co Ni Cu Y Zr Nb Mo Tc Ru Rh Pd Ag La Ce Pr Nd Pm Sm Eu \
    Gd Tb Dy Ho Er Tm Yb Lu Hf Ta W Re Os Ir Pt Au Ac Th Pa U Np Pu Am Cm Bk Cf Es Fm Md No Lr \
    Rf Db Sg Bh Hs Mt Ds Rg Cn";

/// Whether an element can be the center of a haptic bond to a single atom.
pub fn is_center(label: &str) -> bool {
    METALS.split(' ').any(|m| m == label)
}

impl Haptic {
    pub fn atoms(&self) -> impl Iterator<Item = Id> + '_ {
        self.ends.iter().filter_map(|e| if let HapticEnd::Atom(a) = e { Some(*a) } else { None })
    }

    pub fn group(&self) -> Option<Id> {
        self.ends.iter().find_map(|e| if let HapticEnd::Group(g) = e { Some(*g) } else { None })
    }

    pub fn joins(&self, a: HapticEnd, b: HapticEnd) -> bool {
        self.ends == [a, b] || self.ends == [b, a]
    }
}

impl Struct {
    /// The middle of an attachment group.
    pub fn group_center(&self, group: Id) -> Option<Vec2> {
        let atoms = &self.attachment_groups.get(group)?.atoms;
        let r = Rect::of_points(atoms.iter().filter_map(|a| self.atoms.get(*a)).map(|a| a.pos))?;
        Some(r.center())
    }

    pub fn haptic_pos(&self, end: HapticEnd) -> Option<Vec2> {
        match end {
            HapticEnd::Atom(a) => self.atoms.get(a).map(|a| a.pos),
            HapticEnd::Group(g) => self.group_center(g),
        }
    }

    /// Whether these two can have a haptic bond.
    pub fn can_be_haptic(&self, ends: [HapticEnd; 2]) -> bool {
        let label = |a: Id| self.atoms.get(a).map(|a| a.label.as_str());
        match ends {
            [HapticEnd::Group(_), HapticEnd::Group(_)] => false,
            [HapticEnd::Atom(a), HapticEnd::Atom(b)] => {
                let (Some(x), Some(y)) = (label(a), label(b)) else { return false };
                a != b && is_center(x) != is_center(y)
            }
            [HapticEnd::Atom(a), HapticEnd::Group(g)]
            | [HapticEnd::Group(g), HapticEnd::Atom(a)] => {
                self.atoms.contains(a) && self.attachment_groups.contains(g)
            }
        }
    }

    /// Bond two ends, in place of any other bond between them.
    pub fn add_haptic(&mut self, ends: [HapticEnd; 2]) -> Option<Id> {
        if !self.can_be_haptic(ends) {
            return None;
        }
        self.haptics.retain(|_, h| !h.joins(ends[0], ends[1]));
        if let [HapticEnd::Atom(a), HapticEnd::Atom(b)] = ends {
            self.bonds.retain(|_, old| !old.joins(a, b));
            self.update_stereo(&[a, b]);
        }
        Some(self.haptics.add(Haptic { ends }))
    }

    /// Draw a haptic bond, with new atoms where there are none to bond. One
    /// that cannot be is only drawn if `anyway`. Returns whether it can be.
    pub fn draw_haptic(&mut self, sides: [Side; 2], anyway: bool) -> bool {
        let known = sides.each_ref().map(|s| match s {
            Side::At(HapticEnd::Atom(a)) => Some(*a),
            _ => None,
        });
        let group = known.iter().flatten().find_map(|a| self.atoms.get(*a)?.rgroup);
        let ends = sides.map(|s| match s {
            Side::At(end) => end,
            Side::New(pos) => {
                HapticEnd::Atom(self.add_atom(Atom { rgroup: group, ..Atom::new("C", pos) }))
            }
        });
        // A new atom joins the S-groups of the one it is bonded to.
        match (ends, known) {
            ([_, HapticEnd::Atom(new)], [Some(old), None])
            | ([HapticEnd::Atom(new), _], [None, Some(old)]) => self.join_groups(&[new], old),
            _ => {}
        }
        let can = self.can_be_haptic(ends);
        if can {
            self.add_haptic(ends);
        } else if anyway && ends[0] != ends[1] {
            self.haptics.add(Haptic { ends });
        }
        can
    }

    /// Whether an atom could have this label, given its haptic bonds.
    pub fn label_fits_haptics(&self, atom: Id, label: &str) -> bool {
        self.haptics.values().all(|h| match h.ends {
            [HapticEnd::Atom(a), HapticEnd::Atom(b)] if a == atom || b == atom => {
                let other = if a == atom { b } else { a };
                let other = self.atoms.get(other).map_or("", |a: &Atom| a.label.as_str());
                is_center(label) != is_center(other)
            }
            _ => true,
        })
    }

    /// Whether the selection can become an attachment group: atoms that hang
    /// together, none of them in a group yet, and nothing else.
    pub fn can_group(&self, sel: &Selection) -> bool {
        let mut atoms = BTreeSet::new();
        for item in sel {
            match item {
                Item::Atom(a) => drop(atoms.insert(*a)),
                Item::Bond(_) => {}
                _ => return false,
            }
        }
        let touches = |b: &Id| {
            let b = self.bonds.get(*b);
            b.is_some_and(|b| atoms.contains(&b.begin) || atoms.contains(&b.end))
        };
        let bonds = sel.iter().filter_map(|i| if let Item::Bond(b) = i { Some(b) } else { None });
        atoms.len() >= 2
            && bonds.into_iter().all(touches)
            && self.attachment_groups.values().all(|g| g.atoms.iter().all(|a| !atoms.contains(a)))
            && self.hang_together(&atoms, &BTreeSet::new())
    }

    pub fn add_attachment_group(&mut self, atoms: &BTreeSet<Id>) -> Id {
        self.attachment_groups.add(AttachmentGroup { atoms: atoms.iter().copied().collect() })
    }

    /// Take away a group and the bonds to it. Its atoms stay.
    pub fn remove_attachment_group(&mut self, group: Id) {
        self.attachment_groups.remove(group);
        self.haptics.retain(|_, h| h.group() != Some(group));
    }

    pub fn has_haptic(&self, group: Id) -> bool {
        self.haptics.values().any(|h| h.group() == Some(group))
    }

    /// The group a selection is part of, if that is all it is.
    pub fn group_of_selection(&self, sel: &Selection) -> Option<Id> {
        let mut groups = sel.iter().filter_map(|i| match i {
            Item::AttachmentGroup(g) => Some(*g),
            _ => None,
        });
        let first = sel.iter().find_map(|i| if let Item::Atom(a) = i { Some(*a) } else { None });
        let id = match (groups.next(), groups.next()) {
            (Some(g), None) => g,
            (None, _) => {
                let first = first?;
                let mut of =
                    self.attachment_groups.iter().filter(|(_, g)| g.atoms.contains(&first));
                of.next().filter(|_| of.next().is_none())?.0
            }
            _ => return None,
        };
        let atoms = &self.attachment_groups.get(id)?.atoms;
        let inside = |i: &Item| match i {
            Item::Atom(a) => atoms.contains(a),
            Item::Bond(b) => self
                .bonds
                .get(*b)
                .is_some_and(|b| atoms.contains(&b.begin) && atoms.contains(&b.end)),
            Item::AttachmentGroup(_) => true,
            _ => false,
        };
        sel.iter().all(inside).then_some(id)
    }

    /// A group with its atoms and the bonds among them.
    pub fn select_group(&self, group: Id) -> Selection {
        let atoms = self.attachment_groups.get(group).map(|g| g.atoms.iter().copied().collect());
        let mut out = self.selection_of(&atoms.unwrap_or_default());
        out.insert(Item::AttachmentGroup(group));
        out
    }

    /// The groups that deleting these atoms and bonds would break into pieces.
    pub fn groups_split_by(&self, atoms: &BTreeSet<Id>, bonds: &BTreeSet<Id>) -> Vec<Id> {
        let split = |g: &AttachmentGroup| {
            let left: BTreeSet<Id> =
                g.atoms.iter().copied().filter(|a| !atoms.contains(a)).collect();
            let inside = |b: &Id| {
                let b = self.bonds.get(*b);
                b.is_some_and(|b| g.atoms.contains(&b.begin) && g.atoms.contains(&b.end))
            };
            let touched = left.len() < g.atoms.len() || bonds.iter().any(inside);
            touched && left.len() >= 2 && !self.hang_together(&left, bonds)
        };
        self.attachment_groups.iter().filter(|(_, g)| split(g)).map(|(id, _)| id).collect()
    }

    fn hang_together(&self, atoms: &BTreeSet<Id>, without: &BTreeSet<Id>) -> bool {
        let Some(first) = atoms.first() else { return false };
        let (mut seen, mut stack) = (BTreeSet::from([*first]), vec![*first]);
        while let Some(a) = stack.pop() {
            for (id, b) in self.bonds.iter() {
                let next = b.other(a);
                if (b.begin == a || b.end == a)
                    && !without.contains(&id)
                    && atoms.contains(&next)
                    && seen.insert(next)
                {
                    stack.push(next);
                }
            }
        }
        seen.len() == atoms.len()
    }

    /// The atoms joined to one over any bonds, haptic ones too.
    pub fn whole_of(&self, atom: Id) -> BTreeSet<Id> {
        let mut out = self.component_of(atom);
        loop {
            let mut more = BTreeSet::new();
            for h in self.haptics.values() {
                let ends = h.ends.map(|e| match e {
                    HapticEnd::Atom(a) => Some(a),
                    HapticEnd::Group(g) => self.attachment_groups.get(g)?.atoms.first().copied(),
                });
                let [Some(a), Some(b)] = ends else { continue };
                match (out.contains(&a), out.contains(&b)) {
                    (true, false) => more.extend(self.component_of(b)),
                    (false, true) => more.extend(self.component_of(a)),
                    _ => {}
                }
            }
            if more.is_empty() {
                return out;
            }
            out.extend(more);
        }
    }

    /// The same with ordinary bonds in place of haptic ones, and an atom `*` in
    /// the middle of each group, for files that know no better.
    pub(crate) fn with_plain_haptics(&self) -> Struct {
        let mut s = self.clone();
        let mut stars = BTreeMap::new();
        for (id, g) in self.attachment_groups.iter() {
            if let Some(pos) = self.group_center(id) {
                let rgroup = g.atoms.first().and_then(|a| self.atoms.get(*a)?.rgroup);
                stars.insert(id, s.atoms.add(Atom { rgroup, ..Atom::new("*", pos) }));
            }
        }
        for h in self.haptics.values() {
            let ends = h.ends.map(|e| match e {
                HapticEnd::Atom(a) => Some(a),
                HapticEnd::Group(g) => stars.get(&g).copied(),
            });
            if let [Some(a), Some(b)] = ends {
                s.bonds.add(Bond::new(a, b, IN_MOLFILES.into(), BondStereo::None));
            }
        }
        s.haptics = Pool::default();
        s.attachment_groups = Pool::default();
        s
    }

    /// Forget atoms that are gone, and what cannot be without them.
    pub(crate) fn tidy_haptics(&mut self) {
        let atoms = &self.atoms;
        self.attachment_groups.retain(|_, g| {
            g.atoms.retain(|a| atoms.contains(*a));
            g.atoms.len() >= 2
        });
        let groups = &self.attachment_groups;
        self.haptics.retain(|_, h| {
            h.ends.iter().all(|e| match e {
                HapticEnd::Atom(a) => atoms.contains(*a),
                HapticEnd::Group(g) => groups.contains(*g),
            })
        });
    }

    /// Let atom `to` take the place of `from`, which is about to go.
    pub(crate) fn merge_haptics(&mut self, from: Id, to: Id) {
        for g in self.attachment_groups.values_mut().filter(|g| g.atoms.contains(&from)) {
            let mut seen = BTreeSet::new();
            g.atoms.iter_mut().filter(|a| **a == from).for_each(|a| *a = to);
            g.atoms.retain(|a| seen.insert(*a));
        }
        let mut kept: Vec<Haptic> = Vec::new();
        self.haptics.retain(|_, h| {
            for e in &mut h.ends {
                if *e == HapticEnd::Atom(from) {
                    *e = HapticEnd::Atom(to);
                }
            }
            let new = h.ends[0] != h.ends[1] && !kept.iter().any(|k| k.joins(h.ends[0], h.ends[1]));
            kept.extend(new.then_some(*h));
            new
        });
        self.tidy_haptics();
    }

    /// Whether atom `to` can become `from` without spoiling a haptic bond.
    pub(crate) fn can_merge_haptics(&self, from: Id, to: Id) -> bool {
        let Some(label) = self.atoms.get(from).map(|a| a.label.as_str()) else { return true };
        let label = if label == "*" && self.bonds_of(from).len() == 1 { "C" } else { label };
        let ours = [HapticEnd::Atom(from), HapticEnd::Atom(to)];
        self.haptics.values().all(|h| match h.ends {
            [HapticEnd::Atom(a), HapticEnd::Atom(b)] => {
                match (ours.contains(&h.ends[0]), ours.contains(&h.ends[1])) {
                    (true, false) | (false, true) => {
                        let other = if ours.contains(&h.ends[0]) { b } else { a };
                        let other = self.atoms.get(other).map_or("", |a| a.label.as_str());
                        is_center(label) != is_center(other)
                    }
                    _ => true,
                }
            }
            _ => true,
        })
    }
}
