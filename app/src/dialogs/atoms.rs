//! Properties of atoms and bonds.

use egui::{Context, Ui};
use ketcher_core::elements::element;
use ketcher_core::label;
use ketcher_core::model::{
    Atom, AtomList, Bond, BondKind, BondStereo, BondTopology, Id, Inversion, Radical,
};

use super::parts::{APPLY, Answer, combo, field, grid, number, outlined, query_field, row, window};
use ketcher_core::scene::Item;

use crate::app::Ketcher;
use crate::theme;

pub struct AtomForm {
    ids: Vec<Id>,
    atom: Atom,
    /// Single, list or special.
    kind: usize,
    list: String,
    not_list: bool,
    charge: String,
    isotope: String,
    alias: String,
    custom: Option<String>,
}

/// Typing what an atom is. Names of groups that begin like this are shown.
pub(super) fn label(app: &mut Ketcher, ctx: &Context, item: Item, text: &mut String) -> bool {
    let groups = app.libraries.get(1).to_vec();
    let has_bonds = match item {
        Item::Atom(a) => !app.editor.doc.bonds_of(a).is_empty(),
        _ => true,
    };
    let typed = label::read(text, &groups, has_bonds);
    let answer = window(ctx, "Atom Label", 300.0, APPLY, typed.is_some(), |ui| {
        let edit = outlined(ui, typed.is_some(), |ui| {
            ui.add(theme::line(text).desired_width(276.0).hint_text("N, O-, 13C, OH, Ph, Boc"))
        });
        if ui.memory(|m| m.focused().is_none()) {
            edit.request_focus();
            // What is there is replaced by typing.
            let mut state = egui::TextEdit::load_state(ui.ctx(), edit.id).unwrap_or_default();
            let all = egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(text.chars().count()),
            );
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), edit.id);
        }
        let start = text.trim().to_lowercase();
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            let fits = groups.iter().filter(|g| g.name.to_lowercase().starts_with(&start));
            for g in fits.filter(|_| !start.is_empty()).take(12) {
                if ui.small_button(&g.name).clicked() {
                    chosen = Some(g.name.clone());
                }
            }
        });
        if let Some(name) = chosen {
            *text = name;
        }
        Answer::Stay
    });
    if answer == Answer::Apply
        && let Some(typed) = typed
    {
        app.editor.set_typed(item, typed);
    }
    answer == Answer::Stay
}

impl AtomForm {
    pub(super) fn new(atom: Atom, ids: Vec<Id>) -> AtomForm {
        let kind = match (&atom.atom_list, element(&atom.label)) {
            (Some(_), _) => 1,
            (None, Some(_)) => 0,
            (None, None) => 2,
        };
        AtomForm {
            ids,
            kind,
            list: atom.atom_list.as_ref().map_or(String::new(), |l| l.labels().join(",")),
            not_list: atom.atom_list.as_ref().is_some_and(|l| l.not_list),
            charge: if atom.charge == 0 { String::new() } else { format!("{:+}", atom.charge) },
            isotope: atom.isotope.map_or(String::new(), |i| i.to_string()),
            alias: atom.alias.clone().unwrap_or_default(),
            custom: atom.query.custom_query.clone(),
            atom,
        }
    }

    fn list_ids(&self) -> Option<Vec<u32>> {
        let all = self.list.split(',').map(|l| element(l.trim()).map(|e| u32::from(e.number)));
        all.collect()
    }

    fn charge(&self) -> Option<i32> {
        let t = self.charge.trim();
        let digits = t.trim_matches(['+', '-']);
        if t.is_empty() {
            return Some(0);
        }
        // One sign, before or after the number.
        if t.len() > digits.len() + 1 {
            return None;
        }
        let n: i32 = if digits.is_empty() { 1 } else { digits.parse().ok()? };
        (n <= 15).then_some(if t.contains('-') { -n } else { n })
    }

    fn isotope(&self) -> Option<Option<i32>> {
        let t = self.isotope.trim();
        if t.is_empty() {
            return Some(None);
        }
        (t.len() <= 3).then(|| t.parse::<u16>().ok()).flatten().map(|n| Some(n.into()))
    }

