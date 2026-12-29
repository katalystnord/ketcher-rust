//! The menu of a right click on the canvas.

use egui::{Sense, Stroke, Ui, vec2};
use ketcher_core::arrange::Arrange;
use ketcher_core::create::Draft;
use ketcher_core::edit::Selection;
use ketcher_core::editor::{Request, Tool};
use ketcher_core::model::{Id, SGroup, SGroupKind};
use ketcher_core::scene::{Color, Item};

use super::Ketcher;
use crate::canvas;
use crate::dialogs::{self, Dialog};

/// Ketcher's colors.
const HIGHLIGHTS: [(&str, Color); 8] = [
    ("Red", [0xf6, 0x4d, 0x3c]),
    ("Orange", [0xff, 0x9a, 0x25]),
    ("Yellow", [0xff, 0xea, 0x4e]),
    ("Green", [0x8b, 0xc1, 0x52]),
    ("Blue", [0x00, 0xbb, 0xd3]),
    ("Purple", [0xee, 0x82, 0xee]),
    ("Pink", [0xff, 0x69, 0xb4]),
    ("Magenta", [0xff, 0x00, 0xff]),
];

impl Ketcher {
    pub(super) fn context_menu(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let mut ask: Option<Request> = None;
        // On something selected the menu is for the whole selection.
        let item = self.context;
        let part_of_selection = item.is_some_and(|i| self.editor.selection.contains(&i));
        let chosen: Selection = if part_of_selection {
            self.editor.selection.clone()
        } else {
            item.into_iter().collect()
        };
        // The menu of an attachment group that is not selected is about it alone.
        if let (Some(Item::AttachmentGroup(g)), false) = (item, part_of_selection) {
            if ui.button("Remove Attachment Group").clicked() {
                self.editor.edit(|s| s.remove_attachment_group(g));
                self.editor.selection.clear();
            }
            return;
        }
        let atoms: Vec<Id> = chosen
            .iter()
            .filter_map(|i| if let Item::Atom(a) = i { Some(*a) } else { None })
            .collect();
        let bonds: Vec<Id> = chosen
            .iter()
            .filter_map(|i| if let Item::Bond(b) = i { Some(*b) } else { None })
            .collect();
        if part_of_selection && !self.is_macro {
            let pieces = self.editor.doc.pieces_of(&chosen).len();
            if pieces > 1 {
                ui.menu_button("Align", |ui| {
                    for (how, name) in Arrange::ALL {
                        let button = egui::Button::new(name);
                        if ui.add_enabled(pieces >= how.least(), button).clicked() {
                            self.editor.arrange(how);
                        }
                    }
                });
            }
        }
        if !atoms.is_empty() && ui.button("Edit Atom...").clicked() {
            ask = Some(Request::Atoms(atoms.clone()));
        }
        if !bonds.is_empty() && ui.button("Edit Bond...").clicked() {
            ask = Some(Request::Bonds(bonds.clone()));
        }
        // Haptic bonds of two atoms can become others, those of groups cannot.
        let is_free = |i: &&Item| match i {
            Item::Bond(_) => true,
            Item::Haptic(h) => self.editor.doc.haptics.get(*h).is_some_and(|h| h.group().is_none()),
            _ => false,
        };
        let typed: Selection = chosen.iter().filter(is_free).copied().collect();
        if !typed.is_empty() {
            ui.menu_button("Bond Type", |ui| {
                for (name, kind, stereo) in dialogs::BONDS {
                    if ui.button(name).clicked() {
                        let before = std::mem::replace(&mut self.editor.selection, typed.clone());
                        self.editor.choose(Tool::Bond { kind, stereo });
                        self.editor.selection = before;
                    }
                }
            });
        }
        if let Some(first) = atoms.first().and_then(|a| self.editor.doc.atoms.get(*a)).cloned() {
            let has_custom = |id: &Id| {
                self.editor.doc.atoms.get(*id).is_some_and(|a| a.query.custom_query.is_some())
            };
            let can = !atoms.iter().any(has_custom);
            let change = ui.add_enabled_ui(can, |ui| {
                ui.menu_button("Query Properties", |ui| dialogs::query_menu(ui, &first)).inner
            });
            if let Some(Some(change)) = change.inner {
                self.editor.edit(|s| {
                    for id in &atoms {
                        if let Some(a) = s.atoms.get_mut(*id) {
                            change(a);
                        }
                    }
                });
            }
        }
        let directed = |id: &Id| self.editor.doc.bonds.get(*id).is_some_and(|b| b.has_direction());
        if bonds.iter().any(directed) && ui.button("Change Direction").clicked() {
            self.editor.edit(|s| bonds.iter().for_each(|b| s.turn_bond(*b)));
        }
        if let ([bond], false) = (&bonds[..], self.is_macro) {
            ui.menu_button("Turn Molecule", |ui| {
                for (name, upright) in [("Bond Level", false), ("Bond Upright", true)] {
                    if ui.button(name).clicked() {
                        self.editor.edit(|s| s.straighten(*bond, upright));
                    }
                }
            });
        }
        if !(atoms.is_empty() && bonds.is_empty()) {
            ui.menu_button("Highlight", |ui| self.highlight_menu(ui, &chosen));
        }
        if let [a] = atoms[..] {
            if ui.button("Attachment Points...").clicked() {
                ask = Some(Request::AttachmentPoints(a));
            }
            if ui.button("R-Group Fragment...").clicked() {
                ask = Some(Request::RGroupFragment(a));
            }
        }
        if let Some(g) = self.editor.doc.group_of_selection(&chosen) {
            if ui.button("Remove Attachment Group").clicked() {
                self.editor.edit(|s| s.remove_attachment_group(g));
                self.editor.selection.clear();
            }
        } else if atoms.len() > 1 || !atoms.is_empty() && !bonds.is_empty() {
            let can = self.editor.doc.can_group(&chosen);
            let create = ui.add_enabled(can, egui::Button::new("Create Attachment Group"));
            if create.clicked() {
                let atoms = atoms.iter().copied().collect();
                self.editor.edit(|s| s.add_attachment_group(&atoms));
                self.editor.selection.clear();
            }
            create.on_disabled_hover_text(
                "Selection must contain only continuous atoms without extra elements or bonds",
            );
        }
        let some = self.editor.doc.atoms_of(&chosen);
        if !some.is_empty() && !matches!(item, Some(Item::SGroup(_) | Item::SGroupData(_))) {
            // As in Ketcher, a bond alone gets a group if it has none yet.
            let is_bond = atoms.is_empty() && bonds.len() == 1;
            let in_group = || {
                self.editor.doc.sgroups.values().any(|g| some.iter().all(|a| g.atoms.contains(a)))
            };
            let name = if is_bond { "Attach S-Group..." } else { "Create S-Group..." };
            if !(is_bond && in_group()) && ui.button(name).clicked() {
                ask = Some(Request::SGroup { id: None, atoms: some, shape: None });
            }
            if part_of_selection && chosen.len() > 1 && !self.is_macro {
                let can = Draft::is_possible(&self.editor.doc, &self.editor.selection);
                let create = egui::Button::new("Create Monomer...");
                if ui.add_enabled(can, create).clicked() {
                    self.run(&ctx, "create-monomer");
                }
            }
            let stereo = self.editor.doc.atoms.iter();
            let stereo = stereo.filter(|(id, a)| atoms.contains(id) && a.stereo_label.is_some());
            if stereo.count() > 0 && ui.button("Enhanced Stereochemistry...").clicked() {
                self.editor.selection = chosen.clone();
                self.run(&ctx, "enhanced-stereo");
            }
        }
        if let Some(Item::SGroup(g) | Item::SGroupData(g)) = item {
            self.group_menu(ui, g, &mut ask);
        }
        match item {
            Some(Item::RGroup(n)) if ui.button("R-Group Logic...").clicked() => {
                ask = Some(Request::RGroupLogic(n));
            }
            Some(Item::Text(t)) if ui.button("Edit Text...").clicked() => {
                ask = Some(Request::Text { id: Some(t), at: self.pointer.at });
            }
            Some(Item::Multitail(m)) if ui.button("Add New Tail").clicked() => {
                let added = self
                    .editor
                    .edit(|s| s.multitail_arrows.get_mut(m).is_some_and(|m| m.add_tail()));
                if !added {
                    self.say("Multi-Tailed Arrow", "There is no room for another tail.");
                }
            }
            _ => {}
        }
        if let Some(Item::Multitail(m)) = item
            && let Some(arrow) = self.editor.doc.multitail_arrows.get(m)
            && let Some(tail) = arrow.tail_at(self.context_at)
            && ui.button("Remove Tail").clicked()
        {
            self.editor.edit(|s| {
                if let Some(m) = s.multitail_arrows.get_mut(m) {
                    m.tails.remove(tail);
                }
            });
        }
        if let Some(Item::Link(link)) = item
            && self.is_macro
        {
            let window = Dialog::rejoin(&self.editor.doc, link);
            let edit = egui::Button::new("Edit Attachment Points...");
            if ui.add_enabled(window.is_some(), edit).clicked() {
                self.dialog = window;
            }
        }
        self.monomer_menu(ui, &chosen);
        if self.is_macro {
            self.chain_menu(ui, &chosen);
        }
        if self.is_macro && self.can_antisense() {
            if ui.button("Create Antisense RNA Strand").clicked() {
                self.create_antisense(false);
            }
            if ui.button("Create Antisense DNA Strand").clicked() {
                self.create_antisense(true);
            }
        }
        if !chosen.is_empty() {
            if ui.button("Delete").clicked() && self.editor.may_delete(&chosen) {
                self.editor.edit(|s| s.delete(&chosen));
            }
        } else {
            for (id, name) in
                [("paste", "Paste"), ("select-all", "Select All"), ("copy-image", "Copy Image")]
            {
                if ui.button(name).clicked() {
                    self.run(&ctx, id);
                }
            }
            if ui.button("Show Everything").clicked() {
                self.center_soon = true;
            }
        }
        if let Some(request) = ask {
            self.dialog = Dialog::from_request(self, request);
        }
    }

