//! Sugars as open chains: a zigzag like those of Ketcher's templates, or a
//! Fischer projection. Rings with a free OH at their first carbon open, and for
//! Haworth projections chains close again.

use super::*;
use crate::model::{AttachmentPoint, Bond, SGroup, SGroupKind};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Chain {
    Zigzag,
    Fischer,
}

/// Groups at the ends of a Fischer projection.
const ENDS: [&str; 3] = ["CHO", "CH2OH", "COOH"];
/// How far a Fischer projection bends away from the viewer at each carbon.
const BEND: f64 = 0.25;

impl Struct {
    /// Draw the sugars of these parts as open chains.
    pub fn open_chain(&mut self, parts: &[BTreeSet<Id>], how: Chain) -> Result<(), NoShape> {
        let mut is_any = false;
        for part in parts {
            let mut new = self.clone();
            if new.draw_chain(part, how).is_some() {
                *self = new;
                is_any = true;
            }
        }
        if is_any { Ok(()) } else { Err(NoShape::NoChain) }
    }

    /// Close the chain of a sugar to a ring, six-membered if that is possible for
    /// an aldose, otherwise five-membered. Its new center stays open. Returns the
    /// atoms that there are now.
    pub(super) fn close_chain(&mut self, part: &BTreeSet<Id>) -> Option<BTreeSet<Id>> {
        if part.len() > MOST || !Balls::new(self, part).rings.is_empty() {
            return None;
        }
        let mut new = self.clone();
        let part = new.draw_chain(part, Chain::Zigzag)?;
        let b = Balls::new(&new, &part);
        let (path, first) = b.sugar_chain(None)?;
        let free = |k: usize| path.get(k).and_then(|i| new.free_oxygen(&b, *i));
        let six = (first == 0).then(|| free(4)).flatten();
        let closing = six.or_else(|| free(first + 3))?;
        let carbon = path[first];
        let old = b.carbonyl(carbon)?;
        let bond = new.bond_between(b.ids[carbon], b.ids[old])?;
        new.bonds.get_mut(bond)?.kind = BondKind::Single;
        let (begin, end) = (b.ids[carbon], b.ids[closing]);
        new.bonds.add(Bond::new(begin, end, BondKind::Single, BondStereo::None));
        let lost: BTreeSet<usize> = new.hydrogens_of(&b, closing).collect();
        new.delete(&lost.iter().map(|i| Item::Atom(b.ids[*i])).collect());
        *self = new;
        Some(part.into_iter().filter(|a| self.atoms.contains(*a)).collect())
    }

    /// H atoms that are drawn at this atom.
    fn hydrogens_of<'a>(&'a self, b: &'a Balls, at: usize) -> impl Iterator<Item = usize> + 'a {
        let is = |j: &usize| *j < b.ids.len() && self.is_plain_hydrogen(b.ids[*j]);
        b.near[at].iter().copied().filter(is)
    }

    /// The O of an OH at this atom.
    fn free_oxygen(&self, b: &Balls, at: usize) -> Option<usize> {
        b.near[at].iter().copied().find(|j| {
            *j < b.ids.len()
                && b.number[*j] == 8
                && b.near[*j].iter().filter(|k| b.number[**k] != 1).count() == 1
                && self.atoms.get(b.ids[*j]).is_some_and(|a| a.charge == 0)
                && b.kind(at, *j) == Some(BondKind::Single)
        })
    }

    /// The names and H atoms of a Fischer projection are only for that: draw a
    /// chain that has them as a zigzag. Returns the atoms that there are now.
    pub(super) fn leave_fischer(&mut self, part: &BTreeSet<Id>) -> Option<BTreeSet<Id>> {
        if self.named_ends(part).is_empty() {
            return None;
        }
        if part.len() > MOST || !Balls::new(self, part).rings.is_empty() {
            return None;
        }
        let mut new = self.clone();
        let part = new.draw_chain(part, Chain::Zigzag)?;
        *self = new;
        Some(part)
    }

    /// Draw these parts again as the projections that they are, straight. Returns the
    /// atoms of those that are any.
    pub fn tidy_projections(&mut self, parts: &[BTreeSet<Id>]) -> BTreeSet<Id> {
        let front = self.heavy_bonds();
        let mut done = BTreeSet::new();
        for part in parts.iter().filter(|p| self.has_depth(p)).cloned().collect::<Vec<_>>() {
            let in_part = |b: &Id| self.bonds.get(*b).is_some_and(|b| part.contains(&b.begin));
            let is_haworth = front.keys().any(in_part);
            let is_fischer = !self.named_ends(&part).is_empty();
            let one = std::slice::from_ref(&part);
            let is_drawn = (is_haworth && self.haworth(one).is_ok())
                || (is_fischer && self.open_chain(one, Chain::Fischer).is_ok());
            // Atoms H may be new.
            if let Some(a) = part.iter().find(|a| is_drawn && self.atoms.contains(**a)) {
                done.extend(self.component_of(*a));
            }
        }
        done
    }

