//! What Indigo has to say about a structure: checks, values, mapping.

use std::collections::BTreeSet;

use egui::{Context, vec2};
use ketcher_core::model::Id;
use ketcher_core::polymer::{Chain, Part};
use ketcher_indigo::{Action, Properties};

use super::parts::{APPLY, Answer, combo, grid, row, window};
use crate::app::Ketcher;
use crate::names::Names;
use crate::theme;
use crate::worker::{Output, Purpose};

/// Indigo's names of its checks, and what they are called here.
const CHECKS: [(&str, &str); 12] = [
    ("valence", "Valence"),
    ("radicals", "Radical"),
    ("isotopes", "Isotopes"),
    ("pseudoatoms", "Pseudoatom"),
    ("stereo", "Stereochemistry"),
    ("query", "Query"),
    ("overlapping_atoms", "Overlapping Atoms"),
    ("overlapping_bonds", "Overlapping Bonds"),
    ("rgroups", "R-Groups"),
    ("chiral", "Chirality"),
    ("3d", "3D Structure"),
    ("chiral_flag", "Chiral flag"),
];

const AUTOMAP: [&str; 4] = ["Discard", "Keep", "Alter", "Clear"];

/// Round every number in a text.
fn round(text: &str, places: usize) -> String {
    let mut out = String::new();
    let mut digits = String::new();
    for c in text.chars().chain(['\0']) {
        if c.is_ascii_digit() || c == '.' && !digits.is_empty() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            match digits.parse::<f64>() {
                Ok(v) if digits.contains('.') => out += &format!("{v:.places$}"),
                _ => out += &digits,
            }
            digits.clear();
        }
        if c != '\0' {
            out.push(c);
        }
    }
    out
}

fn run_check(app: &mut Ketcher, on: [bool; 12]) {
    let chosen = |name: &str| CHECKS.iter().zip(on).any(|(c, on)| on && c.0 == name);
    let e = &app.editor;
    // Ketcher looks at these two itself.
    let mut own = Vec::new();
    let bad = e.doc.atoms.ids().filter(|a| e.topology.info(*a).bad_valence).count();
    if chosen("valence") && bad > 0 {
        let s = if bad == 1 { "" } else { "s" };
        own.push(("Valence".into(), format!("Structure contains {bad} atom{s} with bad valence")));
    }
    let abs = |part: &BTreeSet<Id>| {
        let mut l = part.iter().filter_map(|a| e.doc.atoms.get(*a)?.stereo_label.as_deref());
        l.next() == Some("abs") && l.all(|l| l == "abs")
    };
    if chosen("chiral_flag") && e.doc.components().iter().any(abs) {
        own.push(("Chiral flag".into(), "Chiral flag is present on the canvas".into()));
    }
    app.own_checks = own;
    let what: Vec<&str> = CHECKS
        .iter()
        .zip(on)
        .filter(|(c, on)| *on && !matches!(c.0, "valence" | "chiral_flag"))
        .map(|(c, _)| c.0)
        .collect();
    let what = what.join(";");
    let (ket, set) = (ketcher_core::ket::write(&app.editor.doc), app.settings.engine());
    app.worker.run(Purpose::Check, move |e| {
        if what.is_empty() {
            return Ok(Output::Text("{}".into()));
        }
        e.check(&ket, &what, &set).map(Output::Text)
    });
}

/// Put Indigo's findings together with the program's own.
pub fn check_results(own: &[(String, String)], json: &str) -> Vec<(String, String)> {
    let mut out = own.to_vec();
    let found: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    for (key, text) in found.as_object().into_iter().flatten() {
        let name = CHECKS.iter().find(|c| c.0 == key).map_or(key.as_str(), |c| c.1);
        let text = text.as_str().map_or_else(|| text.to_string(), str::to_string);
        out.push((name.into(), text));
    }
    out
}

pub(super) fn check(
    app: &mut Ketcher,
    ctx: &Context,
    on: &mut [bool; 12],
    results: &mut Option<Vec<(String, String)>>,
) -> bool {
    let mut again = results.is_none() && !app.worker.is_busy();
    let buttons = &["Close", "<Check"];
    let answer = window(ctx, "Structure Check", 444.0, buttons, true, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(138.0);
                ui.label(theme::bold("Settings"));
                for (on, (_, name)) in on.iter_mut().zip(CHECKS) {
                    theme::check(ui, on, name);
                }
            });
            let gray = egui::Frame::new().fill(theme::DISABLED).inner_margin(12.0);
            gray.corner_radius(4.0).show(ui, |ui| {
                ui.set_width(250.0);
                ui.set_height(300.0);
                let scroll = egui::ScrollArea::vertical();
                scroll.show(ui, |ui| {
                    ui.vertical(|ui| match results {
                        None => drop(ui.spinner()),
                        Some(r) if r.is_empty() => drop(ui.label("No errors detected")),
                        Some(r) => {
                            for (what, text) in r {
                                ui.label(theme::bold(format!("{what} warning:")));
                                ui.label(text.as_str());
                            }
                        }
                    })
                });
            });
        });
        Answer::Stay
    });
    again |= answer == Answer::Other;
    if again {
        *results = None;
        run_check(app, *on);
    }
    answer != Answer::Cancel
}

