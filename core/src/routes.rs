//! The way bonds between monomers are drawn.
//!
//! In the snake layout, bonds of side chains go around the monomers: down from
//! the upper one, along the gap between two rows, down the gap between two
//! columns, and along the last gap to the other end. Bonds that share a gap get
//! a lane each. This follows Ketcher's canvas matrix, so that a drawing has the
//! same lanes there and here.

use std::collections::{BTreeMap, BTreeSet};

use crate::geom::{Vec2, dist_to_segment, v2};
use crate::model::{Id, Struct};
use crate::monomers::{Class, Kinds, Link, LinkEnd};

/// Half the size of a monomer, in bond lengths.
const HALF: f64 = 0.375;
/// The gap between two lanes.
const LANE: f64 = 3.0 / 40.0;
/// How far a bond goes straight out of a monomer.
const OUT: f64 = 15.0 / 40.0;
const ROUND: f64 = 5.0 / 40.0;
/// Half the width and height of a cell.
const CELL: [f64; 2] = [30.0 / 40.0, 20.0 / 40.0];
/// With more monomers than this Ketcher does not look for what is in the way.
const TOO_MANY: usize = 500;

/// A bond's way, and whether it is one of a side chain.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Route {
    pub way: Vec<Vec2>,
    pub is_side: bool,
}

/// A row and a column.
type Cell = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Heading {
    Right,
    Left,
    Down,
    /// Where it arrives.
    End,
}

/// One bond in one cell.
#[derive(Debug, Clone, Copy)]
struct Pass {
    link: Id,
    heading: Heading,
    /// Whether this is the first or last cell of the bond.
    is_end: bool,
    is_upright: bool,
    /// Lanes along rows and along columns.
    x: i32,
    y: i32,
}

/// Rows and columns of monomers, with the bonds that go through them.
#[derive(Default)]
struct Matrix {
    size: Cell,
    monomers: BTreeMap<Cell, Id>,
    /// By row and column.
    cells: BTreeMap<Cell, Vec<Pass>>,
    /// The cells of each bond, from the upper left end.
    ways: BTreeMap<Id, Vec<Cell>>,
}

impl Struct {
    /// Ways of all bonds of monomers.
    pub fn routes(&self, kinds: &Kinds, snake: bool) -> BTreeMap<Id, Route> {
        let sides: BTreeSet<Id> =
            self.links.iter().filter(|(_, l)| self.is_side(l, kinds)).map(|(id, _)| id).collect();
        let blocked: BTreeSet<Id> =
            self.links.iter().filter(|(_, l)| self.is_blocked(l)).map(|(id, _)| id).collect();
        let around: BTreeSet<Id> = sides.union(&blocked).copied().collect();
        let matrix = if snake { Matrix::new(self, &around) } else { Matrix::default() };
        let route = |(id, l): (Id, &Link)| {
            let way = match (matrix.ways.get(&id), blocked.contains(&id)) {
                (Some(cells), _) => matrix.way(self, id, cells),
                (None, true) if !snake => self.around(l, sides.contains(&id)),
                _ => self.link_way(l, kinds, snake && !sides.contains(&id)),
            };
            (id, Route { way, is_side: sides.contains(&id) })
        };
        self.links.iter().map(route).collect()
    }

    /// Whether a bond is not part of the backbone of a chain.
    fn is_side(&self, l: &Link, kinds: &Kinds) -> bool {
        let [LinkEnd::Monomer(a, p), LinkEnd::Monomer(b, q)] = &l.ends else { return false };
        if l.is_hydrogen() {
            return true;
        }
        let class = |m: &Id| self.monomers.get(*m).map(|m| kinds.get(m).class);
        let is_backbone = |p: &str| p == "R1" || p == "R2";
        let is_base = |m: &Id| class(m) == Some(Class::Base);
        let sugar_and_base = |s: &Id, p: &str, b: &Id, q: &str| {
            p == "R3" && q == "R1" && class(s) == Some(Class::Sugar) && is_base(b)
        };
        if p.is_empty() || q.is_empty() {
            return false;
        }
        if sugar_and_base(a, p, b, q) || sugar_and_base(b, q, a, p) {
            return false;
        }
        // What hangs on the R2 of a base with a sugar is not a backbone either.
        let on_base = |base: &Id, p: &str, q: &str| {
            p == "R2" && q == "R1" && is_base(base) && self.has_sugar(*base, kinds)
        };
        !(is_backbone(p) && is_backbone(q)) || p == q || on_base(a, p, q) || on_base(b, q, p)
    }

