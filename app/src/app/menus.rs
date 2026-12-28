//! The menu of a right click on the canvas.

use egui::Ui;
use ketcher_core::edit::Selection;
use ketcher_core::editor::{Request, Tool};
use ketcher_core::model::{Id, SGroup, SGroupKind};
use ketcher_core::scene::Item;

use super::Ketcher;
use crate::dialogs::{self, Dialog};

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
        let atoms: Vec<Id> = chosen
            .iter()
            .filter_map(|i| if let Item::Atom(a) = i { Some(*a) } else { None })
            .collect();
        let bonds: Vec<Id> = chosen
            .iter()
            .filter_map(|i| if let Item::Bond(b) = i { Some(*b) } else { None })
            .collect();
        if !atoms.is_empty() && ui.button("Edit Atom...").clicked() {
            ask = Some(Request::Atoms(atoms.clone()));
        }
        if !bonds.is_empty() {
            if ui.button("Edit Bond...").clicked() {
                ask = Some(Request::Bonds(bonds.clone()));
            }
            ui.menu_button("Bond Type", |ui| {
                for (name, kind, stereo) in dialogs::BONDS {
                    if ui.button(name).clicked() {
                        let before = std::mem::replace(
                            &mut self.editor.selection,
                            bonds.iter().map(|b| Item::Bond(*b)).collect(),
                        );
                        self.editor.choose(Tool::Bond { kind, stereo });
                        self.editor.selection = before;
                    }
                }
            });
        }
        if let [a] = atoms[..] {
            if ui.button("Attachment Points...").clicked() {
                ask = Some(Request::AttachmentPoints(a));
            }
            if ui.button("R-Group Fragment...").clicked() {
                ask = Some(Request::RGroupFragment(a));
            }
        }
        let some = self.editor.doc.atoms_of(&chosen);
        if !some.is_empty() && !matches!(item, Some(Item::SGroup(_) | Item::SGroupData(_))) {
            if ui.button("Create S-Group...").clicked() {
                ask = Some(Request::SGroup { id: None, atoms: some });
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
        if self.is_macro && self.can_antisense() {
            if ui.button("Create Antisense RNA Strand").clicked() {
                self.create_antisense(false);
            }
            if ui.button("Create Antisense DNA Strand").clicked() {
                self.create_antisense(true);
            }
        }
        if !chosen.is_empty() {
            if ui.button("Delete").clicked() {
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
            *ask = Some(Request::SGroup { id: Some(id), atoms });
        }
        let name = if sup { "Remove Abbreviation" } else { "Remove S-Group" };
        if ui.button(name).clicked() {
            self.editor.edit(|s| s.sgroups.remove(id));
        }
    }
}