    fn label_is_valid(&self) -> bool {
        match self.kind {
            0 => element(&self.atom.label).is_some(),
            1 => self.list_ids().is_some(),
            _ => {
                let l = self.atom.label.trim();
                !l.is_empty() && element(l).is_none()
            }
        }
    }

    /// The atom as filled in, or `None` while something is wrong.
    fn result(&self) -> Option<Atom> {
        let mut a = self.atom.clone();
        if !self.label_is_valid() || self.alias != self.alias.trim() {
            return None;
        }
        (a.charge, a.isotope) = (self.charge()?, self.isotope()?);
        a.alias = (!self.alias.is_empty()).then(|| self.alias.clone());
        a.atom_list = None;
        if self.kind == 1 {
            a.label = "L#".into();
            a.atom_list = Some(AtomList { not_list: self.not_list, ids: self.list_ids()? });
        }
        a.query.custom_query = self.custom.clone();
        Some(a)
    }

    pub(super) fn show(&mut self, app: &mut Ketcher, ctx: &Context) -> bool {
        let valid = self.result().is_some();
        let mut fine = true;
        let answer = window(ctx, "Atom Properties", 340.0, APPLY, valid, |ui| {
            egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                ui.add_enabled_ui(self.custom.is_none(), |ui| self.fields(ui));
                fine = query_field(ui, &mut self.custom, || self.atom.label.clone());
            });
            Answer::Stay
        });
        let result = self.result().filter(|_| fine && answer == Answer::Apply);
        if let Some(new) = result {
            let ids = std::mem::take(&mut self.ids);
            app.editor.edit(|s| {
                for id in &ids {
                    if !s.label_fits_haptics(*id, &new.label) {
                        continue;
                    }
                    if let Some(a) = s.atoms.get_mut(*id) {
                        // Everything the dialog does not show stays.
                        *a = Atom {
                            pos: a.pos,
                            z: a.z,
                            aam: a.aam,
                            attachment_points: a.attachment_points,
                            stereo_label: a.stereo_label.clone(),
                            stereo_parity: a.stereo_parity,
                            cip: a.cip.clone(),
                            rgroup: a.rgroup,
                            ..new.clone()
                        };
                    }
                }
                s.update_stereo(&ids);
            });
            return false;
        }
        answer != Answer::Cancel
    }

    fn fields(&mut self, ui: &mut Ui) {
        let valid = self.label_is_valid();
        let (charge, isotope) = (self.charge().is_some(), self.isotope().is_some());
        let alias = self.alias == self.alias.trim();
        let a = &mut self.atom;
        grid(ui, "atom", |ui| {
            combo(ui, "Atom Type", &mut self.kind, &["Single", "List", "Special"]);
            match self.kind {
                1 => {
                    field(ui, "List", &mut self.list, valid);
                    row(ui, "Not list", |ui| theme::check(ui, &mut self.not_list, ""));
                }
                0 => {
                    field(ui, "Label", &mut a.label, valid);
                    let e = element(&a.label);
                    row(ui, "Number", |ui| {
                        ui.label(e.map_or(String::new(), |e| e.number.to_string()))
                    });
                }
                _ => field(ui, "Special", &mut a.label, valid),
            }
            field(ui, "Alias", &mut self.alias, alias);
            field(ui, "Charge", &mut self.charge, charge);
            field(ui, "Isotope (atomic mass)", &mut self.isotope, isotope);
            let mut valence = vec![(-1, "")];
            let names = ["0", "I", "II", "III", "IV", "V", "VI", "VII", "VIII"];
            valence.extend((0..).zip(names));
            number(ui, "Valence", &mut a.explicit_valence, &valence);
            let radicals = [
                (Radical::None, ""),
                (Radical::Doublet, "Monoradical"),
                (Radical::Singlet, "Diradical (singlet)"),
                (Radical::Triplet, "Diradical (triplet)"),
            ];
            number(ui, "Radical", &mut a.radical, &radicals);
        });
        ui.collapsing("Query specific", |ui| {
            grid(ui, "query", |ui| {
                let mut ring = vec![(0, ""), (-2, "As drawn"), (-1, "0")];
                ring.extend(counts(2, 0));
                number(ui, "Ring bond count", &mut a.ring_bond_count, &ring);
                let mut hydrogens = vec![(0, "")];
                hydrogens.extend(counts(0, 1));
                number(ui, "H count", &mut a.h_count, &hydrogens);
                let mut others = vec![(0, ""), (-2, "As drawn"), (-1, "0")];
                others.extend(counts(1, 0));
                number(ui, "Substitution count", &mut a.substitution_count, &others);
                row(ui, "Unsaturated", |ui| theme::check(ui, &mut a.unsaturated, ""));
                let choice = |ui: &mut Ui, label: &str, v: &mut Option<String>, all: [&str; 2]| {
                    let mut at = v.as_deref().and_then(|v| all.iter().position(|a| *a == v));
                    let mut i = at.map_or(0, |i| i + 1);
                    combo(ui, label, &mut i, &["", all[0], all[1]]);
                    at = i.checked_sub(1);
                    *v = at.map(|i| all[i].to_string());
                };
                let q = &mut a.query;
                choice(ui, "Aromaticity", &mut q.aromaticity, ["aromatic", "aliphatic"]);
                let mut some = vec![(None, "")];
                some.extend(counts(0, 0).map(|(n, t)| (Some(n), t)));
                number(ui, "Implicit H count", &mut a.implicit_h_count, &some);
                number(ui, "Ring membership", &mut q.ring_membership, &some);
                number(ui, "Ring size", &mut q.ring_size, &some);
                number(ui, "Connectivity", &mut q.connectivity, &some);
                choice(ui, "Chirality", &mut q.chirality, ["anticlockwise", "clockwise"]);
            });
        });
        ui.collapsing("Reaction flags", |ui| {
            grid(ui, "reaction", |ui| {
                let inversions = [
                    (Inversion::None, ""),
                    (Inversion::Inverts, "Inverts"),
                    (Inversion::Retains, "Retains"),
                ];
                number(ui, "Inversion", &mut a.inv_ret, &inversions);
                row(ui, "Exact change", |ui| theme::check(ui, &mut a.exact_change, ""));
            });
        });
    }
}

