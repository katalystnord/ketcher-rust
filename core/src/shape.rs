//! Shapes in space: a simple 3D structure from a flat drawing, and sugars as
//! Haworth projections or open chains.
//!
//! The 3D structure is for looking at, not for energies. Springs keep bonds,
//! angles and planes, atoms push each other away, and every stereocenter that
//! the drawing defines keeps its handedness. Afterwards the depth of the atoms
//! tells the handedness, so the wedges go. Only where the drawing leaves some
//! centers open do wedges stay at the others, since depth says something about
//! all of them. Such a structure is a flat picture of the shape, because Indigo
//! misreads wedges between atoms that have depth.

mod chain;
mod keep;

pub use chain::Chain;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::f64::consts::PI;

use crate::elements::element;
use crate::geom::v2;
use crate::model::{Atom, BondKind, BondStereo, Id, Struct};
use crate::scene::Item;
use crate::topology::{Topology, ValenceMode};

/// Length of a bond of a drawing, in angstrom.
const UNIT: f64 = 1.5;
/// More atoms than this take too long.
const MOST: usize = 150;

type Point = [f64; 3];

fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: Point, s: f64) -> Point {
    a.map(|x| x * s)
}
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: Point, b: Point) -> Point {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: Point) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: Point) -> Point {
    mul(a, 1.0 / len(a).max(1e-9))
}
fn mean(all: &[Point]) -> Point {
    mul(all.iter().fold([0.0; 3], |s, p| add(s, *p)), 1.0 / all.len().max(1) as f64)
}
/// Six times the volume between four points. The sign is their handedness.
fn volume([a, b, c, d]: [Point; 4]) -> f64 {
    dot(sub(a, d), cross(sub(b, d), sub(c, d)))
}

/// Handedness of an atom by where its neighbors are from it. One of the four may
/// be a hydrogen or a lone pair that is not drawn, opposite to the others.
fn handedness(at: [Option<Point>; 4]) -> f64 {
    match at.iter().position(Option::is_none) {
        None => volume(at.map(|p| unit(p.unwrap_or_default()))),
        Some(h) => {
            let v: Vec<Point> = at.iter().flatten().map(|p| unit(*p)).collect();
            let [a, b, c] = v[..] else { return 0.0 };
            dot(a, cross(b, c)) * if (3 - h).is_multiple_of(2) { 1.0 } else { -1.0 }
        }
    }
}

/// Handedness of an atom of a ring that goes clockwise from above, with this
/// neighbor above it. It is the kth of n, and `sides` are before and after it.
fn seen_from_above(order: [usize; 4], sides: [usize; 2], above: usize, [k, n]: [usize; 2]) -> f64 {
    // y is up, z to the front.
    let spoke = |k: usize| {
        let turn = -(k as f64) * 2.0 * PI / n as f64;
        [turn.cos(), 0.0, -turn.sin()]
    };
    let here = spoke(k);
    let place = |j: usize| match j {
        j if j == sides[0] => sub(spoke(k + n - 1), here),
        j if j == sides[1] => sub(spoke(k + 1), here),
        j if j == above => add(mul(here, 0.5), [0.0, 1.0, 0.0]),
        _ => add(mul(here, 0.5), [0.0, -1.0, 0.0]),
    };
    volume(order.map(place))
}

/// Smallest ring of each of these bonds, up to eight atoms.
fn small_rings(
    near: &[Vec<usize>],
    bonds: impl Iterator<Item = (usize, usize)>,
) -> Vec<Vec<usize>> {
    let (mut out, mut seen) = (Vec::new(), BTreeSet::new());
    for (a, z) in bonds {
        let mut from = BTreeMap::from([(a, a)]);
        let mut queue = VecDeque::from([(a, 1)]);
        while let Some((i, size)) = queue.pop_front() {
            if i == z || size > 8 {
                break;
            }
            for j in &near[i] {
                if (i, *j) != (a, z) && !from.contains_key(j) {
                    from.insert(*j, i);
                    queue.push_back((*j, size + 1));
                }
            }
        }
        if !from.contains_key(&z) {
            continue;
        }
        let mut ring = vec![z];
        while let Some(i) = ring.last().filter(|i| **i != a) {
            ring.push(from[i]);
        }
        if ring.len() <= 8 && seen.insert(ring.iter().copied().collect::<BTreeSet<_>>()) {
            out.push(ring);
        }
    }
    out
}

/// Why there is no shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoShape {
    TooLarge,
    /// The stereocenters cannot all be as they are drawn.
    Strained,
    /// Wedges at atoms that are flat or straight, as in allenes and biaryls.
    Axial,
    NoSugar,
    NoChain,
}