    fn named_ends(&self, part: &BTreeSet<Id>) -> Vec<Id> {
        let is_end = |g: &SGroup| {
            g.is_contracted()
                && ENDS.contains(&g.name.as_str())
                && g.atoms.iter().all(|a| part.contains(a))
        };
        self.sgroups.iter().filter(|(_, g)| is_end(g)).map(|x| x.0).collect()
    }

    /// Returns the atoms that there are now.
    fn draw_chain(&mut self, part: &BTreeSet<Id>, how: Chain) -> Option<BTreeSet<Id>> {
        if part.len() > MOST {
            return None;
        }
        for id in self.named_ends(part) {
            self.sgroups.remove(id);
        }

        let b = Balls::new(self, part);
        if b.is_axial {
            return None;
        }
        let mut drawn_h: BTreeSet<usize> = (0..b.ids.len())
            .filter(|i| {
                self.is_plain_hydrogen(b.ids[*i])
                    && b.near[*i].len() == 1
                    && b.number[b.near[*i][0]] == 6
            })
            .collect();
        let id = |j: usize| b.ids.get(j).copied().filter(|_| !drawn_h.contains(&j));
        let hands = b.hands.iter().map(|(i, near, sign)| (b.ids[*i], near.map(id), *sign));
        let hands: Vec<Hand> =
            hands.filter(|(_, near, _)| near.iter().flatten().count() >= 3).collect();
        let labels: BTreeMap<Id, Option<String>> = part
            .iter()
            .filter_map(|id| Some((*id, self.atoms.get(*id)?.stereo_label.clone())))
            .collect();

        // Only a flat chain has a zigzag that can stay the way it is.
        let is_bent = !b.rings.is_empty() || self.has_depth(part);
        let mut opened = None;
        if !b.rings.is_empty() {
            let ring = sugar_rings(&b).pop().filter(|_| b.rings.len() == 1)?;
            let sides = [ring[1], ring[ring.len() - 1]];
            let (carbon, oxygen) =
                sides.into_iter().find_map(|i| Some((i, self.free_oxygen(&b, i)?)))?;
            self.bonds.remove(self.bond_between(b.ids[carbon], b.ids[ring[0]])?);
            let bond = self.bond_between(b.ids[carbon], b.ids[oxygen])?;
            self.bonds.get_mut(bond)?.kind = BondKind::Double;
            opened = Some(b.ids[carbon]);
            drawn_h.extend(self.hydrogens_of(&b, oxygen).collect::<Vec<_>>());
        }
        for bond in self.bonds.values_mut() {
            if part.contains(&bond.begin) && bond.kind != BondKind::Double {
                bond.stereo = BondStereo::None;
            }
        }
        // What is known of the centers is in `hands` now.
        for id in part {
            if let Some(a) = self.atoms.get_mut(*id) {
                a.z = 0.0;
            }
        }
        // A new double bond may have been a wedge.
        for bond in opened.iter().flat_map(|c| self.bonds_of(*c)).collect::<Vec<_>>() {
            self.bonds.get_mut(bond)?.stereo = BondStereo::None;
        }
        self.delete(&drawn_h.iter().map(|i| Item::Atom(b.ids[*i])).collect());

        let mut part: BTreeSet<Id> =
            part.iter().copied().filter(|a| self.atoms.contains(*a)).collect();
        let bare = Balls::new(self, &part);
        let opened = opened.and_then(|id| bare.ids.iter().position(|a| *a == id));
        let (path, _) = bare.sugar_chain(opened)?;
        let path: Vec<Id> = path.iter().map(|i| bare.ids[*i]).collect();
        if how == Chain::Fischer {
            for (i, id) in bare.ids.iter().enumerate() {
                if !path[1..path.len() - 1].contains(id) {
                    continue;
                }
                let from = self.atoms.get(*id)?;
                let h = Atom { rgroup: from.rgroup, ..Atom::new("H", from.pos) };
                for _ in bare.near[i].iter().filter(|j| **j >= bare.ids.len()) {
                    let new = self.atoms.add(h.clone());
                    self.bonds.add(Bond::new(*id, new, BondKind::Single, BondStereo::None));
                    part.insert(new);
                }
            }
        }

        let mut b = Balls::new(self, &part);
        let index: BTreeMap<Id, usize> = b.ids.iter().enumerate().map(|(i, a)| (*a, i)).collect();
        let centers = std::mem::take(&mut b.open);
        b.hands = b.adopt(&hands);
        b.hands.retain(|(i, ..)| centers.contains(i));
        b.open = centers.into_iter().filter(|i| b.hands.iter().all(|(c, ..)| c != i)).collect();
        b.is_flat = how == Chain::Zigzag;
        let path: Vec<usize> = path.iter().filter_map(|a| index.get(a).copied()).collect();
        let is_right = is_bent || b.is_second_right(&path);
        let at = b.lay_chain(&path, how, is_right)?;
        // The chain stays where it was, whatever atoms H come and go beside it.
        let n = b.ids.len();
        let chain = |all: &[Point]| mean(&path.iter().map(|i| all[*i]).collect::<Vec<_>>());
        let by = sub(sub(chain(&b.drawn), mean(&b.drawn[..n])), sub(chain(&at), mean(&at[..n])));
        b.drawn.iter_mut().for_each(|p| *p = add(*p, by));
        self.put_in_space(&b, &at);
        for (i, id) in b.ids.iter().enumerate() {
            let old = labels.get(id).cloned().flatten();
            let is_center = b.hands.iter().any(|(c, ..)| *c == i);
            if let Some(a) = self.atoms.get_mut(*id) {
                a.stereo_label = if is_center {
                    Some(old.unwrap_or_else(|| "abs".into()))
                } else {
                    old.filter(|_| b.open.contains(&i))
                };
            }
        }
        if how == Chain::Fischer {
            self.name_ends(&b, &path);
        }
        Some(part)
    }