/// Numbers up to nine, with their texts.
fn counts(from: i32, shift: i32) -> impl Iterator<Item = (i32, &'static str)> {
    const COUNTS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    (from..10).map(move |n| (n + shift, COUNTS[n as usize]))
}

/// A change of one property of an atom.
pub type Change = Box<dyn Fn(&mut Atom)>;

/// The query properties as menus, which show what this atom has.
pub fn query_menu(ui: &mut Ui, a: &Atom) -> Option<Change> {
    let mut change: Option<Change> = None;
    /// One property: its values, the one it has, and how to set it.
    fn property<T: Clone + PartialEq + 'static>(
        ui: &mut Ui,
        name: &str,
        now: &T,
        values: &[(T, &str)],
        change: &mut Option<Change>,
        set: fn(&mut Atom, T),
    ) {
        ui.menu_button(name, |ui| {
            for row in values.chunks(4) {
                ui.horizontal(|ui| {
                    for (value, text) in row {
                        let text = if text.is_empty() { "none" } else { *text };
                        if ui.selectable_label(value == now, text).clicked() {
                            let value = value.clone();
                            *change = Some(Box::new(move |a| set(a, value.clone())));
                            ui.close();
                        }
                    }
                });
            }
        });
    }
    let mut ring = vec![(0, ""), (-2, "As drawn"), (-1, "0")];
    ring.extend(counts(2, 0));
    let mut hydrogens = vec![(0, "")];
    hydrogens.extend(counts(0, 1));
    let mut others = vec![(0, ""), (-2, "As drawn"), (-1, "0")];
    others.extend(counts(1, 0));
    let mut some = vec![(None, "")];
    some.extend(counts(0, 0).map(|(n, t)| (Some(n), t)));
    let words = |all: [&'static str; 2]| {
        let word = |w: &'static str| (Some(w.to_string()), w);
        [(None, ""), word(all[0]), word(all[1])]
    };
    let saturated = [(true, "Unsaturated"), (false, "Saturated")];
    let (q, c) = (&a.query, &mut change);
    property(ui, "Ring bond count", &a.ring_bond_count, &ring, c, |a, v| a.ring_bond_count = v);
    property(ui, "H count", &a.h_count, &hydrogens, c, |a, v| a.h_count = v);
    property(ui, "Substitution count", &a.substitution_count, &others, c, |a, v| {
        a.substitution_count = v;
    });
    property(ui, "Unsaturated", &a.unsaturated, &saturated, c, |a, v| a.unsaturated = v);
    property(ui, "Implicit H count", &a.implicit_h_count, &some, c, |a, v| a.implicit_h_count = v);
    let list = words(["aromatic", "aliphatic"]);
    property(ui, "Aromaticity", &q.aromaticity, &list, c, |a, v| a.query.aromaticity = v);
    property(ui, "Ring membership", &q.ring_membership, &some, c, |a, v| {
        a.query.ring_membership = v;
    });
    property(ui, "Ring size", &q.ring_size, &some, c, |a, v| a.query.ring_size = v);
    property(ui, "Connectivity", &q.connectivity, &some, c, |a, v| a.query.connectivity = v);
    let list = words(["anticlockwise", "clockwise"]);
    property(ui, "Chirality", &q.chirality, &list, c, |a, v| a.query.chirality = v);
    change
}

