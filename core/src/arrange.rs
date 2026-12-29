//! Putting molecules, arrows and texts in line, and at even distances.

use std::collections::BTreeSet;

use crate::edit::Selection;
use crate::geom::{Rect, Vec2, v2};
use crate::model::{Id, SGroup, Struct};
use crate::scene::Item;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrange {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    /// Even gaps from left to right.
    Across,
    /// Even gaps from top to bottom.
    Down,
}

impl Arrange {
    pub const ALL: [(Arrange, &str); 8] = [
        (Arrange::Left, "Align Left"),
        (Arrange::Center, "Align Centers"),
        (Arrange::Right, "Align Right"),
        (Arrange::Top, "Align Top"),
        (Arrange::Middle, "Align Middles"),
        (Arrange::Bottom, "Align Bottom"),
        (Arrange::Across, "Distribute Horizontally"),
        (Arrange::Down, "Distribute Vertically"),
    ];

    /// How many things it takes.
    pub fn least(self) -> usize {
        if matches!(self, Arrange::Across | Arrange::Down) { 3 } else { 2 }
    }
}

/// Makes one of the molecules that have any of these atoms, in the place of the first.
fn join(molecules: &mut Vec<BTreeSet<Id>>, held: &BTreeSet<Id>) {
    let Some(first) = molecules.iter().position(|m| !m.is_disjoint(held)) else { return };
    let mut joined = BTreeSet::new();
    molecules.retain(|m| {
        let is_apart = m.is_disjoint(held);
        if !is_apart {
            joined.extend(m);
        }
        is_apart
    });
    molecules.insert(first, joined);
}

impl Struct {
    /// The atoms that move together. A metal and what it is bonded to all at once
    /// do, too.
    pub(crate) fn molecules(&self) -> Vec<BTreeSet<Id>> {
        let mut molecules = self.components();
        for h in self.haptics.values() {
            join(&mut molecules, &h.atoms().collect());
        }
        molecules
    }

    /// Also what S-groups hold together, such as the brackets around a salt.
    pub(crate) fn molecules_with_groups(
        &self,
        holds: impl Fn(&SGroup) -> bool,
    ) -> Vec<BTreeSet<Id>> {
        let mut molecules = self.molecules();
        for g in self.sgroups.values().filter(|g| holds(g)) {
            join(&mut molecules, &g.atoms.iter().copied().collect());
        }
        molecules
    }

    /// What of a selection moves as one: whole molecules, and each other thing.
    pub fn pieces_of(&self, sel: &Selection) -> Vec<(Selection, Rect)> {
        let atoms = self.atoms_of(sel);
        let molecules =
            self.molecules_with_groups(|_| true).into_iter().filter(|m| !m.is_disjoint(&atoms));
        let mut pieces: Vec<Selection> = molecules.map(|m| self.selection_of(&m)).collect();
        let alone = |i: &&Item| {
            matches!(
                i,
                Item::Arrow(_)
                    | Item::Multitail(_)
                    | Item::Plus(_)
                    | Item::Shape(_)
                    | Item::Text(_)
                    | Item::Image(_)
            )
        };
        // Arrows that hold on to something go along with it.
        let held: BTreeSet<Item> = self.held().iter().map(|h| Item::Arrow(h.arrow)).collect();
        let alone = |i: &&Item| alone(i) && !held.contains(*i);
        pieces.extend(sel.iter().filter(alone).map(|i| Selection::from([*i])));
        let with_bounds = |p: Selection| self.selection_bounds(&p).map(|b| (p, b));
        pieces.into_iter().filter_map(with_bounds).collect()
    }

    pub fn arrange(&mut self, sel: &Selection, how: Arrange) {
        let mut pieces = self.pieces_of(sel);
        if pieces.len() < how.least() {
            return;
        }
        let Some(all) = pieces.iter().map(|p| p.1).reduce(Rect::union) else { return };
        // On their way, molecules pass the arrows of others.
        let before = self.clone();
        if !matches!(how, Arrange::Across | Arrange::Down) {
            for (piece, b) in &pieces {
                let d = match how {
                    Arrange::Left => v2(all.min.x - b.min.x, 0.0),
                    Arrange::Center => v2(all.center().x - b.center().x, 0.0),
                    Arrange::Right => v2(all.max.x - b.max.x, 0.0),
                    Arrange::Top => v2(0.0, all.min.y - b.min.y),
                    Arrange::Middle => v2(0.0, all.center().y - b.center().y),
                    _ => v2(0.0, all.max.y - b.max.y),
                };
                self.move_by(piece, d);
            }
            self.follow(&before);
            return;
        }
        let along = |v: Vec2| if how == Arrange::Across { v.x } else { v.y };
        let size = |b: &Rect| along(b.max) - along(b.min);
        pieces.sort_by(|a, b| along(a.1.center()).total_cmp(&along(b.1.center())));
        let free = size(&all) - pieces.iter().map(|p| size(&p.1)).sum::<f64>();
        let gap = free / (pieces.len() - 1) as f64;
        let mut at = along(all.min);
        for (piece, b) in &pieces {
            let d = at - along(b.min);
            self.move_by(piece, if how == Arrange::Across { v2(d, 0.0) } else { v2(0.0, d) });
            at += size(b) + gap;
        }
        self.follow(&before);
    }
}