    fn has_sugar(&self, base: Id, kinds: &Kinds) -> bool {
        self.links.values().any(|l| {
            let [LinkEnd::Monomer(a, p), LinkEnd::Monomer(b, q)] = &l.ends else { return false };
            let sugar = match (*a == base && p == "R1", *b == base && q == "R1") {
                (true, _) => b,
                (_, true) => a,
                _ => return false,
            };
            self.monomers.get(*sugar).is_some_and(|m| kinds.get(m).class == Class::Sugar)
        })
    }

    /// Whether another monomer is in the way of a level or upright bond.
    fn is_blocked(&self, l: &Link) -> bool {
        let [Some(a), Some(b)] = [l.ends[0].monomer(), l.ends[1].monomer()] else { return false };
        let (Some(p), Some(q)) = (self.monomers.get(a), self.monomers.get(b)) else { return false };
        let (p, q) = (p.pos, q.pos);
        ((p.x - q.x).abs() < HALF || (p.y - q.y).abs() < HALF)
            && self.monomers.len() <= TOO_MANY
            && self
                .monomers
                .iter()
                .any(|(id, m)| id != a && id != b && dist_to_segment(m.pos, p, q) < HALF)
    }

    /// Around what is in the way, without rows and columns to go by.
    fn around(&self, l: &Link, is_side: bool) -> Vec<Vec2> {
        let at = |i: usize| self.monomers.get(l.ends[i].monomer()?).map(|m| m.pos);
        let (Some(a), Some(b)) = (at(0), at(1)) else { return Vec::new() };
        let more = if is_side { 0.65 } else { 0.75 };
        let (min, max) = (v2(a.x.min(b.x), a.y.min(b.y)), v2(a.x.max(b.x), a.y.max(b.y)));
        let size = max - min;
        let grow = if size.x < size.y { v2(more, 0.0) } else { v2(0.0, more) };
        let (min, max) = (min - grow, max + grow);
        let middle = (min + max) * 0.5;
        let corner = |p: Vec2| {
            if (p.x - middle.x).abs() < (p.y - middle.y).abs() {
                v2(if p.x > middle.x { min.x } else { max.x }, p.y)
            } else {
                v2(p.x, if p.y > middle.y { max.y } else { min.y })
            }
        };
        let (first, second) = (corner(a), corner(b));
        let is_upright = (a.x - middle.x).abs() < (a.y - middle.y).abs();
        let third = if is_upright { v2(first.x, second.y) } else { v2(second.x, first.y) };
        vec![a, first, third, b]
    }
}

impl Matrix {
    fn new(s: &Struct, around: &BTreeSet<Id>) -> Matrix {
        let mut m = Matrix::default();
        // Only worth the trouble when there is something to go around.
        if around.is_empty() {
            return m;
        }
        let rounded = |p: Vec2| (p.y.round() as i64, p.x.round() as i64);
        let places: Vec<(Id, (i64, i64))> =
            s.monomers.iter().map(|(id, m)| (id, rounded(m.pos))).collect();
        let index = |all: BTreeSet<i64>| -> BTreeMap<i64, usize> {
            all.into_iter().enumerate().map(|(i, v)| (v, i)).collect()
        };
        let rows = index(places.iter().map(|p| p.1.0).collect());
        let columns = index(places.iter().map(|p| p.1.1).collect());
        m.size = (rows.len(), columns.len());
        for (id, (y, x)) in places {
            m.monomers.insert((rows[&y], columns[&x]), id);
        }
        let cell_of: BTreeMap<Id, Cell> = m.monomers.iter().map(|(at, id)| (*id, *at)).collect();
        let mut bonds: Vec<(Cell, Id, Cell)> = Vec::new();
        for id in around {
            let Some(l) = s.links.get(*id) else { continue };
            let ends = l.ends.each_ref().map(|e| cell_of.get(&e.monomer()?).copied());
            if let [Some(a), Some(b)] = ends {
                bonds.extend((a != b).then_some((a.min(b), *id, a.max(b))));
            }
        }
        bonds.sort_unstable();
        for (from, id, to) in bonds {
            m.lay(id, from, to);
        }
        m.lanes(Heading::Left);
        m.right_lanes();
        m.lanes(Heading::Right);
        m.lanes(Heading::Down);
        m
    }