pub const BONDS: [(&str, BondKind, BondStereo); 14] = [
    ("Single", BondKind::Single, BondStereo::None),
    ("Single Up", BondKind::Single, BondStereo::Up),
    ("Single Down", BondKind::Single, BondStereo::Down),
    ("Single Up/Down", BondKind::Single, BondStereo::Either),
    ("Double", BondKind::Double, BondStereo::None),
    ("Double Cis/Trans", BondKind::Double, BondStereo::CisTrans),
    ("Triple", BondKind::Triple, BondStereo::None),
    ("Aromatic", BondKind::Aromatic, BondStereo::None),
    ("Any", BondKind::Any, BondStereo::None),
    ("Hydrogen", BondKind::Hydrogen, BondStereo::None),
    ("Single/Double", BondKind::SingleOrDouble, BondStereo::None),
    ("Single/Aromatic", BondKind::SingleOrAromatic, BondStereo::None),
    ("Double/Aromatic", BondKind::DoubleOrAromatic, BondStereo::None),
    ("Dative", BondKind::Dative, BondStereo::None),
];

const TOPOLOGIES: [(BondTopology, &str); 3] = [
    (BondTopology::Either, "Either"),
    (BondTopology::Ring, "Ring"),
    (BondTopology::Chain, "Chain"),
];

pub(super) const CENTERS: [(i32, &str); 7] = [
    (0, "Unmarked"),
    (-1, "Not center"),
    (1, "Center"),
    (2, "No change"),
    (4, "Made/broken"),
    (8, "Order changes"),
    (12, "Made/broken and changes"),
];

fn bond_smarts(kind: BondKind, topology: BondTopology) -> &'static str {
    match (kind, topology) {
        (_, BondTopology::Ring) => "@",
        (_, BondTopology::Chain) => "!@",
        (BondKind::Double, _) => "=",
        (BondKind::Triple, _) => "#",
        (BondKind::Aromatic, _) => ":",
        (BondKind::Any, _) => "~",
        (BondKind::SingleOrDouble, _) => "-,=",
        (BondKind::SingleOrAromatic, _) => "-,:",
        (BondKind::DoubleOrAromatic, _) => "=,:",
        _ => "-",
    }
}

