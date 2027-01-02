//! Keeping what is known of stereocenters when Indigo moves the atoms.

use super::*;

impl Struct {
    /// Indigo's Clean Up and its adding of H atoms flatten structures that have
    /// depth, without wedges instead, and Clean Up may move an atom to the other
    /// side of a wedge. Give centers that are not as in `old` their wedges again.
    pub fn keep_stereo(&mut self, old: &Struct) {
        let (before, after) = (heavy(old), heavy(self));
        let label = |s: &Struct, id: Id| s.atoms.get(id).map(|a| a.label.to_lowercase());
        let is_same = before.len() == after.len()
            && before.iter().zip(&after).all(|(a, z)| label(old, *a) == label(self, *z));
        if !is_same {
            return;
        }
        let now: BTreeMap<Id, Id> = before.into_iter().zip(after).collect();
        for part in old.components() {
            let is_marked =
                |b: &crate::model::Bond| matches!(b.stereo, BondStereo::Up | BondStereo::Down);
            let has_wedges = old.bonds.values().any(|b| part.contains(&b.begin) && is_marked(b));
            let Some(new) = part.iter().find_map(|id| now.get(id)) else { continue };
            if part.len() > MOST || (!has_wedges && !old.has_depth(&part)) {
                continue;
            }
            let was = Balls::new(old, &part);
            let hands = was.hands.iter().map(|(i, near, sign)| {
                let id = |j: usize| was.ids.get(j).and_then(|id| now.get(id)).copied();
                (now.get(&was.ids[*i]).copied(), near.map(id), *sign)
            });
            let hands: Vec<Hand> =
                hands.filter_map(|(id, near, sign)| Some((id?, near, sign))).collect();
            let mut b = Balls::new(self, &self.component_of(*new));
            if was.is_axial || b.is_axial || hands.is_empty() {
                continue;
            }
            let hands = b.adopt(&hands);
            let is_kept = |(i, near, sign): &(usize, [usize; 4], f64)| {
                let same = b.hands.iter().find(|(c, ..)| c == i);
                same.is_some_and(|(_, order, s)| sign * s * parity(near, order) > 0.0)
            };
            if hands.iter().all(is_kept) {
                continue;
            }
            if !has_wedges && self.restore_depth(old, &now, &part, &b, &hands) {
                continue;
            }
            b.hands = hands;
            b.open.clear();
            b.is_flat = true;
            b.drawn.iter_mut().for_each(|p| p[2] = 0.0);
            let at = b.drawn.clone();
            self.put_in_space(&b, &at);
        }
    }

    /// If the atoms are where they were, they can have their depth back. New H
    /// atoms of centers go opposite to the three others.
    fn restore_depth(
        &mut self,
        old: &Struct,
        now: &BTreeMap<Id, Id>,
        part: &BTreeSet<Id>,
        b: &Balls,
        hands: &[(usize, [usize; 4], f64)],
    ) -> bool {
        let moved = |id: &Id| now.get(id).is_some_and(|z| old.pos(*id).dist(self.pos(*z)) > 0.01);
        if part.iter().any(moved) {
            return false;
        }
        let depth: BTreeMap<Id, f64> =
            part.iter().filter_map(|id| Some((*now.get(id)?, old.atoms.get(*id)?.z))).collect();
        let mut at = b.drawn.clone();
        for (i, id) in b.ids.iter().enumerate() {
            // H atoms have the depth of what they are at.
            let from = depth.get(id).or_else(|| depth.get(b.ids.get(*b.near[i].first()?)?));
            at[i][2] = from.copied().unwrap_or_default() * UNIT;
        }
        for (i, near, _) in hands {
            let [h] = near.iter().filter(|j| b.number[**j] == 1).collect::<Vec<_>>()[..] else {
                continue;
            };
            let others = near.iter().filter(|j| *j != h);
            let sum = others.fold([0.0; 3], |v, j| add(v, unit(sub(at[*j], at[*i]))));
            at[*h] = sub(at[*i], mul(unit(sum), 0.75 * UNIT));
        }
        for (id, p) in b.ids.iter().zip(&at) {
            if let Some(a) = self.atoms.get_mut(*id) {
                a.pos = v2(p[0] / UNIT, -p[1] / UNIT);
                a.z = p[2] / UNIT;
            }
        }
        true
    }
}

/// Atoms that are not H, in the order in which files have them.
fn heavy(s: &Struct) -> Vec<Id> {
    let is_heavy = |id: &Id| s.atoms.get(*id).is_some_and(|a| a.label != "H");
    crate::ket::atom_order(s).into_iter().filter(is_heavy).collect()
}

/// 1 if one order becomes the other by an even number of swaps, -1 if by an odd
/// number, 0 if they are not of the same.
fn parity(a: &[usize; 4], z: &[usize; 4]) -> f64 {
    let Some(at) = a.iter().map(|x| z.iter().position(|y| y == x)).collect::<Option<Vec<_>>>()
    else {
        return 0.0;
    };
    let swaps = (0..4).flat_map(|i| (0..i).map(move |j| (j, i))).filter(|(j, i)| at[*j] > at[*i]);
    if swaps.count() % 2 == 0 { 1.0 } else { -1.0 }
}
