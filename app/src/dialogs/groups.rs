//! S-groups and R-groups.

use std::collections::BTreeSet;

use egui::{Context, Ui, vec2};
use ketcher_core::edit::Selection;
use ketcher_core::geom::Vec2;
use ketcher_core::model::{Atom, Brackets, Id, RGroup, SGroup, SGroupKind};

use super::parts::{self, APPLY, Answer, combo, field, grid, number, row, suggest, window};
use crate::app::Ketcher;
use crate::theme;

pub struct GroupForm {
    pub(super) id: Option<Id>,
    pub(super) sel: Selection,
    pub(super) group: SGroup,
    pub(super) problem: String,
    /// Whether typing has gone to the first field.
    pub(super) started: bool,
}

const GROUP_KINDS: [(SGroupKind, &str); 7] = [
    (SGroupKind::Data, "Data"),
    (SGroupKind::Multiple, "Multiple group"),
    (SGroupKind::Sru, "SRU polymer"),
    (SGroupKind::Copolymer, "Copolymer"),
    (SGroupKind::Superatom, "Superatom"),
    (SGroupKind::QueryComponent, "Query component"),
    (SGroupKind::NucleotideComponent, "Nucleotide Component"),
];

const CONTEXTS: [&str; 5] = ["Atom", "Bond", "Fragment", "Group", "Multifragment"];

/// Field names of data groups by context, with their usual values.
const FIELDS: &[(&str, &str, &[&str])] = &[
    (
        "Fragment",
        "MDLBG_FRAGMENT_STEREO",
        &[
            "abs",
            "(+)-enantiomer",
            "(-)-enantiomer",
            "racemate",
            "steric",
            "rel",
            "R(a)",
            "S(a)",
            "R(p)",
            "S(p)",
        ],
    ),
    ("Fragment", "MDLBG_FRAGMENT_COEFFICIENT", &[]),
    ("Fragment", "MDLBG_FRAGMENT_CHARGE", &[]),
    ("Fragment", "MDLBG_FRAGMENT_RADICALS", &[]),
    (
        "Multifragment",
        "KETCHER_MULTIPLE_FRAGMENT",
        &[
            "aerosol",
            "alloy",
            "catenane",
            "complex",
            "composite",
            "co-polymer",
            "emulsion",
            "host-guest complex",
            "mixture",
            "rotaxane",
            "suspension",
        ],
    ),
    (
        "Bond",
        "MDLBG_STEREO_KEY",
        &["erythro", "threo", "alpha", "beta", "endo", "exo", "anti", "syn", "ECL", "STG"],
    ),
    ("Bond", "MDLBG_BOND_KEY", &["Value=4"]),
    (
        "Atom",
        "MDLBG_STEREO_KEY",
        &[
            "RS", "SR", "P-3", "P-3-PI", "SP-4", "SP-4-PI", "T-4", "T-4-PI", "SP-5", "SP-5-PI",
            "TB-5", "TB-5-PI", "OC-6", "TP-6", "PB-7", "CU-8", "SA-8", "DD-8", "HB-9", "TPS-9",
        ],
    ),
    ("Group", "MDLBG_STEREO_KEY", &["cis", "trans"]),
];

impl GroupForm {
    /// The brackets as chosen so far.
    pub fn brackets(&self) -> Option<Brackets> {
        self.group.brackets
    }

    pub(super) fn show(&mut self, app: &mut Ketcher, ctx: &Context) -> bool {
        let g = &mut self.group;
        let ready = match g.kind {
            SGroupKind::Data => !g.field_name.is_empty() && !g.field_value.is_empty(),
            SGroupKind::Sru => !g.subscript.trim().is_empty() && !g.subscript.contains('"'),
            SGroupKind::Superatom => !g.name.trim().is_empty(),
            _ => true,
        };
        let (problem, started) = (&self.problem, &mut self.started);
        let answer = window(ctx, "S-Group Properties", 300.0, APPLY, ready, |ui| {
            let mut kind = GROUP_KINDS.iter().position(|k| k.0 == g.kind).unwrap_or(0);
            let before = kind;
            combo(ui, "Type", &mut kind, &GROUP_KINDS.each_ref().map(|k| k.1));
            if kind != before {
                let fresh = SGroup::new(GROUP_KINDS[kind].0.clone(), g.atoms.clone());
                *g = SGroup {
                    context: g.context.take(),
                    absolute: g.absolute,
                    brackets: g.brackets,
                    ..fresh
                };
                match g.kind {
                    SGroupKind::Multiple => g.mul = Some(1),
                    SGroupKind::Superatom => g.expanded = Some(true),
                    SGroupKind::NucleotideComponent => g.class = Some("SUGAR".into()),
                    _ => {}
                }
            }
            Self::fields(ui, g, started);
            if !problem.is_empty() {
                ui.colored_label(theme::ERROR, problem);
            }
            Answer::Stay
        });
        if answer != Answer::Apply {
            return answer == Answer::Stay;
        }
        let atoms = app.editor.doc.atoms_of(&self.sel);
        if self.id.is_none() && app.editor.doc.sgroup_overlaps(&atoms, &self.group.kind) {
            self.problem = "Partial S-group overlapping is not allowed".into();
            return true;
        }
        let (id, sel, mut group) = (self.id, std::mem::take(&mut self.sel), self.group.clone());
        if id.is_none() && !matches!(group.kind, SGroupKind::Sru | SGroupKind::Copolymer) {
            group.brackets = None; // There was no choice of them.
        }
        app.editor.edit(|s| match id {
            Some(_) => drop(s.set_sgroup(id, group)),
            None => drop(s.add_sgroups(&sel, &group)),
        });
        app.editor.selection.clear();
        false
    }