pub(super) fn bond(
    app: &mut Ketcher,
    ctx: &Context,
    ids: &mut Vec<Id>,
    kind: &mut usize,
    topology: &mut BondTopology,
    center: &mut usize,
    query: &mut Option<String>,
) -> bool {
    let mut fine = true;
    let answer = window(ctx, "Bond Properties", 260.0, APPLY, true, |ui| {
        ui.add_enabled_ui(query.is_none(), |ui| {
            combo(ui, "Type", kind, &BONDS.map(|b| b.0));
            number(ui, "Topology", topology, &TOPOLOGIES);
            combo(ui, "Reacting Center", center, &CENTERS.map(|c| c.1));
        });
        fine = query_field(ui, query, || bond_smarts(BONDS[*kind].1, *topology).into());
        Answer::Stay
    });
    if answer == Answer::Apply && fine {
        let like = Bond {
            topology: *topology,
            reacting_center: CENTERS[*center].0,
            custom_query: query.clone(),
            ..Bond::new(0, 0, BONDS[*kind].1, BONDS[*kind].2)
        };
        let ids = std::mem::take(ids);
        app.editor.edit(|s| {
            for id in &ids {
                if let Some(b) = s.bonds.get_mut(*id) {
                    *b = Bond { begin: b.begin, end: b.end, cip: b.cip.clone(), ..like.clone() };
                }
            }
            let begin = |id: &Id| s.bonds.get(*id).map(|b| b.begin);
            let touched: Vec<Id> = ids.iter().filter_map(begin).collect();
            s.update_stereo(&touched);
        });
    }
    answer == Answer::Stay || answer == Answer::Apply && !fine
}

pub(super) fn attachment(
    app: &mut Ketcher,
    ctx: &Context,
    atom: &mut Id,
    primary: &mut bool,
    secondary: &mut bool,
) -> bool {
    let answer = window(ctx, "Attachment Points", 260.0, APPLY, true, |ui| {
        theme::check(ui, primary, "Primary attachment point");
        theme::check(ui, secondary, "Secondary attachment point");
        Answer::Stay
    });
    if answer == Answer::Apply {
        let points = u8::from(*primary) | u8::from(*secondary) << 1;
        app.editor.edit(|s| {
            if let Some(a) = s.atoms.get_mut(*atom) {
                a.attachment_points = points;
            }
        });
    }
    answer == Answer::Stay
}

pub(super) fn stereo(app: &mut Ketcher, ctx: &Context, atoms: &[Id], label: &mut String) -> bool {
    let highest = |kind: &str| {
        let all = app.editor.doc.atoms.values().filter_map(|a| a.stereo_label.as_deref());
        all.filter_map(|l| l.strip_prefix(kind)?.parse::<u32>().ok()).max().unwrap_or(0)
    };
    let groups = [("&", "AND", highest("&")), ("or", "OR", highest("or"))];
    let answer = window(ctx, "Enhanced Stereochemistry", 300.0, APPLY, !label.is_empty(), |ui| {
        if theme::radio(ui, label == "abs", "ABS").clicked() {
            *label = "abs".into();
        }
        for (kind, name, max) in groups.iter().filter(|g| g.2 > 0) {
            ui.horizontal(|ui| {
                let old = label.strip_prefix(kind).and_then(|n| n.parse().ok());
                let mut n = old.filter(|n| n <= max).unwrap_or(1);
                let on = old.is_some_and(|n: u32| n <= *max);
                let picked = theme::radio(ui, on, &format!("Add to {name}")).clicked();
                let drag = egui::DragValue::new(&mut n).range(1..=*max);
                if ui.add(drag).changed() || picked {
                    *label = format!("{kind}{n}");
                }
                ui.label("Group");
            });
        }
        for (kind, name, max) in groups {
            let new = format!("{kind}{}", max + 1);
            let text = format!("Create new {name} Group");
            if theme::radio(ui, *label == new, &text).clicked() {
                *label = new;
            }
        }
        Answer::Stay
    });
    if answer == Answer::Apply {
        app.editor.edit(|s| {
            for a in atoms.iter() {
                if let Some(a) = s.atoms.get_mut(*a) {
                    a.stereo_label = Some(label.clone());
                }
            }
        });
    }
    answer == Answer::Stay
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charges() {
        let charge = |t: &str| {
            let mut f = AtomForm::new(Atom::new("N", ketcher_core::geom::Vec2::default()), vec![0]);
            f.charge = t.into();
            f.charge()
        };
        assert_eq!([charge("+"), charge("2-"), charge("-3"), charge("")], [1, -2, -3, 0].map(Some));
        assert_eq!([charge("16"), charge("+2-"), charge("x")], [None; 3]);
    }
}
