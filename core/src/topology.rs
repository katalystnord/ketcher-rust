//! What follows from a drawing: neighbors, rings, valence and implicit hydrogens.
//!
//! The rules are those of Ketcher (`struct.ts`, `atom.ts`, `loop.ts`), which in
//! turn follow Indigo, so both programs show the same hydrogens and warnings.

use std::collections::BTreeMap;
use std::f64::consts::PI;

use crate::elements::element;
use crate::geom::{Vec2, segments_cross, v2};
use crate::haptic::is_center;
use crate::model::{Atom, BondKind, Id, Struct};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum ValenceMode {
    #[default]
    Default,
    /// Metals get neither implicit hydrogens nor valence warnings.
    Biovia2017,
}

/// One direction of a bond. Half bonds `2i` and `2i + 1` belong to the same bond.
#[derive(Debug, Clone)]
pub struct HalfBond {
    pub bond: Id,
    pub begin: Id,
    pub end: Id,
    pub dir: Vec2,
    pub angle: f64,
    pub ring: Option<usize>,
    next: usize,
    pub left_sin: f64,
    pub left_cos: f64,
    pub right_sin: f64,
    pub right_cos: f64,
}

impl HalfBond {
    pub fn norm(&self) -> Vec2 {
        self.dir.turn_left()
    }
}

