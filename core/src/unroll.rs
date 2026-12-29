//! Writing out a repeating unit: the chain with every unit in it.

use std::collections::BTreeSet;
use std::f64::consts::PI;

use crate::edit::Selection;
use crate::geom::Vec2;
use crate::model::{Bond, BondStereo, Id, SGroup, SGroupKind, Struct};
use crate::repeat::NO_UNIT;
use crate::scene::Item;

/// More units than this are of no use in a drawing.
pub const MOST: u32 = 200;
pub const RING: &str =
    "The two ends of this unit are connected to each other outside of the brackets.";
pub const UNLIKE: &str = "The two bonds that the brackets are on must be of the same type.";
pub const UNKNOWN: &str =
    "How the units follow each other is not known: this one is marked either/unknown.";

/// Turning, or mirroring, from one place to another.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Placing {
    mirrored: bool,
    turn: f64,
    from: Vec2,
    to: Vec2,
}

impl Placing {
    fn apply(self, p: Vec2) -> Vec2 {
        let v = p - self.from;
        let v = if self.mirrored { Vec2 { x: v.x, y: -v.y } } else { v };
        v.rotate(self.turn) + self.to
    }

    fn half_turn(center: Vec2) -> Placing {
        Placing { mirrored: false, turn: PI, from: center, to: center }
    }

    /// Lays one bond on another, turned.
    fn turned(a: [Vec2; 2], b: [Vec2; 2]) -> Placing {
        let turn = (a[1] - a[0]).angle_to(b[1] - b[0]);
        Placing { mirrored: false, turn, from: a[0].lerp(a[1], 0.5), to: b[0].lerp(b[1], 0.5) }
    }

    /// Lays the bond into a unit on the one out of it so that units following
    /// each other go straight on: a zigzag needs every other one mirrored.
    fn onward(a: [Vec2; 2], b: [Vec2; 2]) -> Placing {
        let turned = Placing::turned(a, b);
        let turn = (a[1] - a[0]).angle() + (b[1] - b[0]).angle();
        let axis = Vec2::from_angle(0.5 * turn);
        let is_ahead = (turned.to - turned.from).dot(axis).abs() > 0.5;
        if turned.turn.abs() > 0.1 && is_ahead {
            Placing { mirrored: true, turn, ..turned }
        } else {
            turned
        }
    }
}

/// The last of the steps comes first.
fn place(steps: &[Placing], p: Vec2) -> Vec2 {
    steps.iter().rev().fold(p, |p, s| s.apply(p))
}

impl Struct {
    /// Whether this is a unit with brackets that can be written out.
    pub fn can_unroll(&self, group: Id) -> bool {
        self.sgroups.get(group).is_some_and(|g| {
            g.kind == SGroupKind::Sru && self.is_unit(&g.atoms.iter().copied().collect())
        })
    }

    /// Write out so many of a repeating unit, in place of its brackets.
    pub fn unroll(&mut self, group: Id, count: u32) -> Result<(), &'static str> {
        let g = self.sgroups.get(group).filter(|g| g.kind == SGroupKind::Sru).ok_or(NO_UNIT)?;
        let flips = match g.connectivity.as_str() {
            "eu" => return Err(UNKNOWN),
            c => c == "hh",
        };
        let unit: BTreeSet<Id> = g.atoms.iter().copied().collect();
        let crossing =
            self.bonds.iter().filter(|(_, b)| unit.contains(&b.begin) != unit.contains(&b.end));
        let mut ways: Vec<(Id, [Id; 2])> = crossing
            .map(|(id, b)| {
                let is_out = unit.contains(&b.begin);
                (id, if is_out { [b.begin, b.end] } else { [b.end, b.begin] })
            })
            .collect();
        // The chain grows to the right, or down.
        let middle = |w: &(Id, [Id; 2])| self.pos(w.1[0]).lerp(self.pos(w.1[1]), 0.5);
        ways.sort_by(|a, b| {
            let (a, b) = (middle(a), middle(b));
            let is_upright = (a.x - b.x).abs() < 1e-3;
            if is_upright { a.y.total_cmp(&b.y) } else { a.x.total_cmp(&b.x) }
        });
        let [(first, [a_in, a_out]), (last, [b_in, b_out])] = ways[..] else {
            return Err(NO_UNIT);
        };
        let (Some(into), Some(out)) = (self.bonds.get(first), self.bonds.get(last).cloned()) else {
            return Err(NO_UNIT);
        };
        if into.kind != out.kind {
            return Err(UNLIKE);
        }
        let mut cut = self.clone();
        cut.bonds.remove(last);
        let tail = cut.component_of(b_out);
        if tail.contains(&a_out) || tail.contains(&b_in) {
            return Err(RING);
        }