impl NoShape {
    pub fn text(self) -> &'static str {
        match self {
            NoShape::TooLarge => "This structure is too large for 3D optimization.",
            NoShape::Strained => {
                "No 3D structure was found in which all stereocenters are as drawn."
            }
            NoShape::Axial => {
                "Wedges at double bonds or aromatic rings cannot be kept in a 3D structure."
            }
            NoShape::NoSugar => {
                "There is no sugar here: a ring of five or six atoms, one of them O, or a \
                 chain that can close to one."
            }
            NoShape::NoChain => {
                "This needs a single sugar: a ring whose first carbon has a free OH, or a \
                 chain with a C=O."
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Form {
    Linear,
    Planar,
    Tetrahedral,
}

/// A center with its neighbors, of which one may be H, and its handedness.
type Hand = (Id, [Option<Id>; 4], f64);

/// Atoms with their hydrogens, and where they are in the drawing.
struct Balls {
    ids: Vec<Id>,
    /// Number of each atom, hydrogens that are not drawn included.
    number: Vec<i32>,
    near: Vec<Vec<usize>>,
    bonds: Vec<(usize, usize, BondKind)>,
    form: Vec<Form>,
    rings: Vec<Vec<usize>>,
    /// y up, z to the viewer; wedges stand out.
    drawn: Vec<Point>,
    /// Handedness of centers: four neighbors in order, and the sign of the
    /// volume between them.
    hands: Vec<(usize, [usize; 4], f64)>,
    /// Centers that the drawing leaves open.
    open: Vec<usize>,
    /// Wedges at atoms that are not tetrahedral.
    is_axial: bool,
    /// To be drawn flat, with wedges.
    is_flat: bool,
}

impl Balls {
    fn new(s: &Struct, atoms: &BTreeSet<Id>) -> Balls {
        let t = Topology::new(s, ValenceMode::Default);
        let ids: Vec<Id> = atoms.iter().copied().collect();
        let index: BTreeMap<Id, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let atom = |id: Id| s.atoms.get(id).expect("an atom of the structure");
        let mut number: Vec<i32> =
            ids.iter().map(|id| element(&atom(*id).label).map_or(6, |e| e.number as i32)).collect();
        let mut drawn: Vec<Point> = ids
            .iter()
            .map(|id| [atom(*id).pos.x * UNIT, -atom(*id).pos.y * UNIT, atom(*id).z * UNIT])
            .collect();
        let has_depth = drawn.iter().any(|p| (p[2] - drawn[0][2]).abs() > 0.1);
        let mut near = vec![Vec::new(); ids.len()];
        let mut bonds = Vec::new();
        for b in s.bonds.values() {
            if let (Some(a), Some(z)) = (index.get(&b.begin), index.get(&b.end)) {
                bonds.push((*a, *z, b.kind));
                near[*a].push(*z);
                near[*z].push(*a);
            }
        }
        for (i, id) in ids.iter().enumerate() {
            let mut n = t.info(*id).implicit_h.max(0) as usize;
            // The lone pair of a sulfoxide or phosphine counts as one more.
            n += usize::from(matches!(number[i], 15 | 16 | 34) && near[i].len() + n == 3);
            let heavy = near[i].clone();
            for k in 0..n {
                let away =
                    heavy.iter().fold([0.0; 3], |v, j| add(v, unit(sub(drawn[i], drawn[*j]))));
                let away = if len(away) < 0.1 { [0.3, 1.0, 0.0] } else { unit(away) };
                // Several spread out around the free side.
                let turn = (k as f64 - (n as f64 - 1.0) / 2.0) * 1.9;
                let (sin, cos) = turn.sin_cos();
                let at = [away[0] * cos - away[1] * sin, away[0] * sin + away[1] * cos, away[2]];
                let new = number.len();
                number.push(1);
                drawn.push(add(drawn[i], at));
                near.push(vec![i]);
                near[i].push(new);
                bonds.push((i, new, BondKind::Single));
            }
        }
        let mut b = Balls {
            form: vec![Form::Tetrahedral; number.len()],
            ids,
            number,
            near,
            bonds,
            rings: Vec::new(),
            drawn,
            hands: Vec::new(),
            open: Vec::new(),
            is_axial: false,
            is_flat: false,
        };
        b.rings = small_rings(&b.near, b.bonds.iter().map(|(a, z, _)| (*a, *z)));
        b.find_forms();
        b.find_hands(s, &index, has_depth);
        b.find_open();
        b
    }

    fn find_forms(&mut self) {
        let n = self.number.len();
        let (mut doubles, mut triple) = (vec![0; n], vec![false; n]);
        for (a, z, kind) in &self.bonds {
            for i in [*a, *z] {
                match kind {
                    BondKind::Double => doubles[i] += 1,
                    BondKind::Aromatic => doubles[i] = doubles[i].max(1),
                    BondKind::Triple => triple[i] = true,
                    _ => {}
                }
            }
        }
        for i in 0..n {
            // Sulfones and phosphates have double bonds but are not flat.
            let is_flat = matches!(self.number[i], 5..=8) && doubles[i] > 0;
            if triple[i] || (doubles[i] > 1 && self.near[i].len() == 2) {
                self.form[i] = Form::Linear;
            } else if is_flat || (self.number[i] == 16 && doubles[i] == 1 && self.near[i].len() < 3)
            {
                self.form[i] = Form::Planar;
            }
        }
        // N next to a flat atom is flat itself, as in amides.
        let flat: Vec<bool> = self.form.iter().map(|f| *f == Form::Planar).collect();
        for i in 0..n {
            if self.number[i] == 7
                && self.near[i].len() == 3
                && self.near[i].iter().any(|j| flat[*j])
            {
                self.form[i] = Form::Planar;
            }
        }
    }

    /// What the drawing says about handedness. Wedges count if there are any, or
    /// else depth.
    fn find_hands(&mut self, s: &Struct, index: &BTreeMap<Id, usize>, has_depth: bool) {
        let n = self.ids.len();
        let mut wedges = BTreeMap::new();
        let mut is_marked = false;
        for b in s.bonds.values() {
            let (Some(a), Some(z)) = (index.get(&b.begin), index.get(&b.end)) else { continue };
            let up = match b.stereo {
                BondStereo::Up => 1.0,
                BondStereo::Down => -1.0,
                other => {
                    is_marked |= other == BondStereo::Either;
                    continue;
                }
            };
            is_marked = true;
            wedges.insert((*a, *z), up);
            self.is_axial |= self.number[*a] == 6 && self.form[*a] != Form::Tetrahedral;
        }
        // The heavy front of a ring in perspective is not about its centers.
        let front = self.find_perspective(&wedges);
        for i in 0..n {
            if front.contains(&i) {
                continue;
            }
            let Ok(near) = <[usize; 4]>::try_from(self.near[i].clone()) else { continue };
            if self.form[i] != Form::Tetrahedral
                || near.iter().filter(|j| **j >= n).count() > 1
                || (is_marked && !near.iter().any(|j| wedges.contains_key(&(i, *j))))
                || (!is_marked && !has_depth)
            {
                continue;
            }
            let side = handedness(near.map(|j| {
                let mut v = sub(self.drawn[j], self.drawn[i]);
                if is_marked {
                    v[2] = UNIT * wedges.get(&(i, j)).copied().unwrap_or(0.0);
                }
                (j < n).then_some(v)
            }));
            if side.abs() > 1e-2 {
                self.hands.push((i, near, side.signum()));
            }
        }
    }

    /// Haworth projections and chairs have a bold bond between two wedges at the
    /// front. There what is higher in the drawing is above the ring. Returns the
    /// atoms of such rings.
    fn find_perspective(&mut self, wedges: &BTreeMap<(usize, usize), f64>) -> BTreeSet<usize> {
        let n = self.ids.len();
        let is_wide = |from: usize, to: usize| wedges.get(&(from, to)).is_some_and(|up| *up > 0.0);
        let mut out = BTreeSet::new();
        for ring in self.rings.iter().filter(|r| matches!(r.len(), 5 | 6)) {
            let size = ring.len();
            let at = |k: usize| ring[k % size];
            let front = (0..size).find(|k| {
                let d = sub(self.drawn[at(k + 1)], self.drawn[at(*k)]);
                (is_wide(at(*k), at(k + 1)) || is_wide(at(k + 1), at(*k)))
                    && is_wide(at(k + size - 1), at(*k))
                    && is_wide(at(k + 2), at(k + 1))
                    && d[0].abs() > d[1].abs()
            });
            let Some(front) = front else { continue };
            // From above, the front goes from the right to the left.
            let mut ring = ring.clone();
            if self.drawn[at(front + 1)][0] > self.drawn[at(front)][0] {
                ring.reverse();
            }
            for (k, i) in ring.iter().enumerate() {
                out.insert(*i);
                let Ok(near) = <[usize; 4]>::try_from(self.near[*i].clone()) else { continue };
                if self.form[*i] != Form::Tetrahedral {
                    continue;
                }
                let sides = [ring[(k + size - 1) % size], ring[(k + 1) % size]];
                let others: Vec<usize> =
                    near.iter().copied().filter(|j| !sides.contains(j)).collect();
                let height = |j: usize| {
                    if j < n { unit(sub(self.drawn[j], self.drawn[*i]))[1] } else { 0.0 }
                };
                let [a, b] = others[..] else { continue };
                if (a >= n && b >= n) || (height(a) - height(b)).abs() < 0.1 {
                    continue;
                }
                let above = if height(a) > height(b) { a } else { b };
                let side = seen_from_above(near, sides, above, [k, size]);
                self.hands.push((*i, near, side.signum()));
            }
        }
        out
    }

    /// Whether the centers are as drawn when the atoms are there.
    fn is_kept(&self, at: &[Point]) -> bool {
        let n = self.ids.len();
        self.hands.iter().all(|(i, near, sign)| {
            handedness(near.map(|j| (j < n).then(|| sub(at[j], at[*i])))) * sign > 0.0
        })
    }

    /// Centers with four different neighbors and no handedness, and ring atoms
    /// that may be cis or trans.
    fn find_open(&mut self) {
        // Atoms are alike if what is around them is.
        let mut class: Vec<u64> = self.number.iter().map(|n| *n as u64).collect();
        let order: BTreeMap<(usize, usize), u64> = self
            .bonds
            .iter()
            .flat_map(|(a, z, k)| [((*a, *z), k.number() as u64), ((*z, *a), k.number() as u64)])
            .collect();
        for _ in 0..self.number.len().min(30) {
            let of = |i: usize| {
                let mut all: Vec<u64> =
                    self.near[i].iter().map(|j| class[*j] * 16 + order[&(i, *j)]).collect();
                all.sort_unstable();
                all.into_iter().fold(class[i] + 17, |h, x| {
                    (h ^ x).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(23) >> 5
                })
            };
            class = (0..class.len()).map(of).collect();
        }
        let has_hand = |i: usize| self.hands.iter().any(|(c, ..)| *c == i);
        let kinds = |i: usize| {
            let all: BTreeSet<u64> = self.near[i].iter().map(|j| class[*j]).collect();
            let is_center = self.form[i] == Form::Tetrahedral && self.near[i].len() == 4;
            if is_center { all.len() } else { 0 }
        };
        let outside = |i: usize, j: usize| self.ring_size(&[i, j]).is_none();
        // An atom of a ring with something above it, and other things below.
        let has_sides = |i: usize| {
            let out: Vec<u64> =
                self.near[i].iter().filter(|j| outside(i, **j)).map(|j| class[*j]).collect();
            kinds(i) >= 3
                && self.rings.iter().any(|r| r.contains(&i))
                // A CH2 or C(CH3)2 is the same on both sides.
                && (out.len() < 2 || out[0] != out[1])
        };
        // Bridgeheads that can only be one way round to each other.
        let mut tied: BTreeSet<(usize, usize)> = BTreeSet::new();
        // Of those, the ones that are each other's mirror image.
        let mut alike: BTreeMap<(usize, usize), [Vec<usize>; 3]> = BTreeMap::new();
        for ring in &self.rings {
            for (m, i) in ring.iter().enumerate() {
                for (n, j) in ring.iter().enumerate().skip(m + 1) {
                    if !has_sides(*i) || !has_sides(*j) {
                        continue;
                    }
                    let Some(bridges) = self.bridges(ring, m, n) else { continue };
                    tied.extend([(*i, *j), (*j, *i)]);
                    let ends = |b: &Vec<usize>| {
                        b.first().zip(b.last()).is_none_or(|(a, z)| class[*a] == class[*z])
                    };
                    if class[*i] == class[*j] && bridges.iter().all(ends) {
                        alike.entry((*i.min(j), *i.max(j))).or_insert(if i < j {
                            bridges
                        } else {
                            bridges.map(|b| b.into_iter().rev().collect())
                        });
                    }
                }
            }
        }
        // Cis or trans takes a second one in the ring that it can be that to. A
        // bridgehead is none if its bridges are the same.
        let is_partner = |i: usize, j: usize| {
            let is_bridgehead = tied.iter().any(|(a, _)| *a == j);
            i != j && has_sides(j) && !tied.contains(&(i, j)) && (!is_bridgehead || kinds(j) == 4)
        };
        let may_be_trans = |i: usize| {
            let mut rings = self.rings.iter().filter(|r| r.contains(&i));
            has_sides(i) && rings.any(|r| r.iter().any(|j| is_partner(i, *j)))
        };
        let is_alike = |i: usize| alike.keys().any(|(a, z)| *a == i || *z == i);
        let is_open = |i: &usize| {
            !has_hand(*i) && !is_alike(*i) && (kinds(*i) == 4 || kinds(*i) == 3 && may_be_trans(*i))
        };
        let mut open: Vec<usize> = (0..self.ids.len()).filter(is_open).collect();
        // A pair of mirror images has one form only, but that can be one way or the
        // other to further centers.
        if alike.len() > 1 || !open.is_empty() || !self.hands.is_empty() {
            let pairs = alike.keys().flat_map(|(a, z)| [*a, *z]);
            open.extend(pairs.filter(|i| kinds(*i) == 4 && !has_hand(*i)));
            open.sort_unstable();
            open.dedup();
        } else if let Some(((a, z), bridges)) = alike.pop_first()
            && bridges.iter().any(Vec::is_empty)
        {
            // Nothing else would keep a ring of three from being trans.
            let side = |i: usize, other: usize, end: fn(&Vec<usize>) -> Option<&usize>| {
                let ways = bridges.each_ref().map(|b| end(b).copied().unwrap_or(other));
                let rest = self.near[i].iter().find(|j| !ways.contains(j))?;
                Some([ways[0], ways[1], ways[2], *rest])
            };
            let ends = side(a, z, |b| b.first()).zip(side(z, a, |b| b.last()));
            if let Some((one, other)) = ends {
                self.hands.extend([(a, one, 1.0), (z, other, -1.0)]);
            }
        }
        self.open = open;
    }

    /// What is known of centers, for these atoms. Centers that do not have the
    /// same neighbors anymore are left out.
    fn adopt(&self, hands: &[Hand]) -> Vec<(usize, [usize; 4], f64)> {
        let index: BTreeMap<Id, usize> =
            self.ids.iter().enumerate().map(|(i, a)| (*a, i)).collect();
        let adopted = hands.iter().filter_map(|(id, near, sign)| {
            let i = *index.get(id)?;
            let known = near.map(|j| j.and_then(|j| index.get(&j).copied()));
            let mut rest = self.near[i].iter().copied().filter(|j| !known.contains(&Some(*j)));
            let other = rest.next();
            let is_same = self.near[i].len() == 4
                && rest.next().is_none()
                && known.iter().flatten().all(|j| self.near[i].contains(j));
            let all = known.map(|j| j.or(other).unwrap_or(usize::MAX));
            (is_same && !all.contains(&usize::MAX)).then_some((i, all, *sign))
        });
        adopted.collect()
    }

    fn radius(&self, i: usize) -> f64 {
        match self.number[i] {
            1 => 0.31,
            5 => 0.84,
            6 => 0.76,
            7 => 0.71,
            8 => 0.66,
            9 => 0.57,
            14 => 1.11,
            15 => 1.07,
            16 => 1.05,
            17 => 1.02,
            35 => 1.20,
            53 => 1.39,
            _ => 1.3,
        }
    }

    fn length(&self, a: usize, z: usize, kind: BondKind) -> f64 {
        let part = match kind {
            BondKind::Double => 0.88,
            BondKind::Triple => 0.79,
            BondKind::Aromatic => 0.92,
            _ => 1.0,
        };
        part * (self.radius(a) + self.radius(z))
    }

    /// Ring of these three atoms in a row, the smallest.
    /// The atoms of the three ways between two atoms of a ring, if these are so
    /// short that the two can only be one way round to each other.
    fn bridges(&self, ring: &[usize], m: usize, n: usize) -> Option<[Vec<usize>; 3]> {
        let one = ring[m + 1..n].to_vec();
        let other: Vec<usize> = ring[m + 1..].iter().chain(&ring[..m]).copied().collect();
        // From the first one backward round the ring to the second.
        let mut other: Vec<usize> = other.into_iter().filter(|i| !one.contains(i)).collect();
        other.retain(|i| *i != ring[n]);
        other.reverse();
        let (from, to) = (ring[m], ring[n]);
        // The shortest way outside of this ring.
        let mut before = BTreeMap::from([(from, from)]);
        let mut queue = VecDeque::from([from]);
        while let Some(i) = queue.pop_front() {
            for j in &self.near[i] {
                let is_free = *j == to && i != from || !ring.contains(j);
                if is_free && !before.contains_key(j) {
                    before.insert(*j, i);
                    queue.push_back(*j);
                }
            }
        }
        let mut third = Vec::new();
        let mut i = *before.get(&to)?;
        while i != from {
            third.push(i);
            i = before[&i];
        }
        third.reverse();
        let all = [one, other, third];
        let atoms: usize = all.iter().map(Vec::len).sum();
        // Side by side they can be cis or trans, except on a ring of three.
        let mut sizes = all.each_ref().map(Vec::len);
        sizes.sort_unstable();
        (atoms <= 10 && (sizes[0] > 0 || sizes[1] == 1)).then_some(all)
    }

    fn ring_size(&self, all: &[usize]) -> Option<usize> {
        let with = self.rings.iter().filter(|r| all.iter().all(|i| r.contains(i)));
        with.map(Vec::len).min()
    }
}

/// Distance between two atoms that is wanted, and how much.
struct Spring(usize, usize, f64, f64);

/// Turning about the middle bond: V/2 (1 - cos(n (angle - best))).
struct Turn {
    at: [usize; 4],
    strength: f64,
    fold: f64,
    best: f64,
}

struct Field {
    springs: Vec<Spring>,
    turns: Vec<Turn>,
    /// Centers that are flat with their three neighbors.
    flats: Vec<[usize; 4]>,
    /// Four neighbors, and the least volume between them with its sign.
    hands: Vec<([usize; 4], f64)>,
    /// Atoms that are not to touch: how close they may come.
    apart: Vec<(usize, usize, f64, f64)>,
}

impl Field {
    fn new(b: &Balls) -> Field {
        let n = b.number.len();
        let mut length = BTreeMap::new();
        let mut kinds = BTreeMap::new();
        let mut springs = Vec::new();
        for (a, z, kind) in &b.bonds {
            let l = b.length(*a, *z, *kind);
            length.extend([((*a, *z), l), ((*z, *a), l)]);
            kinds.extend([((*a, *z), *kind), ((*z, *a), *kind)]);
            springs.push(Spring(*a, *z, l, 600.0));
        }
        let mut close: BTreeSet<(usize, usize)> = length.keys().copied().collect();
        for (j, near) in b.near.iter().enumerate() {
            for (x, i) in near.iter().enumerate() {
                for k in &near[x + 1..] {
                    let wide: f64 = match b.form[j] {
                        Form::Linear => 180.0,
                        Form::Planar => 120.0,
                        Form::Tetrahedral => 109.5,
                    };
                    let wide = match b.ring_size(&[*i, j, *k]) {
                        Some(size) if size < 8 => {
                            let flat = 180.0 - 360.0 / size as f64;
                            if b.form[j] == Form::Planar { flat } else { wide.min(flat) }
                        }
                        _ => wide,
                    };
                    let (p, q) = (length[&(*i, j)], length[&(j, *k)]);
                    let d = (p * p + q * q - 2.0 * p * q * wide.to_radians().cos()).sqrt();
                    springs.push(Spring(*i, *k, d, 80.0));
                    close.extend([(*i, *k), (*k, *i)]);
                }
            }
        }
        let mut turns = Vec::new();
        let mut further = BTreeSet::new();
        for (j, k, kind) in &b.bonds {
            for i in b.near[*j].iter().filter(|i| *i != k) {
                for l in b.near[*k].iter().filter(|l| *l != j && *l != i) {
                    further.extend([(*i, *l), (*l, *i)]);
                    let at = [*i, *j, *k, *l];
                    let forms = [b.form[*j], b.form[*k]];
                    let multiple = !matches!(kind, BondKind::Single | BondKind::Dative);
                    if forms.contains(&Form::Linear) {
                        continue;
                    }
                    turns.push(if forms == [Form::Tetrahedral; 2] {
                        Turn { at, strength: 0.35, fold: 3.0, best: PI }
                    } else if forms == [Form::Planar; 2] && multiple {
                        // As drawn: on the same side, or across.
                        let along = sub(b.drawn[*k], b.drawn[*j]);
                        let side =
                            |p: usize, o: usize| cross(along, sub(b.drawn[p], b.drawn[o]))[2];
                        let same = side(*i, *j) * side(*l, *k) > 0.0;
                        Turn { at, strength: 12.0, fold: 1.0, best: if same { 0.0 } else { PI } }
                    } else if forms == [Form::Planar; 2] {
                        Turn { at, strength: 1.5, fold: 2.0, best: 0.0 }
                    } else {
                        continue;
                    });
                }
            }
        }
        let flats = (0..n).filter(|i| b.form[*i] == Form::Planar && b.near[*i].len() == 3);
        let flats = flats.map(|i| [b.near[i][0], b.near[i][1], b.near[i][2], i]).collect();
        let hands = b.hands.iter().map(|(i, near, sign)| {
            let size: f64 = near.iter().map(|j| length[&(*i, *j)]).product();
            (*near, sign * 0.65 * 3.08 * size.powf(0.75))
        });
        let hands = hands.collect();
        let reach = |i: usize| match b.number[i] {
            1 => 1.2,
            6 => 1.7,
            7 => 1.55,
            8 => 1.52,
            9 => 1.47,
            _ => 1.9,
        };
        let mut apart = Vec::new();
        for i in 0..n {
            for j in i + 1..n {
                if !close.contains(&(i, j)) {
                    let weight = if further.contains(&(i, j)) { 0.5 } else { 1.0 };
                    apart.push((i, j, reach(i) + reach(j), 0.06 * weight));
                }
            }
        }
        Field { springs, turns, flats, hands, apart }
    }

    /// The strain, and which way each atom is pushed.
    fn strain(&self, at: &[Point], push: &mut [Point]) -> f64 {
        push.fill([0.0; 3]);
        let mut sum = 0.0;
        let mut pull = |i: usize, by: Point| push[i] = add(push[i], by);
        for Spring(i, j, want, strength) in &self.springs {
            let d = sub(at[*j], at[*i]);
            let l = len(d).max(1e-6);
            sum += 0.5 * strength * (l - want).powi(2);
            let f = mul(d, strength * (l - want) / l);
            pull(*i, f);
            pull(*j, mul(f, -1.0));
        }
        for (i, j, reach, depth) in &self.apart {
            let d = sub(at[*j], at[*i]);
            // Never quite zero, so that atoms can pass each other at first.
            let r2 = dot(d, d) + 0.3;
            if r2 > 4.0 * reach * reach {
                continue;
            }
            let s3 = (reach * reach / r2).powi(3).min(64.0);
            sum += depth * (s3 * s3 - 2.0 * s3);
            let f = mul(d, 12.0 * depth * (s3 * s3 - s3) / r2);
            pull(*j, f);
            pull(*i, mul(f, -1.0));
        }
        let mut press = |four: &[usize; 4], slope: f64| {
            let [a, b, c, d] = four.map(|i| at[i]);
            let (u, v, w) = (sub(a, d), sub(b, d), sub(c, d));
            let by = [cross(v, w), cross(w, u), cross(u, v)].map(|g| mul(g, -slope));
            for (i, g) in four.iter().zip(by) {
                pull(*i, g);
                pull(four[3], mul(g, -1.0));
            }
        };
        for four in &self.flats {
            let v = volume(four.map(|i| at[i]));
            sum += 0.5 * 20.0 * v * v;
            press(four, 20.0 * v);
        }
        for (four, least) in &self.hands {
            let missing = least.abs() - volume(four.map(|i| at[i])) * least.signum();
            if missing > 0.0 {
                sum += 0.5 * 30.0 * missing * missing;
                press(four, -30.0 * missing * least.signum());
            }
        }
        for t in &self.turns {
            let [i, j, k, l] = t.at.map(|i| at[i]);
            let (b1, b2, b3) = (sub(j, i), sub(k, j), sub(l, k));
            let (n1, n2, l2) = (cross(b1, b2), cross(b2, b3), len(b2));
            let (s1, s2) = (dot(n1, n1), dot(n2, n2));
            if s1 < 1e-4 || s2 < 1e-4 || l2 < 1e-3 {
                continue;
            }
            let angle = (l2 * dot(b1, n2)).atan2(dot(n1, n2));
            let off = t.fold * (angle - t.best);
            sum += 0.5 * t.strength * (1.0 - off.cos());
            let slope = 0.5 * t.strength * t.fold * off.sin();
            let di = mul(n1, -l2 / s1);
            let dl = mul(n2, l2 / s2);
            let (p, q) = (dot(b1, b2) / (l2 * l2), dot(b3, b2) / (l2 * l2));
            let dj = add(mul(di, -1.0 - p), mul(dl, q));
            let dk = add(mul(di, p), mul(dl, -1.0 - q));
            for (i, d) in t.at.iter().zip([di, dj, dk, dl]) {
                pull(*i, mul(d, -slope));
            }
        }
        sum
    }

    /// Let go and brake whenever it gets uphill.
    fn settle(&self, at: &mut [Point], steps: usize) -> f64 {
        let n = at.len();
        let (mut push, mut speed) = (vec![[0.0; 3]; n], vec![[0.0; 3]; n]);
        let (mut dt, mut mix, mut good) = (0.01, 0.1, 0);
        let mut strain = self.strain(at, &mut push);
        for _ in 0..steps {
            let power: f64 = push.iter().zip(&speed).map(|(f, v)| dot(*f, *v)).sum();
            let force = push.iter().map(|f| dot(*f, *f)).sum::<f64>().sqrt();
            if force < 0.02 * (n as f64).sqrt() {
                break;
            }
            if power > 0.0 {
                let fast = speed.iter().map(|v| dot(*v, *v)).sum::<f64>().sqrt();
                for (v, f) in speed.iter_mut().zip(&push) {
                    *v = add(mul(*v, 1.0 - mix), mul(*f, mix * fast / force));
                }
                good += 1;
                if good > 5 {
                    dt = f64::min(dt * 1.1, 0.04);
                    mix *= 0.99;
                }
            } else {
                speed.fill([0.0; 3]);
                (dt, mix, good) = (dt * 0.5, 0.1, 0);
            }
            for i in 0..n {
                speed[i] = add(speed[i], mul(push[i], dt));
                let step = mul(speed[i], dt);
                // Nothing flies off.
                at[i] = add(at[i], mul(step, (0.15 / len(step).max(1e-9)).min(1.0)));
            }
            strain = self.strain(at, &mut push);
        }
        strain
    }

    fn keeps_hands(&self, at: &[Point]) -> bool {
        let of = |four: &[usize; 4], least: f64| volume(four.map(|i| at[i])) * least.signum();
        self.hands.iter().all(|(four, least)| of(four, *least) > 0.5 * least.abs())
    }
}

/// The same numbers each time, so that the same drawing gives the same shape.
struct Dice(u64);

impl Dice {
    /// Between -1 and 1.
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as f64 / f64::from(1u32 << 30) - 1.0
    }
}

/// What counts against a shape besides its strain: boats, and sugars that have
/// their CH2OH upright instead of outward, which is not how they are drawn.
fn unusual(b: &Balls, at: &[Point], chairs: &[&Vec<usize>], sugars: &[Vec<usize>]) -> f64 {
    // The middle of a ring, and the way up from it.
    let frame = |ring: &[usize]| {
        let middle = mean(&ring.iter().map(|i| at[*i]).collect::<Vec<_>>());
        let spoke = |k: usize| sub(at[ring[k % ring.len()]], middle);
        let up = (0..ring.len()).fold([0.0; 3], |v, k| add(v, cross(spoke(k + 1), spoke(k))));
        (middle, unit(up))
    };
    let is_boat = |ring: &&&Vec<usize>| {
        let (middle, up) = frame(ring);
        let height = |k: usize| dot(sub(at[ring[k % 6]], middle), up);
        (0..6).any(|k| height(k) * height(k + 1) > -0.01)
    };
    let is_upright = |ring: &&Vec<usize>| {
        let (_, up) = frame(ring);
        let last = ring[5];
        b.near[last].iter().any(|j| {
            let is_outside = b.number[*j] == 6 && !ring.contains(j);
            is_outside && dot(unit(sub(at[*j], at[last])), up).abs() > 0.7
        })
    };
    let boats = chairs.iter().filter(is_boat).count();
    let upright = sugars.iter().filter(|r| r.len() == 6).filter(is_upright).count();
    6.0 * boats as f64 + 5.0 * upright as f64
}

fn relaxed(b: &Balls) -> Option<Vec<Point>> {
    let field = Field::new(b);
    let tries = (40_000 / field.apart.len().max(1)).clamp(4, 16);
    let chairs: Vec<&Vec<usize>> = b
        .rings
        .iter()
        .filter(|r| r.len() == 6 && r.iter().all(|i| b.form[*i] == Form::Tetrahedral))
        .collect();
    let sugars = sugar_rings(b);
    let attempt = |turn: usize| {
        let mut dice = Dice(7 + turn as u64);
        let spread = 0.3 + 0.9 * turn as f64 / tries as f64;
        let mut at = b.drawn.clone();
        for p in &mut at {
            *p = add(*p, [0.05 * dice.roll(), 0.05 * dice.roll(), spread * dice.roll()]);
        }
        // Most are held in one chair or the other at first.
        if turn % 4 != 3 && !chairs.is_empty() {
            let mut held = Field::new(b);
            for ring in &chairs {
                let way = match turn % 4 {
                    0 => 1.0,
                    1 => -1.0,
                    _ => dice.roll().signum(),
                };
                held.turns.extend((0..6).map(|k| Turn {
                    at: [0, 1, 2, 3].map(|j| ring[(k + j) % 6]),
                    strength: 25.0,
                    fold: 1.0,
                    best: if k % 2 == 0 { way } else { -way },
                }));
            }
            held.settle(&mut at, 800);
        }
        let strain = field.settle(&mut at, 1500);
        let is_good = strain.is_finite() && field.keeps_hands(&at) && b.is_kept(&at);
        is_good.then(|| (strain + unusual(b, &at, &chairs, &sugars), at))
    };
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get()).min(tries);
    let mut all: Vec<(f64, Vec<Point>)> = std::thread::scope(|scope| {
        let attempt = &attempt;
        let work = |w| move || (w..tries).step_by(workers).filter_map(attempt).collect::<Vec<_>>();
        let running: Vec<_> = (0..workers).map(|w| scope.spawn(work(w))).collect();
        running.into_iter().filter_map(|r| r.join().ok()).flatten().collect()
    });
    // Of shapes that are as good, always the same one.
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter().next().map(|(_, at)| at)
}

/// A ring of a sugar: the O first, then the carbon that the other rings hang on
/// to (C1, or C2 of a ketose), and on around.
fn sugar_rings(b: &Balls) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    for ring in b.rings.iter().filter(|r| matches!(r.len(), 5 | 6)) {
        let oxygens: Vec<usize> = (0..ring.len()).filter(|i| b.number[ring[*i]] == 8).collect();
        let [o] = oxygens[..] else { continue };
        let is_carbon = |i: &usize| b.number[*i] == 6 && b.form[*i] == Form::Tetrahedral;
        let n = ring.len();
        let around: Vec<usize> = (0..n).map(|i| ring[(o + i) % n]).collect();
        if !around[1..].iter().all(is_carbon) {
            continue;
        }
        let outside = |i: usize, of: fn(i32) -> bool| {
            b.near[i].iter().filter(|j| !ring.contains(j) && of(b.number[**j])).count()
        };
        // Sugars have O on most of their carbons.
        if around[1..].iter().filter(|i| outside(**i, |z| matches!(z, 7 | 8 | 16)) > 0).count() < 2
        {
            continue;
        }
        let rank = |i: usize| {
            (outside(i, |z| matches!(z, 7 | 8 | 9 | 16 | 17)), 9 - outside(i, |z| z == 6))
        };
        let (first, last) = (around[1], around[n - 1]);
        let mut around = around;
        if rank(last) > rank(first) {
            around[1..].reverse();
        }
        out.push(around);
    }
    out
}

