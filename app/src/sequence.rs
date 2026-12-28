//! The sequence layout: the caret, typing, and strands that pair.

use std::collections::BTreeSet;

use egui::{Color32, Key, Modifiers, Pos2, Stroke, Ui};
use ketcher_core::edit::Selection;
use ketcher_core::geom::v2;
use ketcher_core::model::Id;
use ketcher_core::monomers::Kinds;
use ketcher_core::scene::{Item, Letter, Slot, layout};
use ketcher_core::strands::{Node, Typing};

use crate::app::Ketcher;
use crate::theme;

/// What the sequence layout keeps between frames.
pub struct Sequencing {
    /// Where the next letter goes: before this place.
    pub caret: usize,
    /// The letters typed are RNA, DNA or amino acids.
    pub how: Typing,
    /// What happens to one strand happens to the other.
    pub in_sync: bool,
    /// The next letter starts a chain of its own.
    new_chain: bool,
    /// The layout, and the state of the document it was made for.
    shown: u64,
    letters: Vec<Letter>,
    slots: Vec<Slot>,
}

impl Default for Sequencing {
    fn default() -> Sequencing {
        Sequencing {
            caret: 0,
            how: Typing::Rna,
            in_sync: true,
            new_chain: false,
            shown: u64::MAX,
            letters: Vec::new(),
            slots: Vec::new(),
        }
    }
}

pub const TYPINGS: [Typing; 3] = [Typing::Rna, Typing::Dna, Typing::Peptide];

impl Ketcher {
    pub fn is_sequence(&self) -> bool {
        self.is_macro && self.panel.layout == 2
    }

    /// Bring the places of the letters up to date.
    /// How high each row of letters is, for tests.
    pub fn letter_rows(&self) -> BTreeSet<i64> {
        self.sequencing.letters.iter().map(|l| l.at.y as i64).collect()
    }

    /// Rows have another length now.
    pub(crate) fn lay_out_letters_again(&mut self) {
        self.sequencing.shown = self.editor.revision.wrapping_sub(1);
        self.layout_now();
    }

    fn layout_now(&mut self) {
        if self.sequencing.shown == self.editor.revision {
            return;
        }
        let kinds = Kinds::of(&self.editor.doc);
        let (letters, slots) = layout(&self.editor.doc.blocks(&kinds), self.panel.rows[1]);
        self.sequencing.shown = self.editor.revision;
        self.sequencing.letters = letters;
        self.sequencing.slots = slots;
        self.sequencing.caret = self.sequencing.caret.min(self.sequencing.slots.len());
    }

    /// The letters of the sense strand of a block, in order.
    fn sense_of(&self, block: usize) -> Vec<&Letter> {
        let all = self.sequencing.letters.iter();
        all.filter(|l| l.block == block && l.row == 0).collect()
    }

    /// What a new letter at the caret would go between.
    fn around(&self) -> (Option<Node>, Option<Node>) {
        if self.sequencing.new_chain {
            return (None, None);
        }
        let Some(slot) = self.sequencing.slots.get(self.sequencing.caret) else {
            return (None, None);
        };
        let sense = self.sense_of(slot.block);
        let column = slot.column.unwrap_or(usize::MAX);
        let before = sense.iter().rfind(|l| l.index < column);
        let after = sense.iter().find(|l| l.index == column);
        (before.map(|l| l.node.clone()), after.map(|l| l.node.clone()))
    }

    /// The letters of the lower strand to the left and right of the caret.
    fn under(&self) -> [Option<Node>; 2] {
        let slot = self.sequencing.slots.get(self.sequencing.caret);
        let Some(slot) = slot.filter(|_| self.sequencing.in_sync && !self.sequencing.new_chain)
        else {
            return [None, None];
        };
        let end = self.sense_of(slot.block).last().map_or(0, |l| l.index + 1);
        let column = slot.column.unwrap_or(end);
        let at = |index: Option<usize>| {
            let mut all = self.sequencing.letters.iter().filter(|l| l.block == slot.block);
            all.find(|l| l.row == 1 && Some(l.index) == index).map(|l| l.node.clone())
        };
        [at(column.checked_sub(1)), at(Some(column))]
    }

    /// The letter the caret stands before, or the one before it.
    fn letter_at(&self, back: bool) -> Option<Node> {
        let (before, after) = self.around();
        if back { before } else { after }
    }