        self.sgroups.remove(group);
        if count < 2 {
            return Ok(());
        }
        let (piece, places) = self.subset(&unit);
        let before = [self.pos(a_out), self.pos(a_in)];
        let after = [self.pos(b_in), self.pos(b_out)];
        let around = |ends: [Vec2; 2]| Placing::half_turn(ends[0].lerp(ends[1], 0.5));
        let onward = Placing::onward(before, after);
        self.bonds.remove(last);
        // Groups around the unit are around all of them.
        let holds =
            |g: &SGroup| unit.iter().all(|a| g.atoms.contains(a)) && g.atoms.len() > unit.len();
        let outer: Vec<Id> =
            self.sgroups.iter().filter(|(_, g)| holds(g)).map(|(id, _)| id).collect();
        let is_from_unit = out.begin == b_in;
        let join = |s: &mut Struct, inner: Id, outer: Id, mirrored: bool| {
            let (begin, end) = if is_from_unit { (inner, outer) } else { (outer, inner) };
            let stereo = if mirrored { out.stereo.mirrored() } else { out.stereo };
            s.bonds.add(Bond { begin, end, stereo, ..out.clone() });
        };

        let mut steps: Vec<Placing> = Vec::new();
        let mut end = b_in;
        for n in 1..count {
            let is_turned = flips && n % 2 == 1;
            steps.push(match (flips, is_turned) {
                (false, _) => onward,
                (true, true) => around(after),
                (true, false) => around(before),
            });
            let mirrored = steps.iter().filter(|s| s.mirrored).count() % 2 == 1;
            let mut copy = piece.clone();
            // A mapping number is for one atom.
            copy.atoms.values_mut().for_each(|a| a.aam = 0);
            let all = copy.select_all();
            copy.shift_selection(&all, &|p| place(&steps, p), mirrored);
            let new = self.merge(&copy);
            let there = |a: Id| places.get(&a).and_then(|a| new.get(a)).copied();
            let (Some(start), Some(next)) = (
                there(if is_turned { b_in } else { a_in }),
                there(if is_turned { a_in } else { b_in }),
            ) else {
                return Err(NO_UNIT);
            };
            join(self, end, start, mirrored);
            for g in &outer {
                if let Some(g) = self.sgroups.get_mut(*g) {
                    g.atoms.extend(new.values());
                }
            }
            end = next;
        }
        if flips && count.is_multiple_of(2) {
            // The last one ends with what was its beginning.
            steps.push(Placing::turned(after, [before[1], before[0]]));
        }
        let mirrored = steps.iter().filter(|s| s.mirrored).count() % 2 == 1;
        let tail: Selection = self.selection_of(&tail);
        self.shift_selection(&tail, &|p| place(&steps, p), mirrored);
        join(self, end, b_out, mirrored);
        let touched: Vec<Id> = self.atoms.ids().collect();
        self.update_stereo(&touched);
        Ok(())
    }

    /// Turn the molecule of a bond, by as little as it takes, until the bond is
    /// level or upright.
    pub fn straighten(&mut self, bond: Id, upright: bool) {
        let Some(b) = self.bonds.get(bond) else { return };
        let (a, z) = (self.pos(b.begin), self.pos(b.end));
        let now = (z - a).angle();
        let quarter = if upright { 0.5 * PI } else { 0.0 };
        let turn = ((now - quarter) / PI).round() * PI + quarter - now;
        let pieces = self.pieces_of(&Selection::from([Item::Bond(bond)]));
        if let Some((piece, _)) = pieces.into_iter().next()
            && turn.abs() > 1e-9
        {
            self.rotate(&piece, a.lerp(z, 0.5), turn);
        }
    }
}

impl BondStereo {
    /// Wedges change sides in a mirror.
    pub(crate) fn mirrored(self) -> BondStereo {
        match self {
            BondStereo::Up => BondStereo::Down,
            BondStereo::Down => BondStereo::Up,
            other => other,
        }
    }
}