/// How much the atoms and bonds of a view are on top of each other. `of_h` is how
/// much atoms H count.
fn crowd(at: &[Point], b: &Balls, of_h: f64) -> f64 {
    let drawn = b.ids.len();
    let is_h = |i: usize| b.number[i] == 1;
    let mut sum = 0.0;
    for i in 0..drawn {
        for j in 0..i {
            // Labels are wide, and worst on top of each other.
            let labels = [i, j].iter().filter(|k| b.number[**k] != 6).count() as i32;
            let wide = 1.0 - 0.2 * f64::from(labels);
            let d = ((at[i][0] - at[j][0]) * wide).hypot(at[i][1] - at[j][1]);
            let weight = if is_h(i) || is_h(j) { of_h } else { 2f64.powi(labels) };
            sum += weight * (-5.0 * d / UNIT).exp();
        }
        let near: Vec<usize> =
            b.near[i].iter().copied().filter(|j| *j < drawn && !is_h(*j) && !is_h(*j)).collect();
        let way = |j: usize| {
            let d = sub(at[j], at[i]);
            unit([d[0], d[1], 0.0])
        };
        // Nor may bonds lie on each other.
        for (k, j) in near.iter().enumerate() {
            for l in &near[..k] {
                let along = dot(way(*j), way(*l));
                sum += if along > 0.98 {
                    6.0
                } else if along > 0.9 {
                    1.0
                } else {
                    0.0
                };
            }
        }
        // A chain that looks straight does not show its atom.
        if let ([x, y], 6) = (&near[..], b.number[i]) {
            let [v, w] = [way(*x), way(*y)];
            sum += if cross(v, w)[2].abs() < 0.25 { 0.5 } else { 0.0 };
        }
    }
    sum
}