    fn fields(ui: &mut Ui, g: &mut SGroup, started: &mut bool) {
        let repeat = [("ht", "Head-to-tail"), ("hh", "Head-to-head"), ("eu", "Either unknown")];
        let pattern = |ui: &mut Ui, v: &mut String| {
            let mut i = repeat.iter().position(|r| r.0 == v.as_str()).unwrap_or(0);
            combo(ui, "Repeat Pattern", &mut i, &repeat.map(|r| r.1));
            *v = repeat[i].0.into();
        };
        match g.kind {
            SGroupKind::Data => {
                let context = g.context.get_or_insert_with(|| "Fragment".into());
                let mut i = CONTEXTS.iter().position(|c| c == context).unwrap_or(2);
                combo(ui, "Context", &mut i, &CONTEXTS);
                *context = CONTEXTS[i].into();
                let known: Vec<_> = FIELDS.iter().filter(|f| f.0 == context.as_str()).collect();
                let names: Vec<&str> = known.iter().map(|f| f.1).collect();
                suggest(ui, "Field name", &mut g.field_name, &names);
                let values = known.iter().find(|f| f.1 == g.field_name).map_or(&[][..], |f| f.2);
                suggest(ui, "Field value", &mut g.field_value, values);
                let mut at = match (g.attached, g.absolute) {
                    (Some(true), _) => 2,
                    (_, Some(false)) => 1,
                    _ => 0,
                };
                ui.horizontal(|ui| {
                    for (i, name) in ["Absolute", "Relative", "Attached"].iter().enumerate() {
                        if theme::radio(ui, at == i, name).clicked() {
                            at = i;
                        }
                    }
                });
                (g.absolute, g.attached) = (Some(at == 0), Some(at == 2));
            }
            SGroupKind::Multiple => {
                let mut n = g.mul.unwrap_or(1);
                row(ui, "Repeat count", |ui| {
                    ui.add(egui::DragValue::new(&mut n).range(1..=200));
                });
                g.mul = Some(n);
            }
            SGroupKind::Sru => {
                let fine = !g.subscript.trim().is_empty() && !g.subscript.contains('"');
                let edit = parts::edit(ui, "Polymer label", &mut g.subscript, fine);
                if !std::mem::replace(started, true) {
                    parts::focus_all(ui, &edit, &g.subscript);
                }
                pattern(ui, &mut g.connectivity);
                brackets(ui, &mut g.brackets);
            }
            SGroupKind::Copolymer => {
                let all = [
                    (None, "<Blank>"),
                    (Some("ran"), "Random"),
                    (Some("blo"), "Block"),
                    (Some("alt"), "Alternating"),
                ];
                let mut kind =
                    all.iter().map(|a| a.0).find(|a| *a == g.subtype.as_deref()).flatten();
                number(ui, "Subtype", &mut kind, &all);
                g.subtype = kind.map(str::to_string);
                pattern(ui, &mut g.connectivity);
                brackets(ui, &mut g.brackets);
            }
            SGroupKind::Superatom => {
                let fine = !g.name.trim().is_empty();
                field(ui, "Name", &mut g.name, fine);
            }
            SGroupKind::NucleotideComponent => {
                let all = ["SUGAR", "BASE", "PHOSPHATE"];
                let mut i = all.iter().position(|a| g.class.as_deref() == Some(a)).unwrap_or(0);
                combo(ui, "Component", &mut i, &["Sugar", "Base", "Phosphate"]);
                g.class = Some(all[i].into());
            }
            _ => {}
        }
    }
}

/// Where the brackets of a polymer are and what they look like.
fn brackets(ui: &mut Ui, shape: &mut Option<Brackets>) {
    let all = [
        (None, "Around the atoms"),
        (Some(Brackets::Square), "On the bonds, square"),
        (Some(Brackets::Round), "On the bonds, round"),
        (Some(Brackets::Curly), "On the bonds, curly"),
    ];
    number(ui, "Brackets", shape, &all);
}

fn rgroup_buttons(ui: &mut Ui, on: impl Fn(u32) -> bool, mut toggle: impl FnMut(u32)) {
    egui::Grid::new("rgroups").spacing([5.0, 5.0]).show(ui, |ui| {
        for n in 1..=32 {
            let b = egui::Button::selectable(on(n), format!("R{n}")).min_size(vec2(42.0, 26.0));
            if ui.add(b).clicked() {
                toggle(n);
            }
            if n % 8 == 0 {
                ui.end_row();
            }
        }
    });
}