    /// Put a bond in its cells: along its row, then down the last column before
    /// the other end.
    fn lay(&mut self, link: Id, from: Cell, to: Cell) {
        let is_upright = from.1 == to.1;
        let along = if to.1 > from.1 { Heading::Right } else { Heading::Left };
        let pass = |heading, is_end| Pass { link, heading, is_end, is_upright, x: 0, y: 0 };
        let mut way = vec![(from, pass(if is_upright { Heading::Down } else { along }, true))];
        let (mut row, mut column) = from;
        while column.abs_diff(to.1) > 1 {
            column = if to.1 > column { column + 1 } else { column - 1 };
            way.push(((row, column), pass(along, false)));
        }
        while to.0 - row > 1 {
            row += 1;
            way.push(((row, column), pass(Heading::Down, false)));
        }
        way.push((to, pass(if is_upright { Heading::Down } else { Heading::End }, true)));
        self.ways.insert(link, way.iter().map(|w| w.0).collect());
        for (at, pass) in way {
            self.cells.entry(at).or_default().push(pass);
        }
    }

    fn each_pass(&mut self, link: Id, mut f: impl FnMut(&mut Pass)) {
        for at in self.ways.get(&link).into_iter().flatten() {
            let passes = self.cells.get_mut(at).into_iter().flatten();
            passes.filter(|p| p.link == link).for_each(&mut f);
        }
    }

    /// Give the bonds that go one way lanes next to each other.
    fn lanes(&mut self, heading: Heading) {
        let (rows, columns) = self.size;
        let down = heading == Heading::Down;
        // The order cells are gone through in, where empty ones count too.
        let place = |(row, column): Cell| match heading {
            Heading::Left => row * columns + column,
            Heading::Down => (columns - 1 - column) * rows + (rows - 1 - row),
            _ => (rows - 1 - row) * columns + (columns - 1 - column),
        };
        let mut order: Vec<(usize, Cell)> = self.cells.keys().map(|at| (place(*at), *at)).collect();
        order.sort_unstable();
        let mut current: BTreeSet<Id> = BTreeSet::new();
        let mut last = None;
        for (i, at) in order {
            if last.is_some_and(|l| l + 1 != i) {
                current.clear();
            }
            last = Some(i);
            let here = self.cells[&at].clone();
            let most = here.iter().map(|p| if down { p.y } else { p.x }).max().unwrap_or(0);
            for p in here.iter().filter(|p| p.heading == heading && !p.is_end) {
                if current.insert(p.link) {
                    self.each_pass(p.link, |p| *(if down { &mut p.y } else { &mut p.x }) = most);
                }
            }
            for p in here.iter().filter(|p| p.is_end) {
                if current.remove(&p.link) {
                    for other in current.clone() {
                        self.each_pass(other, |p| *(if down { &mut p.y } else { &mut p.x }) += 1);
                    }
                } else if p.heading == heading {
                    current.insert(p.link);
                }
            }
            if if down { at.0 == 0 } else { at.1 == 0 } {
                current.clear();
            }
            current.retain(|link| here.iter().any(|p| p.link == *link));
        }
    }

    /// Bonds to the right go outside those to the left.
    fn right_lanes(&mut self) {
        let mut seen = BTreeSet::new();
        for at in self.cells.keys().copied().collect::<Vec<_>>() {
            let here = self.cells[&at].clone();
            let most = here.iter().map(|p| p.x).max().unwrap_or(0);
            for p in here.iter().filter(|p| p.heading == Heading::Right) {
                self.each_pass(p.link, |p| p.x = most);
                seen.insert(p.link);
            }
        }
        for link in seen {
            self.each_pass(link, |p| p.x += i32::from(p.heading == Heading::Right));
        }
    }

