//! The sequence layout: the caret, typing, and strands that pair.

use std::collections::BTreeSet;

use egui::{Color32, Key, Modifiers, Pos2, Stroke, Ui};
use ketcher_core::edit::Selection;
use ketcher_core::geom::v2;
use ketcher_core::model::Id;
use ketcher_core::monomers::{Entry, Kinds};
use ketcher_core::replace::Swap;
use ketcher_core::scene::{Item, Letter, Slot, UNDER, layout};
use ketcher_core::strands::{Node, Typing, complement};

use crate::app::Ketcher;
use crate::chains::ChainChange;
use crate::theme;

/// What the sequence layout keeps between frames.
pub struct Sequencing {
    /// Where the next letter goes: before this place.
    pub caret: usize,
    /// The letters typed are RNA, DNA or amino acids.
    pub how: Typing,
    /// What happens to one strand happens to the other.
    pub in_sync: bool,
    /// The caret is in the lower strand.
    pub below: bool,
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
            below: false,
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

    /// How high each row of letters is, for tests.
    pub fn letter_rows(&self) -> BTreeSet<i64> {
        self.sequencing.letters.iter().map(|l| l.at.y as i64).collect()
    }

    /// Rows have another length now.
    pub(crate) fn lay_out_letters_again(&mut self) {
        self.sequencing.shown = self.editor.revision.wrapping_sub(1);
        self.layout_now();
    }

    /// Bring the places of the letters up to date.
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

    /// The letters to the left and right of the caret, in a strand that is
    /// being edited.
    fn beside(&self, row: usize) -> [Option<Node>; 2] {
        let slot = self.sequencing.slots.get(self.sequencing.caret);
        let Some(slot) = slot.filter(|_| self.edits(row) && !self.sequencing.new_chain) else {
            return [None, None];
        };
        let block = || self.sequencing.letters.iter().filter(|l| l.block == slot.block);
        let end = block().map(|l| l.index + 1).max().unwrap_or(0);
        let column = slot.column.unwrap_or(end);
        let at = |index: Option<usize>| {
            block().find(|l| l.row == row && Some(l.index) == index).map(|l| l.node.clone())
        };
        if row == 1 {
            return [at(column.checked_sub(1)), at(Some(column))];
        }
        // The upper strand goes on past what only the lower one has.
        let sense = self.sense_of(slot.block);
        let before = sense.iter().rfind(|l| l.index < column);
        [before.map(|l| l.node.clone()), at(Some(column))]
    }

    /// Whether what is typed changes this strand: 0 is the upper one.
    fn edits(&self, row: usize) -> bool {
        self.sequencing.in_sync || (row == 1) == self.is_below()
    }

    /// Whether the caret is in the lower strand of two.
    fn is_below(&self) -> bool {
        let slot = self.sequencing.slots.get(self.sequencing.caret);
        self.sequencing.below && slot.is_some_and(|s| s.is_double)
    }

    fn type_letter(&mut self, c: char) {
        if !self.editor.selection.is_empty() {
            self.delete_selected_letters();
        }
        let ([a, b], [left, right]) = (self.beside(0), self.beside(1));
        let (how, library) = (self.sequencing.how, self.library.clone());
        let is_below = self.is_below();
        self.sequencing.below = is_below;
        let done = self.editor.edit(|s| {
            if is_below && !self.sequencing.in_sync {
                // The lower strand runs from right to left.
                return s.insert_letter(c, right.as_ref(), left.as_ref(), how, &library);
            }
            // What is typed is for the strand the caret is in.
            let across = complement(&c.to_ascii_uppercase().to_string(), how == Typing::Dna);
            let across = across.and_then(|l| l.chars().next());
            let is_same = !is_below || how == Typing::Peptide || c.eq_ignore_ascii_case(&'p');
            let upper = if is_same { c } else { across.unwrap_or(c) };
            let (before, after) = ([a.as_ref(), left.as_ref()], [b.as_ref(), right.as_ref()]);
            s.insert_in_sync(upper, before, after, how, &library)
        });
        // In sync it is the letter of the upper strand that comes back.
        let was_below =
            std::mem::replace(&mut self.sequencing.below, is_below && !self.sequencing.in_sync);
        self.inserted(done.map(|(_, node)| node));
        if self.sequencing.in_sync {
            self.sequencing.below = was_below;
        }
    }

    /// Put the caret past a new letter, or say why there is none.
    fn inserted(&mut self, done: Result<Node, &'static str>) {
        match done {
            Ok(node) => {
                self.sequencing.new_chain = false;
                self.layout_now();
                self.caret_beside(node.first, true);
            }
            Err(why) => {
                self.editor.undo();
                self.say_sequence(why);
            }
        }
    }