    /// Show the ends of a chain as CHO, CH2OH or COOH.
    fn name_ends(&mut self, b: &Balls, path: &[usize]) {
        for (end, next) in [(path[0], path[1]), (path[path.len() - 1], path[path.len() - 2])] {
            let n = b.ids.len();
            let out: Vec<usize> =
                b.near[end].iter().copied().filter(|j| *j < n && *j != next).collect();
            let is_double = b.carbonyl(end).is_some();
            let is_free = self.free_oxygen(b, end).is_some();
            let name = match (out.len(), is_double, is_free) {
                (1, true, _) => ENDS[0],
                (1, _, true) => ENDS[1],
                (2, true, true) => ENDS[2],
                _ => continue,
            };
            let atoms = std::iter::once(end).chain(out).map(|i| b.ids[i]).collect();
            let mut group = SGroup::new(SGroupKind::Superatom, atoms);
            group.name = name.into();
            group.expanded = Some(false);
            group.attachment_points =
                vec![AttachmentPoint { atom: b.ids[end], ..AttachmentPoint::default() }];
            self.sgroups.add(group);
        }
    }
}

impl Balls {
    fn kind(&self, a: usize, z: usize) -> Option<BondKind> {
        let same = |x: &&(usize, usize, BondKind)| (x.0, x.1) == (a, z) || (x.0, x.1) == (z, a);
        self.bonds.iter().find(same).map(|x| x.2)
    }

    /// The O of a C=O.
    fn carbonyl(&self, at: usize) -> Option<usize> {
        let is = |j: &usize| self.number[*j] == 8 && self.kind(at, *j) == Some(BondKind::Double);
        self.near[at].iter().copied().find(is)
    }

    /// The carbon chain of a sugar without a ring, from the end that is nearer to
    /// its aldehyde or ketone, and where in the chain that is.
    fn sugar_chain(&self, opened: Option<usize>) -> Option<(Vec<usize>, usize)> {
        if !self.rings.is_empty() {
            return None;
        }
        let n = self.ids.len();
        let others = |i: usize| {
            self.near[i].iter().filter(|j| matches!(self.number[**j], 7 | 8 | 16)).count()
        };
        let mut best: Option<((usize, usize, bool), Vec<usize>)> = None;
        let mut paths: Vec<Vec<usize>> =
            (0..n).filter(|i| self.number[*i] == 6).map(|i| vec![i]).collect();
        while let Some(path) = paths.pop() {
            let last = path[path.len() - 1];
            for j in &self.near[last] {
                let is_next = *j < n && self.number[*j] == 6 && !path.contains(j);
                if is_next && self.kind(last, *j) == Some(BondKind::Single) {
                    paths.push(path.iter().copied().chain([*j]).collect());
                }
            }
            let first = path.iter().position(|i| self.carbonyl(*i).is_some() && others(*i) == 1);
            let Some(first) = first.filter(|k| *k < 3) else { continue };
            if path.iter().filter(|i| others(**i) > 0).count() < 3 {
                continue;
            }
            let score = (path.len(), 3 - first, Some(path[first]) == opened);
            if best.as_ref().is_none_or(|(s, _)| score > *s) {
                best = Some((score, path));
            }
        }
        best.map(|((_, first, _), path)| (path, 3 - first))
    }

