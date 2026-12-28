//! Changes to the monomers of chains: other amino acids, rings, and hydrogen
//! bonds between strands.

use std::collections::BTreeSet;

use egui::{Button, Ui};
use ketcher_core::edit::Selection;
use ketcher_core::ket;
use ketcher_core::model::Id;
use ketcher_core::scene::Item;
use ketcher_core::strands::Node;
use ketcher_indigo::Action;

use crate::app::Ketcher;
use crate::create::CreateForm;
use crate::dialogs::{Agreed, Dialog};
use crate::macromolecules::Rna;
use crate::worker::{Output, Purpose};

#[derive(Debug, Clone, PartialEq)]
pub enum ChainChange {
    /// Replace amino acids by those of one type of modification.
    Modify {
        ids: BTreeSet<Id>,
        how: String,
    },
    /// Put something of the library, by its key, in the place of letters.
    Replace {
        letters: Vec<Node>,
        key: String,
        in_sync: bool,
    },
    AddHydrogenBonds(Vec<[Id; 2]>),
    RemoveHydrogenBonds(Vec<Id>),
    /// What the RNA builder has for the letters of a sequence.
    Rebuild {
        letters: Vec<Node>,
        parts: [Option<String>; 3],
        in_sync: bool,
    },
}

fn monomers(chosen: &Selection) -> BTreeSet<Id> {
    chosen.iter().filter_map(|i| if let Item::Monomer(m) = i { Some(*m) } else { None }).collect()
}

impl Ketcher {
    /// What the menu of the canvas has for monomers.
    pub(crate) fn chain_menu(&mut self, ui: &mut Ui, chosen: &Selection) {
        let ids = monomers(chosen);
        if ids.is_empty() {
            return;
        }
        if self.is_sequence() {
            let pairs = self.editor.doc.unpaired(&ids);
            let add = Button::new("Establish Hydrogen Bonds");
            if ui.add_enabled(!pairs.is_empty(), add).clicked() {
                self.change_chains(&ChainChange::AddHydrogenBonds(pairs));
            }
            let bonds = self.editor.doc.hydrogen_bonds(&ids);
            let remove = Button::new("Remove Hydrogen Bonds");
            if ui.add_enabled(!bonds.is_empty(), remove).clicked() {
                let apart = self.editor.doc.come_apart(&bonds);
                let text = "Deleting all hydrogen bonds will cause the separation of two chains. \
                            Do you wish to proceed?";
                let ask = apart.then_some(("Deletion of all Hydrogen Bonds", text));
                self.change_or_ask(ask, ChainChange::RemoveHydrogenBonds(bonds));
            }
        }
        if self.is_sequence() {
            let letters = self.editor.doc.letters_of(&ids);
            let modify = Button::new("Modify in RNA Builder...");
            if letters.nodes.iter().any(Node::is_nucleic)
                && ui.add_enabled(letters.is_only_nucleic, modify).clicked()
            {
                self.modify_letters(letters.nodes);
            }
        }
        let types = self.editor.doc.modifications(&ids, &self.library);
        if !types.is_empty() {
            ui.menu_button("Modify Amino Acids", |ui| {
                for how in types {
                    let r = ui.button(&how);
                    if r.hovered() {
                        let changed = self.editor.doc.modified(&ids, &how, &self.library);
                        self.lit = changed.into_iter().map(Item::Monomer).collect();
                    }
                    if r.clicked() {
                        let cuts = self.editor.doc.modifying_cuts(&ids, &how, &self.library);
                        let text = "Some side chain connections will be deleted during \
                                    replacement. Do you want to proceed?";
                        let ask = cuts.then_some(("Modify Amino Acids", text));
                        self.change_or_ask(ask, ChainChange::Modify { ids: ids.clone(), how });
                    }
                }
            });
        }
        if self.panel.layout == 0 {
            let ring = Button::new("Arrange as a Ring");
            if ui.add_enabled(self.can_arrange_ring(), ring).clicked() {
                self.arrange_ring();
            }
        }
    }

