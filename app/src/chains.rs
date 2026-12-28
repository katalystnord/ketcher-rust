//! Changes to the monomers of chains: other amino acids, rings, and hydrogen
//! bonds between strands.

use std::collections::BTreeSet;

use egui::{Button, Ui};
use ketcher_core::edit::Selection;
use ketcher_core::ket;
use ketcher_core::model::Id;
use ketcher_core::scene::Item;
use ketcher_indigo::Action;

use crate::app::Ketcher;
use crate::dialogs::{Agreed, Dialog};
use crate::worker::{Output, Purpose};

#[derive(Debug, Clone, PartialEq)]
pub enum ChainChange {
    /// Replace amino acids by those of one type of modification.
    Modify {
        ids: BTreeSet<Id>,
        how: String,
    },
    AddHydrogenBonds(Vec<[Id; 2]>),
    RemoveHydrogenBonds(Vec<Id>),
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
        let types = self.editor.doc.modifications(&ids, &self.library);
        if !types.is_empty() {
            ui.menu_button("Modify Amino Acids", |ui| {
                for how in types {
                    if ui.button(&how).clicked() {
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

    fn change_or_ask(&mut self, ask: Option<(&str, &str)>, change: ChainChange) {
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