    fn way(&self, s: &Struct, link: Id, cells: &[Cell]) -> Vec<Vec2> {
        let pos = |at: &Cell| s.monomers.get(*self.monomers.get(at)?).map(|m| m.pos);
        let pass = |at: &Cell| self.cells.get(at)?.iter().find(|p| p.link == link);
        let (first, last) = (&cells[0], &cells[cells.len() - 1]);
        let (Some(a), Some(b)) = (pos(first), pos(last)) else { return Vec::new() };
        let (Some(out), Some(into)) = (pass(first), pass(last)) else { return Vec::new() };
        let between = &cells[1..cells.len() - 1];
        let is_free = |at: &Cell| !self.monomers.contains_key(at);
        let way = if out.is_upright && between.iter().all(is_free) {
            vec![a, b]
        } else if first.0 == last.0 {
            let y = a.y - OUT - f64::from(out.x) * LANE - ROUND;
            vec![a, v2(a.x, y), v2(b.x, y), b]
        } else {
            let near = last.0 - first.0 == 1;
            let turn = self.turn(link, cells, a, pos);
            // The lanes along the last row.
            let shared = cells.iter().flat_map(|at| &self.cells[at]).filter(|p| !p.is_upright);
            let most = shared.map(|p| p.x).max().unwrap_or(0);
            let lane = if near { most - into.x } else { into.x };
            let y = b.y - CELL[1] - f64::from(into.y + lane) * LANE;
            let round = if near || is_free(&cells[1]) { 0.0 } else { ROUND };
            let start = a.y + OUT + f64::from(out.x) * LANE + round;
            let mut way = vec![a];
            if let Some(x) = turn {
                way.extend([v2(a.x, start), v2(x, start), v2(x, y)]);
            } else {
                // Ketcher has begun its turn by then, and goes on from there.
                let x = if b.x > a.x { round } else { -round };
                way.extend([v2(a.x, start), v2(a.x + x, start), v2(a.x + x, y)]);
            }
            way.extend([v2(b.x, y), b]);
            way
        };
        // From the first end of the bond to the second.
        let starts = s.links.get(link).and_then(|l| l.ends[0].monomer());
        if self.monomers.get(first).copied() == starts {
            way
        } else {
            way.into_iter().rev().collect()
        }
    }

    /// Where a bond turns down between two columns, if it does.
    fn turn(
        &self,
        link: Id,
        cells: &[Cell],
        start: Vec2,
        pos: impl Fn(&Cell) -> Option<Vec2>,
    ) -> Option<f64> {
        let pass = |at: &Cell| self.cells[at].iter().find(|p| p.link == link);
        let first = pass(&cells[0])?;
        let end = pos(&cells[cells.len() - 1])?;
        let (at, right) = if first.is_upright {
            (cells[0], false)
        } else {
            // The last cell with a monomer before the way goes down past others.
            let mut before = None;
            let mut turn = None;
            for at in &cells[..cells.len() - 1] {
                if !self.monomers.contains_key(at) {
                    continue;
                }
                let heading = pass(at)?.heading;
                if let Some((old, was)) = before
                    && was != heading
                {
                    turn = Some(old);
                    break;
                }
                before = Some((*at, heading));
            }
            (turn?, start.x < end.x)
        };
        let (here, p) = (&self.cells[&at], pass(&at)?);
        let side = if right { 1.0 } else { -1.0 };
        let most = |f: fn(&Pass) -> i32| here.iter().map(f).max().unwrap_or(0).max(0);
        let (x, y) = (most(|p| p.x), most(|p| p.y));
        let lane = if p.is_upright { -1.0 } else { side };
        let lanes = f64::from(y + 1 - p.y) + lane * f64::from(x + 1 - p.x);
        Some(pos(&at)?.x + side * CELL[0] + lanes * LANE)
    }
}