    /// Whether the second atom of a zigzag is on the right when the first is at the
    /// top, as in most of Ketcher's templates, and where the drawing does not say.
    fn is_second_right(&self, path: &[usize]) -> bool {
        let [a, b, c, ..] = path else { return true };
        let (along, out) =
            (sub(self.drawn[*c], self.drawn[*a]), sub(self.drawn[*b], self.drawn[*a]));
        cross(unit(along), unit(out))[2] > -0.1
    }

    /// Where the atoms go, y up and z to the viewer.
    fn lay_chain(&self, path: &[usize], how: Chain, is_right: bool) -> Option<Vec<Point>> {
        let n = self.ids.len();
        let mut at = self.drawn.clone();
        let middle = (path.len() - 1) as f64 / 2.0;
        for (k, i) in path.iter().enumerate() {
            let down = k as f64;
            let p = match how {
                Chain::Zigzag => [
                    if (k % 2 == 1) == is_right { 0.25 } else { -0.25 },
                    -down * 0.75_f64.sqrt(),
                    0.0,
                ],
                Chain::Fischer => [0.0, -down, -BEND * (down - middle).powi(2)],
            };
            at[*i] = mul(p, UNIT);
        }
        for (k, i) in path.iter().enumerate() {
            let mut out: Vec<usize> =
                self.near[*i].iter().copied().filter(|j| *j < n && !path.contains(j)).collect();
            out.sort_by_key(|j| (self.carbonyl(*i) != Some(*j), self.number[*j] == 1, *j));
            let on_right = (k % 2 == 1) == is_right;
            let side = if on_right { 0.0 } else { 180.0 };
            let (is_first, is_last) = (k == 0, k + 1 == path.len());
            let ways: &[f64] = match how {
                Chain::Zigzag if is_first && on_right => &[120.0, 0.0],
                Chain::Zigzag if is_first => &[60.0, 180.0],
                Chain::Zigzag if is_last && on_right => &[240.0, 0.0],
                Chain::Zigzag if is_last => &[300.0, 180.0],
                Chain::Zigzag if out.len() > 1 => &[side - 30.0, side + 30.0],
                Chain::Zigzag => &[side],
                Chain::Fischer if is_first && out.len() == 1 => &[90.0],
                Chain::Fischer if is_last && out.len() == 1 => &[-90.0],
                Chain::Fischer if is_first => &[60.0, 120.0],
                Chain::Fischer if is_last => &[-60.0, -120.0],
                Chain::Fischer => &[0.0, 180.0],
            };
            if out.len() > ways.len() {
                return None;
            }
            let front = if how == Chain::Fischer && !is_first && !is_last { 0.5 } else { 0.0 };
            let place = |at: &mut Vec<Point>, out: &[usize]| {
                for (j, way) in out.iter().zip(ways) {
                    self.hang(at, *j, *i, *way, front, 1.0);
                }
            };
            place(&mut at, &out);
            let hand = self.hands.iter().find(|(c, ..)| c == i);
            if let Some((_, near, sign)) = hand.filter(|_| how == Chain::Fischer) {
                let now = handedness(near.map(|j| (j < n).then(|| sub(at[j], at[*i]))));
                if now * sign < 0.0 {
                    out.reverse();
                    place(&mut at, &out);
                }
            }
        }
        // What hangs on the chain may be too large for this.
        let apart = |i: usize, j: usize| {
            let d = sub(at[i], at[j]);
            d[0].hypot(d[1]) > 0.5 * UNIT
        };
        let is_clear = (0..n).all(|i| (0..i).all(|j| apart(i, j)));
        (is_clear && (how == Chain::Zigzag || self.is_kept(&at))).then_some(at)
    }

    /// Place an atom this way from another, and what hangs on it behind.
    fn hang(&self, at: &mut [Point], i: usize, from: usize, way: f64, front: f64, turn: f64) {
        let (sin, cos) = way.to_radians().sin_cos();
        at[i] = add(at[from], mul([cos, sin, front], UNIT));
        let next: Vec<usize> =
            self.near[i].iter().copied().filter(|j| *j < self.ids.len() && *j != from).collect();
        let ways: &[f64] = match next.len() {
            1 => &[60.0 * turn],
            2 => &[60.0, -60.0],
            _ => &[0.0, 90.0, -90.0],
        };
        for (j, by) in next.iter().zip(ways) {
            self.hang(at, *j, i, way + by, 0.0, -turn);
        }
    }
}