fn rgroup_atom(mask: u32, at: Vec2) -> Atom {
    Atom { rglabel: Some(mask), ..Atom::new("R#", at) }
}

/// Such as `>0`, `1,3-5` or `<3`.
fn range_is_valid(text: &str) -> bool {
    let number = |t: &str| !t.is_empty() && t.len() <= 9 && t.bytes().all(|b| b.is_ascii_digit());
    text.is_empty()
        || text.len() <= 50
            && text.split(',').all(|part| {
                let part = part.trim();
                match part.split_once('-') {
                    Some((a, b)) => number(a) && number(b),
                    None => number(part.trim_start_matches(['<', '>', '='])),
                }
            })
}

pub(super) fn abbreviation(app: &mut Ketcher, ctx: &Context, group: &mut Id) -> bool {
    let buttons = &["Remove Abbreviation", "Cancel"];
    let answer = window(ctx, "Edit Abbreviation", 360.0, buttons, true, |ui| {
        ui.label(
            "This is part of an abbreviation. Do you want to remove the abbreviation \
             and go on with separate atoms and bonds?",
        );
        Answer::Stay
    });
    if answer == Answer::Apply {
        app.editor.edit(|s| s.sgroups.remove(*group));
    }
    answer == Answer::Stay
}

pub(super) fn rgroup_label(
    app: &mut Ketcher,
    ctx: &Context,
    atom: &mut Option<Id>,
    at: &mut Vec2,
    mask: &mut u32,
) -> bool {
    let answer = window(ctx, "R-Group", 408.0, APPLY, true, |ui| {
        let old = *mask;
        rgroup_buttons(ui, |n| old >> (n - 1) & 1 == 1, |n| *mask ^= 1 << (n - 1));
        Answer::Stay
    });
    if answer == Answer::Apply {
        let (atom, at, mask) = (*atom, *at, *mask);
        app.editor.edit(|s| match atom {
            // Without any R-group left the atom is a carbon again.
            Some(a) if mask == 0 => s.set_label(a, &Atom::new("C", at)),
            Some(a) => s.set_label(a, &rgroup_atom(mask, at)),
            None if mask != 0 => drop(s.add_atom(rgroup_atom(mask, at))),
            None => {}
        });
    }
    answer == Answer::Stay
}

pub(super) fn rgroup_fragment(
    app: &mut Ketcher,
    ctx: &Context,
    atom: &mut Id,
    number: &mut Option<u32>,
) -> bool {
    let answer = window(ctx, "R-Group", 408.0, APPLY, true, |ui| {
        let mut chosen = *number;
        rgroup_buttons(
            ui,
            |n| *number == Some(n),
            |n| chosen = if *number == Some(n) { None } else { Some(n) },
        );
        *number = chosen;
        Answer::Stay
    });
    if answer == Answer::Apply {
        let (atoms, number) = (BTreeSet::from([*atom]), *number);
        app.editor.edit(|s| s.set_rgroup(&atoms, number));
        app.editor.selection.clear();
    }
    answer == Answer::Stay
}

pub(super) fn logic(
    app: &mut Ketcher,
    ctx: &Context,
    number: &mut u32,
    group: &mut RGroup,
) -> bool {
    let fine = range_is_valid(&group.range);
    let others: Vec<u32> = app.editor.doc.rgroups.keys().copied().filter(|n| n != number).collect();
    let answer = window(ctx, "R-Group Logic Condition", 330.0, APPLY, fine, |ui| {
        grid(ui, "logic", |ui| {
            field(ui, "Occurrence", &mut group.range, fine);
            row(ui, "RestH", |ui| theme::check(ui, &mut group.resth, ""));
            let texts: Vec<String> =
                others.iter().map(|o| format!("IF R{number} THEN R{o}")).collect();
            let mut all = vec![(0, "Always")];
            all.extend(others.iter().copied().zip(texts.iter().map(String::as_str)));
            parts::number(ui, "Condition", &mut group.if_then, &all);
        });
        Answer::Stay
    });
    if answer == Answer::Apply {
        app.editor.edit(|s| s.rgroups.insert(*number, group.clone()));
    }
    answer == Answer::Stay
}

/// How many units to write out.
pub(super) fn unroll(app: &mut Ketcher, ctx: &Context, group: Id, count: &mut u32) -> bool {
    let answer = window(ctx, "Write Out Units", 260.0, APPLY, true, |ui| {
        grid(ui, "unroll", |ui| {
            row(ui, "Number of units", |ui| {
                ui.add(egui::DragValue::new(count).range(1..=ketcher_core::unroll::MOST))
            });
        });
        Answer::Stay
    });
    if answer == Answer::Apply {
        let mut done = Ok(());
        app.editor.edit(|s| done = s.unroll(group, *count));
        if let Err(why) = done {
            app.dialog = Some(super::Dialog::message("Write Out Units", why));
        }
    }
    answer == Answer::Stay
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert!(range_is_valid(">0") && range_is_valid("1,3-5") && range_is_valid(""));
        assert!(!range_is_valid("x") && !range_is_valid("1-") && !range_is_valid("1,,2"));
    }
}