    fn type_letter(&mut self, c: char) {
        let (before, after) = self.around();
        let [left, right] = self.under();
        let (how, library) = (self.sequencing.how, self.library.clone());
        let before = [before.as_ref(), left.as_ref()];
        let after = [after.as_ref(), right.as_ref()];
        let done = self.editor.edit(|s| s.insert_in_sync(c, before, after, how, &library));
        match done {
            Ok((_, node)) => {
                self.sequencing.new_chain = false;
                self.layout_now();
                self.caret_after(node.first);
            }
            Err(why) => {
                self.editor.undo();
                self.say_sequence(why);
            }
        }
    }

    fn say_sequence(&mut self, why: &str) {
        self.dialog = Some(crate::dialogs::Dialog::message("Sequence", why.to_string()));
    }

    fn remove_letter(&mut self, back: bool) {
        let Some(node) = self.letter_at(back) else { return };
        let [left, right] = self.under();
        let under = if back { left } else { right };
        let under = under.into_iter().flat_map(|n| n.monomers);
        let ids: BTreeSet<Id> = node.monomers.into_iter().chain(under).collect();
        let library = self.library.clone();
        self.editor.edit(|s| s.cut_out(&ids, &library));
        self.arrange();
        self.layout_now();
        if back {
            self.step_caret(-1);
        }
    }

    /// Put the caret just past the letter that begins with this monomer.
    fn caret_after(&mut self, first: Id) {
        let Some(l) = self.sequencing.letters.iter().find(|l| l.node.first == first) else {
            return;
        };
        let (block, column) = (l.block, l.index + 1);
        let slots = self.sequencing.slots.iter().enumerate();
        let mut found = slots.filter(|(_, s)| s.block == block);
        let at = found
            .clone()
            .find(|(_, s)| s.column == Some(column))
            .or_else(|| found.find(|(_, s)| s.column.is_none()));
        if let Some((i, _)) = at {
            self.sequencing.caret = i;
        }
    }

    fn step_caret(&mut self, by: i64) {
        let last = self.sequencing.slots.len().saturating_sub(1);
        let at = self.sequencing.caret as i64 + by;
        self.sequencing.caret = at.clamp(0, last as i64) as usize;
    }

    /// Up and down go to the row above or below, keeping the column.
    fn caret_row(&mut self, down: bool) {
        let slots = &self.sequencing.slots;
        let Some(now) = slots.get(self.sequencing.caret).copied() else { return };
        let rows: Vec<f64> = {
            let mut all: Vec<f64> = slots.iter().map(|s| s.at.y).collect();
            all.dedup();
            all
        };
        let here = rows.iter().position(|y| *y == now.at.y).unwrap_or(0);
        let next = if down { here + 1 } else { here.wrapping_sub(1) };
        let Some(y) = rows.get(next) else { return };
        let same = slots.iter().enumerate().filter(|(_, s)| s.at.y == *y);
        let near =
            same.min_by(|a, b| (a.1.at.x - now.at.x).abs().total_cmp(&(b.1.at.x - now.at.x).abs()));
        if let Some((i, _)) = near {
            self.sequencing.caret = i;
        }
    }