/// Turn so that this ring is seen as chairs are drawn: from the front and a
/// little from above, with the O at the back on the right. Of such views, the one
/// that keeps the atoms of the drawing apart best.
fn as_chair(at: &mut [Point], ring: &[usize], b: &Balls) {
    let middle = mean(&ring.iter().map(|i| at[*i]).collect::<Vec<_>>());
    let n = ring.len();
    let spoke = |k: usize| sub(at[ring[k % n]], middle);
    // Clockwise from above.
    let up = unit((0..n).fold([0.0; 3], |v, k| add(v, cross(spoke(k + 1), spoke(k)))));
    let right = sub(spoke(1), spoke(4));
    let right = unit(sub(right, mul(up, dot(right, up))));
    let front = cross(right, up);
    let seen = |across: f64, above: f64| -> Vec<Point> {
        let ((ts, tc), (es, ec)) = (across.to_radians().sin_cos(), above.to_radians().sin_cos());
        let turned = at.iter().map(|p| {
            let v = sub(*p, middle);
            let (x, y, z) = (dot(v, right), dot(v, up), dot(v, front));
            let (x, z) = (x * tc + z * ts, z * tc - x * ts);
            [x, y * ec - z * es, y * es + z * ec]
        });
        turned.collect()
    };
    // Atoms H that are drawn matter less than seeing the ring well.
    let crowd = |at: &[Point]| crowd(at, b, 0.1);
    // The front goes a little to the left, so that no bond is seen end on, or to
    // the right if the chair is the other one, with its right end up.
    let way = if n == 6 && dot(spoke(1), up) > 0.0 { 2.0 } else { -2.0 };
    // From higher up a chair does not look like one.
    let heights = if n == 6 { 10..=18 } else { 15..=30 };
    let views = (6..=12)
        .flat_map(|t| heights.clone().step_by(2).map(move |e| (way * f64::from(t), f64::from(e))));
    let best = views.map(|(t, e)| seen(t, e)).min_by(|a, b| crowd(a).total_cmp(&crowd(b)));
    if let Some(best) = best {
        at.copy_from_slice(&best);
    }
}