    /// Put a monomer or a preset of the library in the place of the selected
    /// letters, or at the caret.
    pub(crate) fn use_in_sequence(&mut self, entry: &Entry) {
        self.layout_now();
        let library = self.library.clone();
        let letters = self.editor.doc.letters_of(&self.selected_monomers()).nodes;
        if !letters.is_empty() {
            let in_sync = self.sequencing.in_sync;
            let key = entry.key.clone();
            let change = ChainChange::Replace { letters: letters.clone(), key, in_sync };
            match self.editor.doc.can_replace(&letters, entry, in_sync, &library) {
                Swap::Fits => self.change_chains(&change),
                Swap::Ask(text) => self.change_or_ask(Some(("Replace monomers", text)), change),
                Swap::Refuse(why) => self.say_sequence(&why),
            }
            return;
        }
        self.sequencing.below = self.is_below();
        let [before, after] = if self.is_below() {
            let [left, right] = self.beside(1);
            [right, left]
        } else {
            self.beside(0)
        };
        let done =
            self.editor.edit(|s| s.insert_entry(entry, before.as_ref(), after.as_ref(), &library));
        self.inserted(done);
    }

    fn selected_monomers(&self) -> BTreeSet<Id> {
        let chosen = self.editor.selection.iter();
        chosen.filter_map(|i| if let Item::Monomer(m) = i { Some(*m) } else { None }).collect()
    }

    /// Space breaks the strand the caret is in, and Enter whatever is being
    /// edited, with the phosphate that led on.
    fn break_here(&mut self, and_phosphate: bool) {
        let ([a, _], [_, right]) = (self.beside(0), self.beside(1));
        self.editor.edit(|s| {
            for n in [a, right].into_iter().flatten() {
                s.break_after(&n, and_phosphate);
            }
        });
        self.arrange();
        self.layout_now();
    }