    /// Keys that belong to the sequence layout. Returns whether it took them.
    pub fn sequence_keys(&mut self, ctx: &egui::Context) -> bool {
        if self.dialog.is_some() || self.panel.rna.editing || ctx.egui_wants_keyboard_input() {
            return false;
        }
        self.layout_now();
        let plain = Modifiers::NONE;
        let mut used = false;
        for (key, by) in [(Key::ArrowLeft, -1), (Key::ArrowRight, 1)] {
            if ctx.input_mut(|i| i.consume_key(plain, key)) {
                self.step_caret(by);
                self.editor.selection.clear();
                used = true;
            }
        }
        for (key, down) in [(Key::ArrowUp, false), (Key::ArrowDown, true)] {
            if ctx.input_mut(|i| i.consume_key(plain, key)) {
                self.caret_row(down);
                self.editor.selection.clear();
                used = true;
            }
        }
        for (key, back) in [(Key::Backspace, true), (Key::Delete, false)] {
            if ctx.input_mut(|i| i.consume_key(plain, key)) {
                if self.editor.selection.is_empty() {
                    self.remove_letter(back);
                } else {
                    self.delete_selected_letters();
                }
                used = true;
            }
        }
        if ctx.input_mut(|i| i.consume_key(plain, Key::Enter)) {
            self.sequencing.new_chain = true;
            self.sequencing.caret = self.sequencing.slots.len().saturating_sub(1);
            self.editor.selection.clear();
            used = true;
        }
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            if let egui::Event::Text(t) = e
                && let Some(c) = t.chars().next()
                && t.chars().count() == 1
                && c.is_ascii_alphabetic()
            {
                self.type_letter(c);
                used = true;
            }
        }
        used
    }

    pub fn delete_selected_letters(&mut self) {
        let chosen = self.editor.selection.clone();
        let ids: BTreeSet<Id> = chosen
            .iter()
            .filter_map(|i| if let Item::Monomer(m) = i { Some(*m) } else { None })
            .collect();
        if ids.is_empty() {
            return self.editor.delete_selection();
        }
        let library = self.library.clone();
        self.editor.edit(|s| s.cut_out(&ids, &library));
        self.arrange();
    }

    /// A click puts the caret where it landed.
    pub fn caret_to(&mut self, at: Pos2) {
        self.layout_now();
        let scale = self.editor.options.scale / 40.0;
        // Where the click is in the scene, in pixels.
        let doc = self.view().back(at);
        let slots = &self.sequencing.slots;
        let near = slots.iter().enumerate().min_by(|a, b| {
            let of = |s: &Slot| {
                let c = s.at * scale + v2(6.0, -6.0) * scale;
                (c.x - doc.x).hypot((c.y - doc.y) * 2.0)
            };
            of(a.1).total_cmp(&of(b.1))
        });
        if let Some((i, slot)) = near {
            let right = doc.x > (slot.at.x + 6.0) * scale;
            self.sequencing.caret = if right { i + 1 } else { i }.min(slots.len() - 1);
            self.sequencing.new_chain = false;
        }
    }

    /// The caret, and the boxes behind what is selected.
    pub fn paint_sequence(&mut self, ui: &Ui, painter: &egui::Painter, lit: &Selection) {
        self.layout_now();
        let view = self.view();
        let scale = self.editor.options.scale as f32 / 40.0;
        let at = |p: ketcher_core::geom::Vec2| view.pos(p * f64::from(scale));
        for l in &self.sequencing.letters {
            let on = self.editor.selection.contains(&Item::Monomer(l.node.first));
            let first = Item::Monomer(l.node.first);
            let over = self.editor.hover == Some(first) || lit.contains(&first);
            if !on && !over {
                continue;
            }
            let box_of =
                egui::Rect::from_min_max(at(l.at + v2(-4.0, -16.0)), at(l.at + v2(16.0, 4.0)));
            let fill = if on { crate::canvas::SELECTED } else { crate::canvas::HOVERED };
            painter.rect_filled(box_of, 2.0, fill);
            // The letter itself is drawn over this by the scene.
        }
        if let Some(slot) = self.sequencing.slots.get(self.sequencing.caret) {
            let top = at(slot.at + v2(-5.0, -17.0));
            let low = at(slot.at + v2(-5.0, 4.0));
            let blink = ui.input(|i| i.time).rem_euclid(1.1) < 0.65;
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
            if blink {
                painter.line_segment([top, low], Stroke::new(1.5, Color32::from_gray(0x33)));
            }
        }
    }

    /// Buttons for what typing puts on the canvas.
    pub fn typing_buttons(&mut self, ui: &mut Ui) {
        for how in TYPINGS {
            let on = self.sequencing.how == how;
            if theme::button(ui, how.name(), on, true).clicked() {
                self.sequencing.how = how;
            }
        }
        self.layout_now();
        if self.sequencing.letters.iter().any(|l| l.row == 1) {
            let on = self.sequencing.in_sync;
            let r = theme::button(ui, "Sync", on, true);
            if r.on_hover_text("Edit both strands together").clicked() {
                self.sequencing.in_sync = !on;
            }
        }
    }

    /// Make the strand that pairs with what is selected.
    pub fn create_antisense(&mut self, is_dna: bool) {
        let chosen: BTreeSet<Id> = self
            .editor
            .selection
            .iter()
            .filter_map(|i| if let Item::Monomer(m) = i { Some(*m) } else { None })
            .collect();
        let library = self.library.clone();
        let trouble = self.editor.edit(|s| s.add_antisense(&chosen, is_dna, &library).1);
        self.arrange();
        if let Some(why) = trouble {
            self.dialog = Some(crate::dialogs::Dialog::message("Antisense", why));
        }
    }

    /// Whether an antisense strand can be made for what is selected.
    pub fn can_antisense(&self) -> bool {
        let chosen: BTreeSet<Id> = self
            .editor
            .selection
            .iter()
            .filter_map(|i| if let Item::Monomer(m) = i { Some(*m) } else { None })
            .collect();
        self.editor.doc.has_sense(&chosen)
    }
}