/// Turn to lie as it was drawn.
fn as_drawn(at: &mut [Point], b: &Balls) {
    let n = b.ids.len();
    let (from, to) = (mean(&at[..n]), mean(&b.drawn[..n]));
    // The rotation is found by turning about each axis in turn until done.
    for p in at.iter_mut() {
        *p = sub(*p, from);
    }
    for _ in 0..200 {
        let mut largest: f64 = 0.0;
        for axis in 0..3 {
            let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
            let (mut s, mut c) = (0.0, 0.0);
            for (p, d) in at[..n].iter().zip(&b.drawn) {
                let d = sub(*d, to);
                s += p[i] * d[j] - p[j] * d[i];
                c += p[i] * d[i] + p[j] * d[j];
            }
            let turn = s.atan2(c);
            largest = largest.max(turn.abs());
            let (s, c) = turn.sin_cos();
            for p in at.iter_mut() {
                (p[i], p[j]) = (p[i] * c - p[j] * s, p[i] * s + p[j] * c);
            }
        }
        if largest < 1e-4 {
            break;
        }
    }
}

/// Tilt a view a little if that keeps the atoms apart better.
fn tilt(at: &mut [Point], b: &Balls) {
    let seen = |across: f64, down: f64| -> Vec<Point> {
        let ((s, c), (t, d)) = (across.to_radians().sin_cos(), down.to_radians().sin_cos());
        let turned = at.iter().map(|[x, y, z]| {
            let (x, z) = (c * x + s * z, c * z - s * x);
            [x, d * y + t * z, d * z - t * y]
        });
        turned.collect()
    };
    let steps = || (-4..=4).map(|k| 10.0 * f64::from(k));
    let views = steps().flat_map(|x| steps().map(move |y| (x, y)));
    let scored = views.map(|(x, y)| {
        let view = seen(x, y);
        (crowd(&view, b, 2.0) + 0.01 * x.hypot(y), view)
    });
    if let Some((_, best)) = scored.min_by(|a, b| a.0.total_cmp(&b.0)) {
        at.copy_from_slice(&best);
    }
}