pub(super) fn values(
    ctx: &Context,
    values: &mut Option<Box<Properties>>,
    names: &mut Names,
    decimals: &mut [usize; 3],
) -> bool {
    let answer = window(ctx, "Calculated Values", 320.0, &["Close"], true, |ui| {
        let Some(v) = values else {
            ui.spinner();
            return Answer::Stay;
        };
        let mut line = |label: &str, text: &str, places: Option<usize>, rows: usize| {
            ui.label(format!("{label}:"));
            ui.horizontal(|ui| {
                let mut shown = places.map_or(text.to_string(), |i| round(text, decimals[i]));
                let whole = places.is_none() || rows > 1;
                let width = if whole { 296.0 } else { 230.0 };
                let edit = egui::TextEdit::multiline(&mut shown).desired_rows(rows);
                let edit = edit.background_color(theme::DISABLED).margin(vec2(7.0, 4.0));
                ui.add(edit.desired_width(width));
                if let Some(i) = places.filter(|_| !whole) {
                    let places = egui::DragValue::new(&mut decimals[i]).range(0..=7);
                    ui.add_sized([58.0, 24.0], places).on_hover_text("Decimal places");
                }
            });
        };
        line("Chemical Formula", &v.formula, None, 1);
        line("Molecular Weight", &v.weight, Some(0), 1);
        line("Exact Mass", &v.monoisotopic_mass, Some(1), 1);
        line("Elemental Analysis", &v.composition, Some(2), 4);
        names.show(ui);
        Answer::Stay
    });
    answer == Answer::Stay
}

/// Polymers: end groups, units, and what a chain weighs with n of them.
pub(super) fn chains(
    ctx: &Context,
    chains: &mut [(Chain, Vec<f64>)],
    left_out: &[String],
    decimals: &mut usize,
) -> bool {
    let answer = window(ctx, "Calculated Values", 330.0, &["Close"], true, |ui| {
        let shown = |part: &Part| format!("{}   {:.*}", part.formula(), *decimals, part.weight);
        let scroll = egui::ScrollArea::vertical().max_height(420.0);
        scroll.show(ui, |ui| {
            for (i, (chain, n)) in chains.iter_mut().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                grid(ui, &format!("chain {i}"), |ui| {
                    let ends = match (chain.ends.weight > 0.0, chain.is_open) {
                        (true, false) => shown(&chain.ends),
                        (true, true) => format!("{} + *", shown(&chain.ends)),
                        (false, _) => "not drawn".to_string(),
                    };
                    row(ui, "End groups", |ui| drop(ui.label(ends)));
                    for (unit, n) in chain.units.iter().zip(n.iter_mut()) {
                        let name = format!("Repeating unit ({})", unit.label);
                        row(ui, &name, |ui| drop(ui.label(shown(&unit.part))));
                        row(ui, &format!("Number of units ({})", unit.label), |ui| {
                            let edit = egui::DragValue::new(n).range(0.1..=1e7).max_decimals(1);
                            ui.add(edit.speed(1.0));
                        });
                    }
                    let mut weight = chain.weight(n);
                    row(ui, "Chain weight (g/mol)", |ui| {
                        if chain.is_unknown {
                            ui.label("unknown: some atoms have no weight");
                        } else if chain.units.len() > 1 {
                            ui.label(format!("{weight:.*}", *decimals));
                        } else {
                            // Typing a weight gives the n for it.
                            let edit = egui::DragValue::new(&mut weight).range(1.0..=1e10);
                            let edit = edit.fixed_decimals(*decimals).speed(10.0);
                            if ui.add(edit).changed()
                                && let (Some(new), Some(n)) = (chain.n_for(weight), n.first_mut())
                            {
                                *n = new;
                            }
                        }
                    });
                });
            }
        });
        grid(ui, "places", |ui| {
            if !left_out.is_empty() {
                row(ui, "Not counted", |ui| drop(ui.label(left_out.join(", "))))
            }
            row(ui, "Decimal places", |ui| {
                ui.add(egui::DragValue::new(decimals).range(0..=7));
            });
        });
        Answer::Stay
    });
    answer == Answer::Stay
}

pub(super) fn automap(app: &mut Ketcher, ctx: &Context, mode: &mut usize) -> bool {
    let answer = window(ctx, "Reaction Auto-Mapping", 300.0, APPLY, true, |ui| {
        grid(ui, "automap", |ui| combo(ui, "Mode", mode, &AUTOMAP));
        Answer::Stay
    });
    if answer == Answer::Apply {
        app.transform(Action::Automap(AUTOMAP[*mode].to_lowercase()));
    }
    answer == Answer::Stay
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_a_text_are_rounded() {
        assert_eq!(round("C 44.12345 H 5.0 > 12", 2), "C 44.12 H 5.00 > 12");
    }
}