    fn highlight_menu(&mut self, ui: &mut Ui, chosen: &Selection) {
        let mut picked = None;
        for row in HIGHLIGHTS.chunks(4) {
            ui.horizontal(|ui| {
                for (name, color) in row {
                    let (r, square) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                    square.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, *name)
                    });
                    ui.painter().rect_filled(r, 4.0, canvas::color(*color));
                    if square.hovered() {
                        let line = Stroke::new(3.0, canvas::color(HIGHLIGHTS[4].1));
                        ui.painter().rect_stroke(r, 4.0, line, egui::StrokeKind::Outside);
                    }
                    if square.on_hover_text(*name).clicked() {
                        picked = Some(Some(*color));
                    }
                }
            });
        }
        ui.separator();
        if ui.button("No Highlight").clicked() {
            picked = Some(None);
        }
        if let Some(color) = picked {
            self.editor.edit(|s| s.highlight(chosen, color));
            ui.close();
        }
    }

    fn group_menu(&mut self, ui: &mut Ui, id: Id, ask: &mut Option<Request>) {
        let Some(g) = self.editor.doc.sgroups.get(id) else { return };
        let (contracted, sup) = (SGroup::is_contracted(g), g.kind == SGroupKind::Superatom);
        let atoms = g.atoms.iter().copied().collect();
        if sup {
            let name = if contracted { "Expand Abbreviation" } else { "Contract Abbreviation" };
            if ui.button(name).clicked() {
                self.editor.edit(|s| s.set_expanded(id, contracted));
            }
        } else if ui.button("Edit S-Group...").clicked() {
            *ask = Some(Request::SGroup { id: Some(id), atoms, shape: None });
        }
        if self.editor.doc.can_unroll(id) && ui.button("Write Out Units...").clicked() {
            self.dialog = Dialog::unroll(&self.editor.doc, id);
        }
        let name = if sup { "Remove Abbreviation" } else { "Remove S-Group" };
        if ui.button(name).clicked() {
            self.editor.edit(|s| s.sgroups.remove(id));
        }
    }
}