impl Struct {
    /// Give these parts a shape in space, and the view of it that is usual.
    pub fn optimize_3d(&mut self, parts: &[BTreeSet<Id>]) -> Result<(), NoShape> {
        let mut new = self.clone();
        let parts: Vec<_> =
            parts.iter().map(|p| new.leave_fischer(p).unwrap_or_else(|| p.clone())).collect();
        new.shape(&parts, true)?;
        new.flatten_marked(&parts);
        *self = new;
        Ok(())
    }

    /// Give those of these parts that are flat a shape, seen as they are drawn.
    pub fn add_depth(&mut self, parts: &[BTreeSet<Id>]) -> Result<(), NoShape> {
        let flat = parts.iter().filter(|p| !self.has_depth(p));
        let flat: Vec<_> = flat.cloned().collect();
        self.shape(&flat, false)
    }

    /// Take the depth out of parts in which wedges tell the handedness.
    pub fn flatten_marked(&mut self, parts: &[BTreeSet<Id>]) {
        for part in parts {
            let is_mark = |b: &&crate::model::Bond| {
                part.contains(&b.begin)
                    && matches!(b.stereo, BondStereo::Up | BondStereo::Down | BondStereo::Either)
            };
            if self.bonds.values().any(|b| is_mark(&b)) {
                for id in part {
                    if let Some(a) = self.atoms.get_mut(*id) {
                        a.z = 0.0;
                    }
                }
            }
        }
    }

    fn shape(&mut self, parts: &[BTreeSet<Id>], is_usual: bool) -> Result<(), NoShape> {
        let mut all = Vec::new();
        for part in parts {
            if part.len() > MOST {
                return Err(NoShape::TooLarge);
            }
            let b = Balls::new(self, part);
            if b.is_axial {
                return Err(NoShape::Axial);
            }
            let mut at = relaxed(&b).ok_or(NoShape::Strained)?;
            let sugars = sugar_rings(&b);
            let chairs =
                |r: &&Vec<usize>| r.len() == 6 && r.iter().all(|i| b.form[*i] == Form::Tetrahedral);
            let largest = sugars.iter().max_by_key(|r| r.len());
            match largest.or_else(|| b.rings.iter().find(chairs).filter(|_| b.rings.len() == 1)) {
                Some(ring) if is_usual => as_chair(&mut at, ring, &b),
                _ => {
                    as_drawn(&mut at, &b);
                    if is_usual {
                        tilt(&mut at, &b);
                    }
                }
            }
            all.push((b, at));
        }
        for (b, at) in all {
            self.put_in_space(&b, &at);
        }
        Ok(())
    }

    /// Draw the sugars of these parts as Haworth projections. Chains close.
    pub fn haworth(&mut self, parts: &[BTreeSet<Id>]) -> Result<(), NoShape> {
        let mut new = self.clone();
        let parts: Vec<_> =
            parts.iter().map(|p| new.close_chain(p).unwrap_or_else(|| p.clone())).collect();
        new.project(&parts)?;
        *self = new;
        Ok(())
    }

    fn project(&mut self, parts: &[BTreeSet<Id>]) -> Result<(), NoShape> {
        let mut all = Vec::new();
        for part in parts {
            let b = Balls::new(self, part);
            let Some(at) = Haworth::new(self, &b).map(Haworth::place) else { continue };
            if b.is_axial {
                return Err(NoShape::Axial);
            }
            if !b.is_kept(&at) {
                return Err(NoShape::Strained);
            }
            all.push((b, at));
        }
        if all.is_empty() {
            return Err(NoShape::NoSugar);
        }
        for (b, at) in all {
            self.put_in_space(&b, &at);
            self.hide_hydrogens(&b);
        }
        Ok(())
    }

    /// Haworth projections do not show the H atoms of their rings. They stay if
    /// wedges tell the handedness, which might be read from them.
    fn hide_hydrogens(&mut self, b: &Balls) {
        let marked = |x: &crate::model::Bond| x.stereo != BondStereo::None;
        if self.bonds.values().any(|x| b.ids.contains(&x.begin) && marked(x)) {
            return;
        }
        let rings = sugar_rings(b);
        let extra = (0..b.ids.len()).filter(|i| {
            let on_ring = b.near[*i].iter().any(|j| rings.iter().any(|r| r.contains(j)));
            self.is_plain_hydrogen(b.ids[*i]) && on_ring && b.near[*i].len() == 1
        });
        let extra = extra.map(|i| Item::Atom(b.ids[i])).collect();
        self.delete(&extra);
    }

    fn is_plain_hydrogen(&self, id: Id) -> bool {
        self.atoms.get(id).is_some_and(|a| {
            a.label == "H" && a.charge == 0 && a.isotope == Atom::new("H", a.pos).isotope
        })
    }