    fn break_across(&mut self) {
        let doc = &self.editor.doc;
        let blocks = doc.blocks(&Kinds::of(doc));
        let Some(slot) = self.sequencing.slots.get(self.sequencing.caret) else { return };
        let Some(block) = blocks.get(slot.block) else { return };
        let at = slot.column.unwrap_or(block.columns.len());
        let (is_below, library) = (self.is_below(), self.library.clone());
        let done = self.editor.edit(|s| s.break_across(&block.columns, at, is_below, &library));
        match done {
            Ok(false) => {}
            Ok(true) => self.arrange(),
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
        let side = usize::from(!back);
        let nodes = [0, 1].map(|row| self.beside(row)[side].clone());
        let ids: BTreeSet<Id> = nodes.into_iter().flatten().flat_map(|n| n.monomers).collect();
        if ids.is_empty() {
            return;
        }
        // What stays on the other side of the caret says where it goes.
        let row = usize::from(self.is_below());
        let kept = self.beside(row)[1 - side].as_ref().map(|n| n.first);
        self.sequencing.below = row == 1;
        let library = self.library.clone();
        self.editor.edit(|s| s.cut_out(&ids, &library));
        self.arrange();
        self.layout_now();
        match kept {
            Some(first) => self.caret_beside(first, !back),
            None if back => self.step_caret(-1),
            None => {}
        }
    }

    /// Put the caret just past the letter that begins with this monomer, or
    /// just before it, seen from the strand that is being edited. The larger
    /// strand is always above, so a change can turn the two around, and then
    /// the caret goes along with its own.
    fn caret_beside(&mut self, first: Id, past: bool) {
        let row = usize::from(self.sequencing.below);
        let Some(l) = self.sequencing.letters.iter().find(|l| l.node.first == first) else {
            return;
        };
        let is_turned = l.row != row;
        self.sequencing.below = l.row == 1;
        let (block, column) = (l.block, l.index + usize::from(past != is_turned));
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

    /// Select what is in this place, on both strands, or not any more.
    fn turn_selection(&mut self, slot: usize) {
        let Some(slot) = self.sequencing.slots.get(slot) else { return };
        let here = |l: &&Letter| l.block == slot.block && Some(l.index) == slot.column;
        let letters: Vec<&Letter> = self.sequencing.letters.iter().filter(here).collect();
        let Some(upper) = letters.iter().find(|l| l.row == 0) else { return };
        let is_on = self.editor.selection.contains(&Item::Monomer(upper.node.first));
        let monomers = letters.iter().flat_map(|l| &l.node.monomers);
        let selected = self.editor.selection.iter().filter_map(|i| match i {
            Item::Monomer(m) => Some(*m),
            _ => None,
        });
        let mut ids: BTreeSet<Id> = selected.collect();
        for id in monomers {
            if is_on {
                ids.remove(id)
            } else {
                ids.insert(*id)
            };
        }
        self.editor.selection = self.editor.doc.select_monomers(&ids);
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
        // With Shift, what the caret passes is selected. These come first, as
        // the others do not mind Shift.
        for key in [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown] {
            if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, key)) {
                let from = self.sequencing.caret;
                match key {
                    Key::ArrowLeft => self.step_caret(-1),
                    Key::ArrowRight => self.step_caret(1),
                    _ => self.caret_row(key == Key::ArrowDown),
                }
                let to = self.sequencing.caret;
                (from.min(to)..from.max(to)).for_each(|slot| self.turn_selection(slot));
                used = true;
            }
        }
        for (key, by) in [(Key::ArrowLeft, -1), (Key::ArrowRight, 1)] {
            if ctx.input_mut(|i| i.consume_key(plain, key)) {
                self.step_caret(by);
                self.editor.selection.clear();
                used = true;
            }
        }
        for (key, down) in [(Key::ArrowUp, false), (Key::ArrowDown, true)] {
            if ctx.input_mut(|i| i.consume_key(plain, key)) {
                let slots = &self.sequencing.slots;
                let double = |at: usize| slots.get(at).is_some_and(|s| s.is_double);
                if double(self.sequencing.caret) && self.sequencing.below != down {
                    // To the other strand of the same row.
                    self.sequencing.below = down;
                } else {
                    self.caret_row(down);
                    self.sequencing.below = !down && self.is_double_at_caret();
                }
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
        for (key, end) in [(Key::Home, false), (Key::End, true)] {
            if ctx.input_mut(|i| i.consume_key(plain, key)) {
                self.caret_to_end_of_row(end);
                self.editor.selection.clear();
                used = true;
            }
        }
        // The space comes as a letter too, which is not one of the alphabet.
        if ctx.input_mut(|i| i.consume_key(plain, Key::Space)) {
            if !self.sequencing.in_sync || !self.is_double_at_caret() {
                self.break_here(false);
            }
            used = true;
        }
        if ctx.input_mut(|i| i.consume_key(plain, Key::Minus)) {
            self.break_across();
            used = true;
        }
        let has_both = [0, 1].iter().any(|row| self.beside(*row).iter().all(Option::is_some));
        if has_both && ctx.input_mut(|i| i.consume_key(plain, Key::Enter)) {
            self.break_here(true);
            self.editor.selection.clear();
            used = true;
        }
        if ctx.input_mut(|i| i.consume_key(plain, Key::Enter)) {
            self.sequencing.below = false;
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
        let ids = self.selected_monomers();
        if ids.is_empty() {
            return self.editor.delete_selection();
        }
        self.layout_now();
        // The caret goes where the first of them was. When a whole chain
        // goes, what is typed next is a chain of its own.
        let on = |l: &&Letter| l.node.monomers.iter().any(|m| ids.contains(m));
        let letters = &self.sequencing.letters;
        let first = letters.iter().filter(on).min_by_key(|l| (l.block, l.index)).cloned();
        let mut whole = false;
        if let Some(l) = &first {
            whole = letters.iter().filter(|m| m.block == l.block).all(|l| on(&l));
            let slots = &self.sequencing.slots;
            let at = slots.iter().position(|s| (s.block, s.column) == (l.block, Some(l.index)));
            self.sequencing.caret = at.unwrap_or(self.sequencing.caret);
        }
        let library = self.library.clone();
        self.editor.edit(|s| s.cut_out(&ids, &library));
        self.editor.selection.clear();
        self.arrange();
        self.layout_now();
        self.sequencing.new_chain = whole;
    }

    fn is_double_at_caret(&self) -> bool {
        self.sequencing.slots.get(self.sequencing.caret).is_some_and(|s| s.is_double)
    }

    fn caret_to_end_of_row(&mut self, end: bool) {
        let slots = &self.sequencing.slots;
        let Some(y) = slots.get(self.sequencing.caret).map(|s| s.at.y) else { return };
        let on_row = |s: &Slot| s.at.y == y;
        let at = if end { slots.iter().rposition(on_row) } else { slots.iter().position(on_row) };
        self.sequencing.caret = at.unwrap_or(self.sequencing.caret);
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
                let upper = (c.x - doc.x).hypot((c.y - doc.y) * 2.0);
                let lower = (c.x - doc.x).hypot((c.y + UNDER * scale - doc.y) * 2.0);
                if s.is_double { upper.min(lower) } else { upper }
            };
            of(a.1).total_cmp(&of(b.1))
        });
        if let Some((i, slot)) = near {
            let right = doc.x > (slot.at.x + 6.0) * scale;
            let middle = (slot.at.y - 6.0 + UNDER / 2.0) * scale;
            self.sequencing.below = slot.is_double && doc.y > middle;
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
            let down = if self.is_below() { UNDER } else { 0.0 };
            let top = at(slot.at + v2(-5.0, down - 17.0));
            let low = at(slot.at + v2(-5.0, down + 4.0));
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