    /// Changing single monomers, and in molecules mode drawing them out.
    pub(crate) fn monomer_menu(&mut self, ui: &mut Ui, chosen: &Selection) {
        let ids = monomers(chosen);
        if self.is_macro
            && self.editor.doc.can_merge_monomers(chosen)
            && ui.button("Create Monomer...").clicked()
        {
            self.dialog = CreateForm::of_several(&self.editor.doc, chosen)
                .map(|form| Dialog::Create(Box::new(form)));
            if self.dialog.is_none() {
                let text = "The selected structure cannot be used to create a monomer.";
                self.say("Create Monomer", text);
            }
            return;
        }
        let Some(first) = ids.first().copied() else { return };
        let doc = &self.editor.doc;
        if !self.is_macro {
            let many = if ids.len() > 1 { "s" } else { "" };
            let able: Vec<Id> =
                ids.iter().copied().filter(|id| doc.monomer_atoms(*id).is_some()).collect();
            let open = ids.iter().filter(|id| doc.is_expanded(**id)).count();
            let mut change = None;
            if open < ids.len() {
                let button = Button::new(format!("Expand monomer{many}"));
                if ui.add_enabled(!able.is_empty(), button).clicked() {
                    change = Some(true);
                }
            }
            if open > 0 && ui.button(format!("Collapse monomer{many}")).clicked() {
                change = Some(false);
            }
            if let Some(open) = change {
                self.editor.edit(|s| able.iter().for_each(|id| s.unfold(*id, open)));
            }
            let button = Button::new("Remove Grouping");
            if ui.add_enabled(self.editor.doc.can_edit_monomer(first), button).clicked() {
                self.editor.edit(|s| able.iter().for_each(|id| s.ungroup_monomer(*id)));
                self.editor.selection.clear();
                return;
            }
        }
        let doc = &self.editor.doc;
        let same = doc.same_monomers(first);
        let is_one_kind = ids.is_subset(&same) && doc.can_edit_monomer(first);
        let only = !chosen.iter().any(|i| matches!(i, Item::Atom(_)));
        let button = Button::new("Edit Monomer...");
        if ui.add_enabled(is_one_kind && only && ids.len() == 1, button).clicked() {
            return self.edit_monomers(first, ids);
        }
        let all = if ids.len() > 1 { ids } else { same };
        let code = doc.monomers.get(first).map_or("", |m| m.alias.as_str());
        let button = Button::new(format!("Edit All {code} ({})...", all.len()));
        let r = ui.add_enabled(is_one_kind && only, button);
        if r.clicked() {
            let text = format!("You are going to edit {} monomers. Are you sure?", all.len());
            let change = Agreed::EditMonomers(first, all);
            self.dialog = Some(Dialog::Confirm { title: "Editing monomers".into(), text, change });
        } else if r.hovered() && is_one_kind && only {
            self.lit = all.into_iter().map(Item::Monomer).collect();
        }
    }

    pub(crate) fn edit_monomers(&mut self, first: Id, ids: BTreeSet<Id>) {
        self.dialog = CreateForm::of_instances(&self.editor.doc, first, ids)
            .map(|form| Dialog::Create(Box::new(form)));
        if self.dialog.is_none() {
            self.say("Edit Monomer", "This monomer cannot be opened to be changed.");
        }
    }

    pub(crate) fn change_or_ask(&mut self, ask: Option<(&str, &str)>, change: ChainChange) {
        match ask {
            Some((title, text)) => {
                let (title, text) = (title.into(), text.into());
                let change = Agreed::Chains(change);
                self.dialog = Some(Dialog::Confirm { title, text, change });
            }
            None => self.change_chains(&change),
        }
    }

    pub(crate) fn change_chains(&mut self, change: &ChainChange) {
        let library = self.library.clone();
        let rows = self.is_snake().then(|| self.per_row());
        self.editor.edit(|s| {
            match change {
                ChainChange::Modify { ids, how } => s.modify_amino_acids(ids, how, &library),
                ChainChange::Rebuild { letters, parts, in_sync } => {
                    s.rebuild(letters, parts, *in_sync, &library);
                }
                ChainChange::Replace { letters, key, in_sync } => {
                    if let Some(entry) = library.entry(key) {
                        s.replace_letters(letters, entry, *in_sync, &library);
                    }
                }
                ChainChange::AddHydrogenBonds(pairs) => {
                    for [a, b] in pairs {
                        s.add_link((*a, ""), (*b, ""), true);
                    }
                }
                ChainChange::RemoveHydrogenBonds(bonds) => {
                    bonds.iter().for_each(|b| drop(s.links.remove(*b)));
                }
            }
            if let Some(n) = rows {
                s.arrange_in_rows(n);
            }
        });
        if matches!(change, ChainChange::Rebuild { .. }) {
            self.panel.rna = Rna::default();
        }
    }

    /// A ring has to be selected, and nothing but monomers.
    pub(crate) fn can_arrange_ring(&self) -> bool {
        let chosen = &self.editor.selection;
        self.is_macro
            && self.panel.layout == 0
            && self.pending.is_none()
            && chosen.iter().all(|i| matches!(i, Item::Monomer(_) | Item::Link(_)))
            && self.editor.doc.has_ring(&monomers(chosen))
    }

    /// Have Indigo lay everything out, with rings round.
    pub(crate) fn arrange_ring(&mut self) {
        if !self.can_arrange_ring() {
            return;
        }
        self.editor.cancel();
        let (ket, mut set) = (ket::write(&self.editor.doc), self.settings.engine());
        set.iter_mut().filter(|s| s.0 == "smart-layout").for_each(|s| s.1 = "false".into());
        let purpose = Purpose::Replace { rescale: false };
        let work = move |e: &ketcher_indigo::Engine| {
            e.transform(&ket, &Action::Layout, &set).map(Output::Text)
        };
        self.pending = Some((self.worker.run(purpose, work), self.editor.revision));
    }
}