    /// Whether any atom of this part is before or behind another.
    pub fn has_depth(&self, part: &BTreeSet<Id>) -> bool {
        let mut all = part.iter().filter_map(|id| self.atoms.get(*id)).map(|a| a.z);
        let first = all.next().unwrap_or(0.0);
        all.any(|z| (z - first).abs() > 1e-6)
    }

    /// Turn a part in space about its middle: to the right about the vertical
    /// axis, then down about the horizontal one.
    pub fn turn_3d(&mut self, part: &BTreeSet<Id>, across: f64, down: f64) {
        let b = Balls::new(self, part);
        let middle = mean(&b.drawn[..b.ids.len()]);
        let ((s, c), (t, d)) = (across.sin_cos(), down.sin_cos());
        let turned = |p: &Point| {
            let [x, y, z] = sub(*p, middle);
            let (x, z) = (c * x + s * z, c * z - s * x);
            [x, d * y + t * z, d * z - t * y]
        };
        let at: Vec<Point> = b.drawn.iter().map(turned).collect();
        self.put_in_space(&b, &at);
    }

    /// Move the atoms there, around the middle of where they were.
    fn put_in_space(&mut self, b: &Balls, at: &[Point]) {
        let n = b.ids.len();
        let (from, to) = (mean(&at[..n]), mean(&b.drawn[..n]));
        for (id, p) in b.ids.iter().zip(at) {
            if let Some(a) = self.atoms.get_mut(*id) {
                let p = mul(sub(*p, from), 1.0 / UNIT);
                a.pos = v2(to[0] / UNIT + p[0], -to[1] / UNIT - p[1]);
                a.z = if p[2].abs() < 1e-6 { 0.0 } else { p[2] };
            }
        }
        let inside: BTreeSet<Id> = b.ids.iter().copied().collect();
        let mut is_marked = false;
        for bond in self.bonds.values_mut().filter(|x| inside.contains(&x.begin)) {
            if matches!(bond.stereo, BondStereo::Up | BondStereo::Down) {
                bond.stereo = BondStereo::None;
            }
            is_marked |= bond.stereo == BondStereo::Either;
        }
        if b.open.is_empty() && !is_marked && !b.is_flat {
            return;
        }
        for (i, near, sign) in &b.hands {
            is_marked |= self.set_wedge(b, at, *i, near, *sign);
        }
        for i in &b.open {
            let is_outside = |j: &usize| b.ring_size(&[*i, *j]).is_none();
            let mut ways: Vec<usize> = b.near[*i].iter().copied().filter(|j| *j < n).collect();
            ways.sort_by_key(|j| !is_outside(j));
            // One mark anywhere is enough to say that depth does not count.
            let is_shown = b.number[*i] == 6 && ways.first().is_some_and(is_outside);
            for j in &ways {
                if is_marked && !is_shown {
                    break;
                }
                let bond = self.bond_between(b.ids[*i], b.ids[*j]);
                let Some(x) = bond.and_then(|x| self.bonds.get_mut(x)) else { continue };
                if x.kind == BondKind::Single && x.stereo == BondStereo::None {
                    x.turn_to_begin(b.ids[*i]);
                    x.stereo = BondStereo::Either;
                    is_marked = true;
                }
                if x.stereo == BondStereo::Either {
                    break;
                }
            }
        }
    }

    /// Give a center the wedge that says best how it is, as it is seen now.
    fn set_wedge(
        &mut self,
        b: &Balls,
        at: &[Point],
        i: usize,
        near: &[usize; 4],
        sign: f64,
    ) -> bool {
        let n = b.ids.len();
        let mut best: Option<(f64, Id, BondStereo)> = None;
        for j in near.iter().filter(|j| **j < n) {
            let Some(id) = self.bond_between(b.ids[i], b.ids[*j]) else { continue };
            let Some(bond) = self.bonds.get(id) else { continue };
            if bond.kind != BondKind::Single || bond.stereo != BondStereo::None {
                continue;
            }
            let side = handedness(near.map(|k| {
                let mut v = sub(at[k], at[i]);
                v[2] = if k == *j { UNIT } else { 0.0 };
                (k < n).then_some(v)
            })) * sign;
            let is_center = b.hands.iter().any(|(c, ..)| c == j) || b.open.contains(j);
            // Readers agree on a wedge between two others that are close, but
            // people do not.
            let flat = |k: usize| sub(at[k], at[i]);
            let others: Vec<usize> = near.iter().copied().filter(|k| *k < n && k != j).collect();
            let is_between = matches!(others[..], [x, y] if {
                let [a, b, c] = [flat(x), flat(*j), flat(y)];
                let whole = cross(a, c)[2];
                cross(a, b)[2] * whole > 0.0 && cross(b, c)[2] * whole > 0.0
            });
            let score = side.abs()
                * if is_between { 0.5 } else { 1.0 }
                * if b.ring_size(&[i, *j]).is_some() { 0.02 } else { 1.0 }
                * if is_center { 0.1 } else { 1.0 }
                // In chains, the OH groups have them.
                * if b.is_flat && b.number[*j] == 6 { 0.1 } else { 1.0 };
            if best.as_ref().is_none_or(|(s, ..)| score > *s) {
                best =
                    Some((score, id, if side > 0.0 { BondStereo::Up } else { BondStereo::Down }));
            }
        }
        let Some((_, id, stereo)) = best else { return false };
        if let Some(x) = self.bonds.get_mut(id) {
            x.turn_to_begin(b.ids[i]);
            x.stereo = stereo;
        }
        true
    }

    /// Bonds at the front of Haworth rings, which are drawn heavy. Those that get
    /// narrow towards the back have the atom there.
    pub(crate) fn heavy_bonds(&self) -> BTreeMap<Id, Option<Id>> {
        let mut out = BTreeMap::new();
        if self.atoms.values().all(|a| a.z == 0.0) {
            return out;
        }
        let ids: Vec<Id> = self.atoms.ids().collect();
        let index: BTreeMap<Id, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let z: Vec<f64> = self.atoms.values().map(|a| a.z).collect();
        let mut near = vec![Vec::new(); ids.len()];
        let mut level = Vec::new();
        for b in self.bonds.values() {
            let (Some(a), Some(e)) = (index.get(&b.begin), index.get(&b.end)) else { continue };
            near[*a].push(*e);
            near[*e].push(*a);
            if (z[*a] - z[*e]).abs() < 2e-3 {
                level.push((*a, *e));
            }
        }
        // Both sides are equally far back, which a chair never has exactly.
        for ring in small_rings(&near, level.into_iter()) {
            let n = ring.len();
            let at = |k: usize| z[ring[k % n]];
            let same = |j: usize, k: usize| (at(j) - at(k)).abs() < 2e-3;
            if !matches!(n, 5 | 6) {
                continue;
            }
            let is_front = |k: &usize| {
                let (before, after) = (k + n - 1, k + 2);
                same(*k, k + 1)
                    && same(before, after)
                    && at(*k) > at(before) + 0.2
                    && at(before) > at(k + 3) + 0.2
                    && same(k + 3, k + n - 2)
            };
            let Some(k) = (0..n).find(is_front) else { continue };
            let atoms = [k + n - 1, k, k + 1, k + 2].map(|k| ids[ring[k % n]]);
            let narrow = [Some(atoms[0]), None, Some(atoms[3])];
            for (pair, narrow) in atoms.windows(2).zip(narrow) {
                out.extend(self.bond_between(pair[0], pair[1]).map(|b| (b, narrow)));
            }
        }
        out
    }
}

/// Places of ring atoms, O first, seen from the front: y up, z to the front.
const SIX: [Point; 6] = [
    [0.65, 0.48, -0.9],
    [1.25, 0.0, 0.0],
    [0.65, -0.48, 0.9],
    [-0.65, -0.48, 0.9],
    [-1.25, 0.0, 0.0],
    [-0.65, 0.48, -0.9],
];
const FIVE: [Point; 5] = [
    [0.0, 0.55, -1.0],
    [1.05, 0.08, -0.25],
    [0.62, -0.5, 0.8],
    [-0.62, -0.5, 0.8],
    [-1.05, 0.08, -0.25],
];