#[derive(Debug, Clone)]
pub struct Ring {
    pub half_bonds: Vec<usize>,
    pub double_bonds: usize,
    pub aromatic: bool,
    pub convex: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AtomInfo {
    pub implicit_h: i32,
    pub bad_valence: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Topology {
    pub half_bonds: Vec<HalfBond>,
    /// First half bond of each bond.
    pub of_bond: BTreeMap<Id, usize>,
    /// Half bonds leaving each atom, by angle.
    pub neighbors: BTreeMap<Id, Vec<usize>>,
    pub rings: Vec<Ring>,
    pub atoms: BTreeMap<Id, AtomInfo>,
}

impl Topology {
    pub fn new(s: &Struct, mode: ValenceMode) -> Topology {
        let mut t = Topology::default();
        t.build_half_bonds(s);
        t.find_rings(s);
        for (id, atom) in s.atoms.iter() {
            let info = t.implicit_hydrogens(s, id, atom, mode);
            t.atoms.insert(id, info);
        }
        t
    }

    pub fn neighbors(&self, atom: Id) -> &[usize] {
        self.neighbors.get(&atom).map_or(&[], Vec::as_slice)
    }

    pub fn info(&self, atom: Id) -> AtomInfo {
        self.atoms.get(&atom).copied().unwrap_or_default()
    }

    /// Middle of the widest free sector around an atom.
    pub fn free_direction(&self, atom: Id) -> Vec2 {
        let angles: Vec<f64> =
            self.neighbors(atom).iter().map(|h| self.half_bonds[*h].angle).collect();
        let (mut from, mut widest) = (-PI / 2.0, 0.0);
        for (i, a) in angles.iter().enumerate() {
            let next = angles.get(i + 1).copied().unwrap_or(angles[0] + 2.0 * PI);
            if next - a > widest {
                (from, widest) = (*a, next - a);
            }
        }
        Vec2::from_angle(from + widest / 2.0)
    }

    pub fn is_bond_in_ring(&self, bond: Id) -> bool {
        self.of_bond.get(&bond).is_some_and(|h| {
            self.half_bonds[*h].ring.is_some() || self.half_bonds[*h + 1].ring.is_some()
        })
    }

    fn build_half_bonds(&mut self, s: &Struct) {
        let group: BTreeMap<Id, Id> = s
            .sgroups
            .iter()
            .filter(|(_, g)| g.is_contracted())
            .flat_map(|(id, g)| g.atoms.iter().map(move |a| (*a, id)))
            .collect();
        self.neighbors = s.atoms.ids().map(|a| (a, Vec::new())).collect();
        for (id, b) in s.bonds.iter() {
            if !s.atoms.contains(b.begin) || !s.atoms.contains(b.end) {
                continue;
            }
            let (g1, g2) = (group.get(&b.begin), group.get(&b.end));
            let place = |atom: Id, g: Option<&Id>| match g.and_then(|g| s.sgroups.get(*g)) {
                Some(g) if g1 != g2 => s.contracted_pos(g),
                _ => s.pos(atom),
            };
            let d = place(b.end, g2) - place(b.begin, g1);
            let dir = if d.len() > 1e-4 { d.normalized() } else { v2(1.0, 0.0) };
            let first = self.half_bonds.len();
            self.of_bond.insert(id, first);
            for (begin, end, dir) in [(b.begin, b.end, dir), (b.end, b.begin, -dir)] {
                self.neighbors.entry(begin).or_default().push(self.half_bonds.len());
                self.half_bonds.push(HalfBond {
                    bond: id,
                    begin,
                    end,
                    dir,
                    angle: dir.angle(),
                    ring: None,
                    next: 0,
                    left_sin: 0.0,
                    left_cos: 0.0,
                    right_sin: 0.0,
                    right_cos: 0.0,
                });
            }
        }
        for list in self.neighbors.values_mut() {
            list.sort_by(|a, b| self.half_bonds[*a].angle.total_cmp(&self.half_bonds[*b].angle));
            for i in 0..list.len() {
                let (left, hb) = (list[i], list[(i + 1) % list.len()]);
                self.half_bonds[left ^ 1].next = hb;
                let (dl, dh) = (self.half_bonds[left].dir, self.half_bonds[hb].dir);
                let (cos, sin) = (dl.dot(dh), dl.cross(dh));
                (self.half_bonds[left].right_cos, self.half_bonds[left].right_sin) = (cos, sin);
                (self.half_bonds[hb].left_cos, self.half_bonds[hb].left_sin) = (cos, sin);
            }
        }
    }

    fn turn(&self, a: usize, b: usize) -> f64 {
        self.half_bonds[a].dir.angle_to(self.half_bonds[b].dir)
    }

    fn find_rings(&mut self, s: &Struct) {
        let mut visited = vec![false; self.half_bonds.len()];
        for start in 0..self.half_bonds.len() {
            if visited[start] {
                continue;
            }
            let mut walk = Vec::new();
            let mut at = start;
            loop {
                visited[at] = true;
                walk.push(at);
                at = self.half_bonds[at].next;
                if at == start || walk.len() > self.half_bonds.len() {
                    break;
                }
            }
            for part in self.partition(walk) {
                if !self.is_inner(&part) || self.crosses_itself(s, &part) {
                    continue;
                }
                let kind = |h: &usize| s.bonds.get(self.half_bonds[*h].bond).map(|b| b.kind);
                let ring = Ring {
                    double_bonds: part.iter().filter(|h| kind(h) == Some(BondKind::Double)).count(),
                    aromatic: part.iter().all(|h| kind(h) == Some(BondKind::Aromatic)),
                    convex: (0..part.len())
                        .all(|i| self.turn(part[i], part[(i + 1) % part.len()]) <= 0.0),
                    half_bonds: part,
                };
                for h in &ring.half_bonds {
                    self.half_bonds[*h].ring = Some(self.rings.len());
                }
                self.rings.push(ring);
            }
        }
    }

    /// Split a closed walk that passes through an atom more than once.
    fn partition(&self, walk: Vec<usize>) -> Vec<Vec<usize>> {
        let mut parts = Vec::new();
        // Where in `path` each atom was passed, and for every step of the path
        // what was known of its atom before, to go back to.
        let mut first: BTreeMap<Id, usize> = BTreeMap::new();
        let mut before: Vec<Option<usize>> = Vec::new();
        let mut path: Vec<usize> = Vec::new();
        for h in walk {
            let hb = &self.half_bonds[h];
            path.push(h);
            let Some(&from) = first.get(&hb.end) else {
                before.push(first.insert(hb.begin, path.len() - 1));
                continue;
            };
            let part = path.split_off(from);
            for (step, was) in part.iter().zip(before.split_off(from)).rev() {
                let atom = self.half_bonds[*step].begin;
                match was {
                    Some(at) => first.insert(atom, at),
                    None => first.remove(&atom),
                };
            }
            parts.push(part);
        }
        if !path.is_empty() {
            parts.push(path);
        }
        parts
    }

    fn is_inner(&self, walk: &[usize]) -> bool {
        let total: f64 = (0..walk.len())
            .map(|i| {
                let (a, b) = (walk[i], walk[(i + 1) % walk.len()]);
                if a == b ^ 1 { PI } else { self.turn(a, b) }
            })
            .sum();
        (2.0 * PI + total).abs() < PI
    }

    fn crosses_itself(&self, s: &Struct, walk: &[usize]) -> bool {
        let ends = |h: usize| (self.half_bonds[h].begin, self.half_bonds[h].end);
        walk.iter().enumerate().any(|(i, h)| {
            let (a, b) = ends(*h);
            walk.iter().skip(i + 2).any(|k| {
                let (c, d) = ends(*k);
                ![c, d].iter().any(|x| *x == a || *x == b)
                    && segments_cross(s.pos(a), s.pos(b), s.pos(c), s.pos(d))
            })
        })
    }

    /// Bond orders at an atom, and whether it has an aromatic bond.
    fn connections(&self, s: &Struct, atom: Id) -> (i32, bool) {
        let list = self.neighbors(atom);
        // A haptic bond counts as a single one, except at the metal.
        let haptic = s.haptics.values().filter(|h| h.atoms().any(|a| a == atom)).count();
        let metal = s.atoms.get(atom).is_some_and(|a| is_center(&a.label));
        let mut sum = if metal { 0 } else { haptic as i32 };
        for h in list {
            let Some(b) = s.bonds.get(self.half_bonds[*h].bond) else {
                return (-1, false);
            };
            match b.kind {
                BondKind::Single => sum += 1,
                BondKind::Double => sum += 2,
                BondKind::Triple => sum += 3,
                BondKind::Dative | BondKind::Hydrogen => {}
                BondKind::Aromatic => {
                    let near = list.len() + haptic;
                    return (if near == 1 { -1 } else { near as i32 }, true);
                }
                BondKind::SingleOrDouble
                | BondKind::SingleOrAromatic
                | BondKind::DoubleOrAromatic
                | BondKind::Any
                | BondKind::Other(_) => return (-1, false),
            }
        }
        (sum, false)
    }

    fn implicit_hydrogens(&self, s: &Struct, id: Id, atom: &Atom, mode: ValenceMode) -> AtomInfo {
        let h = |implicit_h| AtomInfo { implicit_h, bad_valence: false };
        let (mut conn, aromatic) = self.connections(s, id);
        if aromatic {
            if atom.charge == 0 && atom.label == "C" {
                match conn {
                    3 => return h(-atom.radical.electrons()),
                    2 => return h(1 - atom.radical.electrons()),
                    _ => {}
                }
            } else if atom.implicit_h_count.unwrap_or(0) == 0 {
                return h(0);
            } else {
                conn += 1;
            }
        }
        if conn < 0 || atom.is_query() || atom.attachment_points != 0 {
            return h(0);
        }
        if atom.explicit_valence >= 0 {
            let left = match element(&atom.label) {
                Some(_) => atom.explicit_valence - valence_without_hydrogens(atom, conn),
                None => 0,
            };
            return AtomInfo { implicit_h: left.max(0), bad_valence: left < 0 };
        }
        let Some(count) = default_hydrogens(atom, conn, mode) else {
            return h(0);
        };
        let count = atom.implicit_h_count.unwrap_or(count);
        AtomInfo { implicit_h: count.max(0), bad_valence: count < 0 }
    }
}

/// The charge to count valences with. Beyond any real charge the rules say the
/// same for all, and a damaged file may hold one that is too large to add to.
fn charge(atom: &Atom) -> i32 {
    atom.charge.clamp(-99, 99)
}

fn valence_without_hydrogens(atom: &Atom, conn: i32) -> i32 {
    let rad = atom.radical.electrons();
    let q = charge(atom);
    let charge_is_free = match atom.label.as_str() {
        "B" | "Al" | "Ga" | "In" => q == -1 && rad + conn <= 4,
        "N" | "P" | "Sb" | "Bi" | "As" => q == 1 || q == 2,
        "O" => q >= 1,
        "S" | "Se" | "Po" | "Cl" | "Br" | "I" | "At" => q == 1,
        _ => false,
    };
    rad + conn + if charge_is_free { 0 } else { q.abs() }
}

/// Hydrogens needed to reach the usual valence; negative when it is exceeded,
/// `None` when the label has no valence rules.
fn default_hydrogens(atom: &Atom, conn: i32, mode: ValenceMode) -> Option<i32> {
    let label = atom.label.as_str();
    let q = charge(atom);
    let rad = atom.radical.electrons();
    let abs = q.abs();
    let Some(el) = element(label) else {
        return matches!(label, "D" | "T").then_some(1 - rad - conn - abs);
    };
    let metal = matches!(
        el.kind,
        "alkali" | "alkaline-earth" | "transition" | "post-transition" | "lanthanide" | "actinide"
    );
    if mode == ValenceMode::Biovia2017 && metal {
        return Some(0);
    }
    // Hydrogens to the smallest of these valences that fits, else to the last.
    let used = rad + conn + abs;
    let fit = |valences: &[i32], used: i32| {
        let v = valences.iter().find(|v| used <= **v).or(valences.last());
        v.map_or(0, |v| v - used)
    };
    Some(match el.group {
        1 => match label {
            "H" | "Li" | "Na" | "K" | "Rb" | "Cs" | "Fr" => 1 - used,
            _ => 0,
        },
        2 => {
            if used == 2 || used == 0 {
                0
            } else {
                -1
            }
        }
        3 => match label {
            "B" | "Al" | "Ga" | "In" => {
                if q == -1 {
                    4 - rad - conn
                } else {
                    3 - used
                }
            }
            "Tl" => match q {
                -1 => fit(&[2, 4], rad + conn),
                -2 => fit(&[3, 5], rad + conn),
                _ => fit(&[1, 3], used),
            },
            _ => 0,
        },
        4 => match label {
            "C" | "Si" | "Ge" => 4 - used,
            "Sn" | "Pb" => fit(&[2, 4], used),
            _ => 0,
        },
        5 => match (label, q) {
            ("N" | "P", 1) => 4 - rad - conn,
            ("N" | "P" | "Bi" | "Sb" | "As", 2) => 3 - rad - conn,
            ("N" | "P", _) => fit(&[3, 5], used),
            ("Bi" | "Sb", 1) if rad + conn <= 2 => 2 - rad - conn,
            ("Bi" | "Sb" | "As", 1) => 4 - rad - conn,
            ("Bi" | "Sb" | "As", _) => {
                if rad + conn <= 3 {
                    3 - used
                } else {
                    5 - used
                }
            }
            _ => 0,
        },
        6 => match label {
            "O" => {
                if q >= 1 {
                    3 - rad - conn
                } else {
                    2 - used
                }
            }
            "S" | "Se" | "Po" => {
                if q == 1 {
                    if conn <= 3 { 3 - rad - conn } else { 5 - rad - conn }
                } else {
                    fit(&[2, 4, 6], used)
                }
            }
            "Te" => match q {
                -1 | 0 | 2 if conn <= 2 => 2 - used,
                0 | 2 if conn <= 4 => 4 - used,
                0 if conn <= 6 => 6 - used,
                0 | 2 => -1,
                _ => 0,
            },
            _ => 0,
        },
        7 => match label {
            "F" => 1 - used,
            "Cl" | "Br" | "I" | "At" => match q {
                1 if conn <= 2 => 2 - rad - conn,
                1 if matches!(conn, 3 | 5) || conn >= 7 => -1,
                0 if conn <= 1 => 1 - rad - conn,
                0 if matches!(conn, 2 | 4 | 6) => {
                    if rad == 1 {
                        0
                    } else {
                        -1
                    }
                }
                0 if conn > 7 => -1,
                _ => 0,
            },
            _ => 0,
        },
        8 => match label {
            "Pt" => {
                if used <= 4 {
                    fit(&[2, 4], used)
                } else {
                    -1
                }
            }
            _ => {
                if used == 0 {
                    0
                } else {
                    -1
                }
            }
        },
        _ => 0,
    })
}