/// Sugars being laid out with their rings seen from the front.
struct Haworth<'a> {
    b: &'a Balls,
    rings: Vec<Vec<usize>>,
    /// How far wedges outside the rings stand out.
    lifts: BTreeMap<(usize, usize), f64>,
    at: Vec<Option<Point>>,
}

impl<'a> Haworth<'a> {
    fn new(s: &Struct, b: &'a Balls) -> Option<Haworth<'a>> {
        let rings = sugar_rings(b);
        // Rings that share atoms with others cannot lie flat beside them.
        let count = |i: &usize| b.rings.iter().filter(|r| r.contains(i)).count();
        let rings: Vec<_> = rings.into_iter().filter(|r| r.iter().all(|i| count(i) == 1)).collect();
        if rings.is_empty() {
            return None;
        }
        let index: BTreeMap<Id, usize> = b.ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let mut lifts = BTreeMap::new();
        for x in s.bonds.values() {
            let up = match x.stereo {
                BondStereo::Up => 0.7,
                BondStereo::Down => -0.7,
                _ => continue,
            };
            if let (Some(a), Some(z)) = (index.get(&x.begin), index.get(&x.end)) {
                lifts.insert((*a, *z), up);
            }
        }
        Some(Haworth { at: vec![None; b.number.len()], b, rings, lifts })
    }

    fn place(mut self) -> Vec<Point> {
        self.ring(0, 1, [0.0; 3], false);
        let lost = self.b.drawn.iter().map(|p| mul(*p, 1.0 / UNIT));
        self.at.iter().zip(lost).map(|(p, d)| mul(p.unwrap_or(d), UNIT)).collect()
    }

    /// Put a ring down with one of its atoms there, and all that hangs on it.
    /// One that is turned over has its other side up, as the fructose of sucrose.
    fn ring(&mut self, which: usize, anchor: usize, there: Point, turned: bool) {
        let ring = self.rings[which].clone();
        let places: &[Point] = if ring.len() == 6 { &SIX } else { &FIVE };
        let places: Vec<Point> =
            places.iter().map(|p| [if turned { -p[0] } else { p[0] }, p[1], p[2]]).collect();
        let mut by = sub(there, places[anchor]);
        by[2] = 0.0;
        let n = ring.len();
        for (i, p) in ring.iter().zip(&places) {
            self.at[*i] = Some(add(*p, by));
        }
        for k in 0..n {
            let (i, here) = (ring[k], add(places[k], by));
            let sides = [ring[(k + n - 1) % n], ring[(k + 1) % n]];
            let others: Vec<usize> =
                self.b.near[i].iter().copied().filter(|j| !sides.contains(j)).collect();
            let [first, second] = others[..] else { continue };
            let up = self.is_up(i, sides, [first, second], [k, n]);
            let up = if turned { -up } else { up };
            for (j, dir) in [(first, up), (second, -up)] {
                if self.at[j].is_none() {
                    self.hang(i, j, here, [places[k][0], dir]);
                }
            }
        }
    }

    /// 1 if the first of two neighbors outside of the ring is above it, else -1.
    fn is_up(&self, i: usize, sides: [usize; 2], others: [usize; 2], [k, n]: [usize; 2]) -> f64 {
        let Some((_, order, sign)) = self.b.hands.iter().find(|(c, ..)| *c == i) else {
            // Nobody said. What is drawn goes up, a hydrogen down.
            return if others[0] < self.b.ids.len() { 1.0 } else { -1.0 };
        };
        if sign * seen_from_above(*order, sides, others[0], [k, n]) > 0.0 { 1.0 } else { -1.0 }
    }

    /// Put what is bonded to a ring above or below it. `side` has on which half
    /// of the ring that is, and whether up.
    fn hang(&mut self, from: usize, first: usize, here: Point, side: [f64; 2]) {
        let b = self.b;
        let heavy = |j: &usize| *j < b.ids.len();
        // One or two atoms between two rings have them on either side.
        let is_free = |j: &usize| *j != from && self.at[*j].is_none() && heavy(j);
        let in_sugar = |j: &usize| self.rings.iter().any(|r| r.contains(j));
        let only = |i: usize, but: usize| {
            let mut all = b.near[i].iter().copied().filter(|j| *j != but && heavy(j));
            let one = all.next().filter(is_free);
            one.filter(|_| all.next().is_none() && !in_sugar(&i))
        };
        let second = only(first, from);
        let link = match second {
            Some(j) if in_sugar(&j) => Some((first, None, j)),
            Some(m) => only(m, first).filter(in_sugar).map(|j| (m, Some(m), j)),
            None => None,
        };
        if let Some((last, between, j)) = link {
            let which = self.rings.iter().position(|r| r.contains(&j)).unwrap_or_default();
            let ring = self.rings[which].clone();
            let n = ring.len();
            let k = ring.iter().position(|i| *i == j).unwrap_or_default();
            let sides = [ring[(k + n - 1) % n], ring[(k + 1) % n]];
            let mut others: Vec<usize> =
                b.near[j].iter().copied().filter(|x| !sides.contains(x)).collect();
            others.sort_by_key(|x| *x != last);
            let up = match others[..] {
                [a, z] => self.is_up(j, sides, [a, z], [k, n]),
                _ => side[1],
            };
            let out = if side[0] < 0.0 { -1.0 } else { 1.0 };
            // Linked by the far side, it is turned over.
            let own = out * if n == 6 { SIX[k][0] } else { FIVE[k][0] };
            let turned = own > 0.1;
            let (own, up) = if turned { (-own, -up) } else { (own, up) };
            // Clear of everything that is there.
            let edge = self.at.iter().flatten().map(|p| p[0] * out).fold(f64::MIN, f64::max);
            let clear = edge + 0.5 + SIX[1][0] + own;
            let there = if let Some(m) = between {
                let y = here[1] + 0.85 * side[1];
                let x = (here[0] * out + 0.85).max(clear) * out;
                self.at[first] = Some([here[0], y, here[2]]);
                self.at[m] = Some([x, y, 0.0]);
                [x, y - 0.85 * up, 0.0]
            } else {
                let middle = add(here, [0.75 * out, 0.6 * side[1], 0.0]);
                self.at[first] = Some(middle);
                [(middle[0] * out + 0.75).max(clear) * out, middle[1] - 0.6 * up, 0.0]
            };
            self.ring(which, k, there, turned);
            return;
        }
        // Short enough to stay inside of the ring in front.
        let long = match here[2] * side[1] {
            inside if inside < 0.5 => 0.85,
            _ if side[1] > 0.0 => 0.6,
            _ => 0.45,
        };
        let end = add(here, [0.0, long * side[1], 0.0]);
        // The rest keeps its drawing and is turned to fit.
        let old = mul(sub(b.drawn[first], b.drawn[from]), 1.0 / UNIT);
        let turn = (side[1] * PI / 2.0) - old[1].atan2(old[0]);
        let (s, c) = turn.sin_cos();
        let (mut todo, start) = (vec![(from, first, 0.0)], b.drawn[first]);
        // It bends away from the middle of the ring.
        let mut lean = 0.0;
        for j in b.near[first].iter().filter(|j| **j != from && heavy(j)) {
            let d = sub(b.drawn[*j], start);
            lean += d[0] * c - d[1] * s;
        }
        let flip = if lean * side[0] < 0.0 { -1.0 } else { 1.0 };
        let mut done = BTreeSet::from([from]);
        while let Some((_, i, depth)) = todo.pop() {
            if !done.insert(i) || self.at[i].is_some() {
                continue;
            }
            let d = mul(sub(b.drawn[i], start), 1.0 / UNIT);
            // Turning over moves what was in front to the back.
            let (x, y) = (d[0] * c - d[1] * s, d[0] * s + d[1] * c);
            self.at[i] = Some(add(end, [x * flip, y, depth * flip]));
            for j in &b.near[i] {
                let lift = |a, z| self.lifts.get(&(a, z)).copied().unwrap_or(0.0);
                let lift = lift(i, *j) - lift(*j, i);
                todo.push((i, *j, depth + lift));
            }
        }
    }
}
