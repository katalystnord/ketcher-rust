//! Every window that opens over the canvas.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use egui::{Color32, Context, Key, RichText, Ui, vec2};
use ketcher_core::edit::{Selection, Template};
use ketcher_core::editor::{Request, Tool};
use ketcher_core::elements::{ELEMENTS, Element, element};
use ketcher_core::generics::GENERICS;
use ketcher_core::geom::{Rect, Vec2, v2};
use ketcher_core::library;
use ketcher_core::model::*;
use ketcher_core::scene::{Options, Scene, text_size};
use ketcher_indigo::{Action, Properties};

use crate::app::Ketcher;
use crate::canvas::{self, View};
use crate::files;
use crate::rich::Rich;
use crate::settings::{self, Settings};
use crate::worker::{Output, Purpose};

pub enum Dialog {
    Atom(Box<AtomForm>),
    Bond { ids: Vec<Id>, kind: usize, topology: usize, center: usize, query: Option<String> },
    SGroup(Box<GroupForm>),
    RGroupLabel { atom: Option<Id>, at: Vec2, mask: u32 },
    RGroupFragment { atom: Id, number: Option<u32> },
    Logic { number: u32, group: RGroup },
    Attachment { atom: Id, primary: bool, secondary: bool },
    Text { id: Option<Id>, at: Vec2, rich: Rich },
    Abbreviation(Id),
    Periodic { kind: usize, chosen: Vec<&'static str> },
    Extended,
    Templates(Box<TemplateForm>),
    Stereo { atoms: Vec<Id>, label: String },
    Automap { mode: usize },
    Check { on: [bool; 12], results: Option<Vec<(String, String)>> },
    Values { values: Option<Box<Properties>>, decimals: [usize; 3] },
    Settings { form: Box<Settings>, tab: usize },
    Open { text: String },
    Save(SaveForm),
    About,
    Message { title: String, text: String },
}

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

pub struct GroupForm {
    id: Option<Id>,
    sel: Selection,
    group: SGroup,
    problem: String,
}

#[derive(Default)]
pub struct TemplateForm {
    tab: usize,
    search: String,
}

pub struct SaveForm {
    pub format: usize,
    pub name: String,
    /// The text to save, once it is known.
    pub text: Option<Result<String, String>>,
    /// The job that makes the text, when Indigo does.
    pub job: Option<u64>,
}

const GROUP_KINDS: [(&str, &str); 7] = [
    ("DAT", "Data"),
    ("MUL", "Multiple group"),
    ("SRU", "SRU polymer"),
    ("COP", "Copolymer"),
    ("SUP", "Superatom"),
    ("queryComponent", "Query component"),
    ("nucleotideComponent", "Nucleotide Component"),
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

pub const BONDS: [(&str, u8, u8); 14] = [
    ("Single", bond_type::SINGLE, stereo::NONE),
    ("Single Up", bond_type::SINGLE, stereo::UP),
    ("Single Down", bond_type::SINGLE, stereo::DOWN),
    ("Single Up/Down", bond_type::SINGLE, stereo::EITHER),
    ("Double", bond_type::DOUBLE, stereo::NONE),
    ("Double Cis/Trans", bond_type::DOUBLE, stereo::CIS_TRANS),
    ("Triple", bond_type::TRIPLE, stereo::NONE),
    ("Aromatic", bond_type::AROMATIC, stereo::NONE),
    ("Any", bond_type::ANY, stereo::NONE),
    ("Hydrogen", bond_type::HYDROGEN, stereo::NONE),
    ("Single/Double", bond_type::SINGLE_OR_DOUBLE, stereo::NONE),
    ("Single/Aromatic", bond_type::SINGLE_OR_AROMATIC, stereo::NONE),
    ("Double/Aromatic", bond_type::DOUBLE_OR_AROMATIC, stereo::NONE),
    ("Dative", bond_type::DATIVE, stereo::NONE),
];
const CENTERS: [(i32, &str); 7] = [
    (0, "Unmarked"),
    (-1, "Not center"),
    (1, "Center"),
    (2, "No change"),
    (4, "Made/broken"),
    (8, "Order changes"),
    (12, "Made/broken and changes"),
];
const AUTOMAP: [&str; 4] = ["Discard", "Keep", "Alter", "Clear"];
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
/// Longest custom query Ketcher takes.
const QUERY_LENGTH: usize = 40;

impl Dialog {
    pub fn message(title: &str, text: impl Into<String>) -> Dialog {
        Dialog::Message { title: title.into(), text: text.into() }
    }

    pub fn check() -> Dialog {
        Dialog::Check { on: [true; 12], results: None }
    }
    pub fn values() -> Dialog {
        Dialog::Values { values: None, decimals: [3, 3, 1] }
    }
    pub fn save() -> Dialog {
        Dialog::Save(SaveForm { format: 1, name: "ketcher".into(), text: None, job: None })
    }

    /// What the canvas asked for.
    pub fn from_request(app: &Ketcher, request: Request) -> Option<Dialog> {
        let s = &app.editor.doc;
        Some(match request {
            Request::Atoms(ids) => {
                Dialog::Atom(Box::new(AtomForm::new(s.atoms.get(*ids.first()?)?.clone(), ids)))
            }
            Request::Bonds(ids) => {
                let b = s.bonds.get(*ids.first()?)?;
                let kind = BONDS.iter().position(|k| (k.1, k.2) == (b.kind, b.stereo)).unwrap_or(0);
                let center = CENTERS.iter().position(|c| c.0 == b.reacting_center).unwrap_or(0);
                let query = b.custom_query.clone();
                Dialog::Bond { kind, topology: b.topology.into(), center, query, ids }
            }
            Request::SGroup { id, atoms } => {
                let sel = s.selection_of(&atoms);
                let group = id.and_then(|id| s.sgroups.get(id)).cloned().unwrap_or_else(|| {
                    let mut g = SGroup::new("DAT", atoms.into_iter().collect());
                    g.context = Some(s.context_of(&sel).into());
                    g.absolute = Some(true);
                    g
                });
                Dialog::SGroup(Box::new(GroupForm { id, sel, group, problem: String::new() }))
            }
            Request::RGroupLabel { atom, at } => {
                let mask = atom.and_then(|a| s.atoms.get(a)?.rglabel).unwrap_or(0);
                Dialog::RGroupLabel { atom, at, mask }
            }
            Request::RGroupFragment(atom) => {
                Dialog::RGroupFragment { atom, number: s.atoms.get(atom)?.rgroup }
            }
            Request::RGroupLogic(number) => {
                Dialog::Logic { number, group: s.rgroups.get(&number)?.clone() }
            }
            Request::AttachmentPoints(atom) => {
                let n = s.atoms.get(atom)?.attachment_points;
                Dialog::Attachment { atom, primary: n & 1 != 0, secondary: n & 2 != 0 }
            }
            Request::Text { id, at } => {
                let old = id.and_then(|i| s.texts.get(i));
                let rich = Rich::new(old.map_or(&[][..], |t| &t.paragraphs));
                Dialog::Text { id, at, rich }
            }
            Request::RemoveAbbreviation(g) => Dialog::Abbreviation(g),
            // Handled by the window itself, with a file dialog.
            Request::Image(_) => return None,
        })
    }

    /// For the enhanced stereo button. `None` without stereocenters.
    pub fn stereo(app: &Ketcher) -> Option<Dialog> {
        let e = &app.editor;
        let chosen = e.doc.atoms_of(&e.selection);
        let atoms: Vec<Id> = e
            .doc
            .atoms
            .iter()
            .filter(|(id, a)| {
                a.stereo_label.is_some() && (chosen.is_empty() || chosen.contains(id))
            })
            .map(|(id, _)| id)
            .collect();
        let labels: BTreeSet<_> =
            atoms.iter().filter_map(|a| e.doc.atoms.get(*a)?.stereo_label.clone()).collect();
        let label = if labels.len() == 1 { labels.into_iter().next()? } else { String::new() };
        (!atoms.is_empty()).then_some(Dialog::Stereo { atoms, label })
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Answer {
    Stay,
    Cancel,
    Apply,
}

/// A window in the middle, with everything behind it out of reach.
fn window(
    ctx: &Context,
    title: &str,
    buttons: &[&str],
    ready: bool,
    content: impl FnOnce(&mut Ui) -> Answer,
) -> Answer {
    let modal = egui::Modal::new(egui::Id::new(("dialog", title))).show(ctx, |ui| {
        ui.heading(title);
        ui.separator();
        let mut answer = content(ui);
        ui.separator();
        let line = vec2(ui.available_width(), 28.0);
        ui.allocate_ui_with_layout(line, egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (i, b) in buttons.iter().enumerate() {
                let applies = i == 0 && *b != "Close";
                let button = egui::Button::new(*b).min_size(vec2(72.0, 26.0));
                if ui.add_enabled(ready || !applies, button).clicked() {
                    answer = if applies { Answer::Apply } else { Answer::Cancel };
                }
            }
        });
        answer
    });
    let typed = ctx.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.any());
    let several_lines = matches!(title, "Text Editor" | "Open Structure" | "Save Structure");
    if modal.should_close() {
        Answer::Cancel
    } else if typed && ready && !several_lines && buttons[0] != "Close" {
        Answer::Apply
    } else {
        modal.inner
    }
}

const APPLY: &[&str] = &["Apply", "Cancel"];

fn row<T>(ui: &mut Ui, label: &str, content: impl FnOnce(&mut Ui) -> T) -> T {
    let l = ui.label(label);
    let out = ui.scope(content);
    out.response.labelled_by(l.id);
    ui.end_row();
    out.inner
}

fn field(ui: &mut Ui, label: &str, text: &mut String, valid: bool) {
    let l = ui.label(label);
    let color = if valid { ui.visuals().text_color() } else { Color32::RED };
    ui.add(egui::TextEdit::singleline(text).desired_width(170.0).text_color(color))
        .labelled_by(l.id);
    ui.end_row();
}

fn combo<T: AsRef<str>>(ui: &mut Ui, label: &str, value: &mut usize, names: &[T]) {
    let l = ui.label(label);
    egui::ComboBox::from_id_salt(label)
        .width(170.0)
        .show_index(ui, value, names.len(), |i| names[i].as_ref().to_string())
        .labelled_by(l.id);
    ui.end_row();
}

/// A choice between values, the first of which is not a number.
fn number<T: Copy + PartialEq>(ui: &mut Ui, label: &str, value: &mut T, all: &[(T, &str)]) {
    let mut at = all.iter().position(|a| a.0 == *value).unwrap_or(0);
    let names: Vec<&str> = all.iter().map(|a| a.1).collect();
    let before = at;
    combo(ui, label, &mut at, &names);
    if at != before {
        *value = all[at].0;
    }
}

fn grid<T>(ui: &mut Ui, id: &str, content: impl FnOnce(&mut Ui) -> T) -> T {
    egui::Grid::new(id).num_columns(2).spacing([12.0, 7.0]).show(ui, content).inner
}

fn query_field(ui: &mut Ui, query: &mut Option<String>, start: impl FnOnce() -> String) -> bool {
    let mut on = query.is_some();
    if ui.checkbox(&mut on, "Custom Query").changed() {
        *query = on.then(start);
    }
    let Some(q) = query else { return true };
    ui.add(egui::TextEdit::singleline(q).desired_width(260.0));
    let fine = !q.trim().is_empty() && !q.contains(' ') && q.len() <= QUERY_LENGTH;
    if !fine {
        let text = format!("1 to {QUERY_LENGTH} characters, without spaces");
        ui.colored_label(Color32::RED, text);
    }
    fine
}

/// Show the open dialog, if any, and carry out what it says.
pub fn show(app: &mut Ketcher, ctx: &Context) {
    let Some(mut dialog) = app.dialog.take() else { return };
    let stays = match &mut dialog {
        Dialog::Atom(form) => form.show(app, ctx),
        Dialog::Bond { ids, kind, topology, center, query } => {
            let mut fine = true;
            let answer = window(ctx, "Bond Properties", APPLY, true, |ui| {
                ui.add_enabled_ui(query.is_none(), |ui| {
                    grid(ui, "bond", |ui| {
                        combo(ui, "Type", kind, &BONDS.map(|b| b.0));
                        combo(ui, "Topology", topology, &["Either", "Ring", "Chain"]);
                        combo(ui, "Reacting Center", center, &CENTERS.map(|c| c.1));
                    });
                });
                fine = query_field(ui, query, || bond_smarts(BONDS[*kind].1, *topology).into());
                Answer::Stay
            });
            if answer == Answer::Apply && fine {
                let like = Bond {
                    topology: *topology as u8,
                    reacting_center: CENTERS[*center].0,
                    custom_query: query.clone(),
                    ..Bond::new(0, 0, BONDS[*kind].1, BONDS[*kind].2)
                };
                let ids = std::mem::take(ids);
                app.editor.edit(|s| {
                    for id in &ids {
                        if let Some(b) = s.bonds.get_mut(*id) {
                            *b = Bond {
                                begin: b.begin,
                                end: b.end,
                                cip: b.cip.clone(),
                                ..like.clone()
                            };
                        }
                    }
                    let begin = |id: &Id| s.bonds.get(*id).map(|b| b.begin);
                    let touched: Vec<Id> = ids.iter().filter_map(begin).collect();
                    s.update_stereo(&touched);
                });
            }
            answer == Answer::Stay || answer == Answer::Apply && !fine
        }
        Dialog::SGroup(form) => form.show(app, ctx),
        Dialog::RGroupLabel { atom, at, mask } => {
            let answer = window(ctx, "R-Group", APPLY, true, |ui| {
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
        Dialog::RGroupFragment { atom, number } => {
            let answer = window(ctx, "R-Group", APPLY, true, |ui| {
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
        Dialog::Logic { number, group } => {
            let fine = range_is_valid(&group.range);
            let others: Vec<u32> =
                app.editor.doc.rgroups.keys().copied().filter(|n| n != number).collect();
            let answer = window(ctx, "R-Group Logic Condition", APPLY, fine, |ui| {
                grid(ui, "logic", |ui| {
                    field(ui, "Occurrence", &mut group.range, fine);
                    row(ui, "RestH", |ui| ui.checkbox(&mut group.resth, ""));
                    let texts: Vec<String> =
                        others.iter().map(|o| format!("IF R{number} THEN R{o}")).collect();
                    let mut all = vec![(0, "Always")];
                    all.extend(others.iter().copied().zip(texts.iter().map(String::as_str)));
                    self::number(ui, "Condition", &mut group.if_then, &all);
                });
                Answer::Stay
            });
            if answer == Answer::Apply {
                app.editor.edit(|s| s.rgroups.insert(*number, group.clone()));
            }
            answer == Answer::Stay
        }
        Dialog::Attachment { atom, primary, secondary } => {
            let answer = window(ctx, "Attachment Points", APPLY, true, |ui| {
                ui.checkbox(primary, "Primary attachment point");
                ui.checkbox(secondary, "Secondary attachment point");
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
        Dialog::Text { id, at, rich } => text_editor(app, ctx, *id, *at, rich),
        Dialog::Abbreviation(group) => {
            let buttons = &["Remove Abbreviation", "Cancel"];
            let answer = window(ctx, "Edit Abbreviation", buttons, true, |ui| {
                ui.set_max_width(360.0);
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
        Dialog::Periodic { kind, chosen } => periodic(app, ctx, kind, chosen),
        Dialog::Extended => {
            let mut picked = None;
            let answer = window(ctx, "Extended Table", &["Close"], true, |ui| {
                for g in GENERICS {
                    ui.horizontal(|ui| {
                        ui.add_space(f32::from(g.depth) * 16.0);
                        ui.label(RichText::new(g.title).strong());
                        for (label, about) in g.items {
                            let b = egui::Button::new(*label).min_size(vec2(38.0, 26.0));
                            if ui.add(b).on_hover_text(*about).clicked() {
                                picked = Some(*label);
                            }
                        }
                    });
                }
                Answer::Stay
            });
            if let Some(label) = picked {
                app.choose_atom(Atom::new(label, Vec2::default()));
            }
            answer == Answer::Stay && picked.is_none()
        }
        Dialog::Templates(form) => form.show(app, ctx),
        Dialog::Stereo { atoms, label } => {
            let highest = |kind: &str| {
                let all = app.editor.doc.atoms.values().filter_map(|a| a.stereo_label.as_deref());
                all.filter_map(|l| l.strip_prefix(kind)?.parse::<u32>().ok()).max().unwrap_or(0)
            };
            let groups = [("&", "AND", highest("&")), ("or", "OR", highest("or"))];
            let answer = window(ctx, "Enhanced Stereochemistry", APPLY, !label.is_empty(), |ui| {
                ui.radio_value(label, "abs".into(), "ABS");
                for (kind, name, max) in groups.iter().filter(|g| g.2 > 0) {
                    ui.horizontal(|ui| {
                        let old = label.strip_prefix(kind).and_then(|n| n.parse().ok());
                        let mut n = old.filter(|n| n <= max).unwrap_or(1);
                        let on = old.is_some_and(|n: u32| n <= *max);
                        let picked = ui.radio(on, format!("Add to {name}")).clicked();
                        let drag = egui::DragValue::new(&mut n).range(1..=*max);
                        if ui.add(drag).changed() || picked {
                            *label = format!("{kind}{n}");
                        }
                        ui.label("Group");
                    });
                }
                for (kind, name, max) in groups {
                    let new = format!("{kind}{}", max + 1);
                    ui.radio_value(label, new, format!("Create new {name} Group"));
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
        Dialog::Automap { mode } => {
            let answer = window(ctx, "Reaction Auto-Mapping", APPLY, true, |ui| {
                grid(ui, "automap", |ui| combo(ui, "Mode", mode, &AUTOMAP));
                Answer::Stay
            });
            if answer == Answer::Apply {
                app.transform(Action::Automap(AUTOMAP[*mode].to_lowercase()));
            }
            answer == Answer::Stay
        }
        Dialog::Check { on, results } => {
            let mut again = results.is_none() && !app.worker.is_busy();
            let answer = window(ctx, "Structure Check", &["Close"], true, |ui| {
                let columns = egui::Grid::new("checks").num_columns(2).spacing([24.0, 0.0]);
                columns.show(ui, |ui| {
                    ui.vertical(|ui| {
                        for (on, (_, name)) in on.iter_mut().zip(CHECKS) {
                            ui.checkbox(on, name);
                        }
                    });
                    ui.vertical(|ui| {
                        ui.set_width(340.0);
                        match results {
                            None => drop(ui.spinner()),
                            Some(r) if r.is_empty() => drop(ui.label("No errors detected")),
                            Some(r) => {
                                for (what, text) in r {
                                    ui.label(RichText::new(format!("{what} warning:")).strong());
                                    ui.label(text.as_str());
                                }
                            }
                        }
                    });
                });
                again |= ui.button("Check").clicked();
                Answer::Stay
            });
            if again {
                *results = None;
                run_check(app, *on);
            }
            answer == Answer::Stay
        }
        Dialog::Values { values, decimals } => {
            let answer = window(ctx, "Calculated Values", &["Close"], true, |ui| {
                let Some(v) = values else {
                    ui.spinner();
                    return Answer::Stay;
                };
                grid(ui, "values", |ui| {
                    let mut line = |label: &str, text: &str, places: Option<usize>| {
                        ui.label(label);
                        let mut shown =
                            places.map_or(text.to_string(), |i| round(text, decimals[i]));
                        ui.add(egui::TextEdit::multiline(&mut shown).desired_rows(1));
                        if let Some(i) = places {
                            ui.add(egui::DragValue::new(&mut decimals[i]).range(0..=7))
                                .on_hover_text("Decimal places");
                        }
                        ui.end_row();
                    };
                    line("Chemical Formula", &v.formula, None);
                    line("Molecular Weight", &v.weight, Some(0));
                    line("Exact Mass", &v.monoisotopic_mass, Some(1));
                    line("Elemental Analysis", &v.composition, Some(2));
                });
                Answer::Stay
            });
            answer == Answer::Stay
        }
        Dialog::Settings { form, tab } => {
            let answer = window(ctx, "Settings", APPLY, true, |ui| {
                settings_form(ui, form, tab);
                Answer::Stay
            });
            if answer == Answer::Apply {
                app.apply_settings((**form).clone());
            }
            answer == Answer::Stay
        }
        Dialog::Open { text } => {
            let mut from_file = false;
            let buttons = &["Add to Canvas", "Cancel"];
            let mut new = false;
            let answer = window(ctx, "Open Structure", buttons, !text.trim().is_empty(), |ui| {
                from_file = ui.button("Open from File...").clicked();
                ui.label("or paste text: SMILES, InChI, Molfile, KET and others");
                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    let edit = egui::TextEdit::multiline(text).code_editor();
                    ui.add(edit.desired_width(480.0).desired_rows(12));
                });
                let ready = !text.trim().is_empty();
                new = ui.add_enabled(ready, egui::Button::new("Open as New Project")).clicked();
                Answer::Stay
            });
            if from_file {
                app.open_file_dialog();
                return;
            }
            if new || answer == Answer::Apply {
                app.read(text.as_bytes(), if new { Purpose::Open } else { Purpose::Insert });
            }
            // Reading may have put up a message.
            if app.dialog.is_some() {
                return;
            }
            answer == Answer::Stay && !new
        }
        Dialog::Save(form) => save(app, ctx, form),
        Dialog::About => {
            let answer = window(ctx, "About", &["Close"], true, |ui| {
                ui.label(RichText::new("Ketcher in Rust").size(20.0).strong());
                ui.label(concat!("Version ", env!("CARGO_PKG_VERSION")));
                match &app.worker.status {
                    Some(Ok(v)) => ui.label(format!("Indigo {v}")),
                    Some(Err(_)) => ui.label("Indigo library not found"),
                    None => ui.label("Loading Indigo"),
                };
                ui.hyperlink("https://github.com/katalystnord/ketcher-rust");
                Answer::Stay
            });
            answer == Answer::Stay
        }
        Dialog::Message { title, text } => {
            let answer = window(ctx, title, &["Close"], true, |ui| {
                ui.set_max_width(460.0);
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| ui.label(&*text));
                Answer::Stay
            });
            answer == Answer::Stay
        }
    };
    if stays && app.dialog.is_none() {
        app.dialog = Some(dialog);
    }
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

fn bond_smarts(kind: u8, topology: usize) -> &'static str {
    match (kind, topology) {
        (_, 1) => "@",
        (_, 2) => "!@",
        (bond_type::DOUBLE, _) => "=",
        (bond_type::TRIPLE, _) => "#",
        (bond_type::AROMATIC, _) => ":",
        (bond_type::ANY, _) => "~",
        (bond_type::SINGLE_OR_DOUBLE, _) => "-,=",
        (bond_type::SINGLE_OR_AROMATIC, _) => "-,:",
        (bond_type::DOUBLE_OR_AROMATIC, _) => "=,:",
        _ => "-",
    }
}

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

// ---- atoms ----

impl AtomForm {
    fn new(atom: Atom, ids: Vec<Id>) -> AtomForm {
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

    fn show(&mut self, app: &mut Ketcher, ctx: &Context) -> bool {
        let valid = self.result().is_some();
        let mut fine = true;
        let answer = window(ctx, "Atom Properties", APPLY, valid, |ui| {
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
        const COUNTS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
        let counts =
            |from: i32, shift: i32| (from..10).map(move |n| (n + shift, COUNTS[n as usize]));
        let a = &mut self.atom;
        ui.strong("General");
        grid(ui, "atom", |ui| {
            combo(ui, "Atom Type", &mut self.kind, &["Single", "List", "Special"]);
            match self.kind {
                1 => {
                    field(ui, "List", &mut self.list, valid);
                    row(ui, "Not list", |ui| ui.checkbox(&mut self.not_list, ""));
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
                (0, ""),
                (2, "Monoradical"),
                (1, "Diradical (singlet)"),
                (3, "Diradical (triplet)"),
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
                row(ui, "Unsaturated", |ui| ui.checkbox(&mut a.unsaturated, ""));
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
                number(ui, "Inversion", &mut a.inv_ret, &[(0, ""), (1, "Inverts"), (2, "Retains")]);
                row(ui, "Exact change", |ui| ui.checkbox(&mut a.exact_change, ""));
            });
        });
    }
}

// ---- S-groups ----

impl GroupForm {
    fn show(&mut self, app: &mut Ketcher, ctx: &Context) -> bool {
        let g = &mut self.group;
        let ready = match g.kind.as_str() {
            "DAT" => !g.field_name.is_empty() && !g.field_value.is_empty(),
            "SRU" => !g.subscript.trim().is_empty() && !g.subscript.contains('"'),
            "SUP" => !g.name.trim().is_empty(),
            _ => true,
        };
        let problem = &self.problem;
        let answer = window(ctx, "S-Group Properties", APPLY, ready, |ui| {
            grid(ui, "sgroup", |ui| {
                let mut kind = GROUP_KINDS.iter().position(|k| k.0 == g.kind).unwrap_or(0);
                let before = kind;
                combo(ui, "Type", &mut kind, &GROUP_KINDS.map(|k| k.1));
                if kind != before {
                    let fresh = SGroup::new(GROUP_KINDS[kind].0, g.atoms.clone());
                    *g = SGroup { context: g.context.take(), absolute: g.absolute, ..fresh };
                    match g.kind.as_str() {
                        "MUL" => g.mul = Some(1),
                        "SUP" => g.expanded = Some(true),
                        "nucleotideComponent" => g.class = Some("SUGAR".into()),
                        _ => {}
                    }
                }
                Self::fields(ui, g);
            });
            if !problem.is_empty() {
                ui.colored_label(Color32::RED, problem);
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
        let (id, sel, group) = (self.id, std::mem::take(&mut self.sel), self.group.clone());
        app.editor.edit(|s| match id {
            Some(_) => drop(s.set_sgroup(id, group)),
            None => drop(s.add_sgroups(&sel, &group)),
        });
        app.editor.selection.clear();
        false
    }

    fn fields(ui: &mut Ui, g: &mut SGroup) {
        let repeat = [("ht", "Head-to-tail"), ("hh", "Head-to-head"), ("eu", "Either unknown")];
        let pattern = |ui: &mut Ui, v: &mut String| {
            let mut i = repeat.iter().position(|r| r.0 == v.as_str()).unwrap_or(0);
            combo(ui, "Repeat Pattern", &mut i, &repeat.map(|r| r.1));
            *v = repeat[i].0.into();
        };
        match g.kind.as_str() {
            "DAT" => {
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
                combo(ui, "Placement", &mut at, &["Absolute", "Relative", "Attached"]);
                (g.absolute, g.attached) = (Some(at == 0), Some(at == 2));
            }
            "MUL" => {
                let mut n = g.mul.unwrap_or(1);
                row(ui, "Repeat count", |ui| {
                    ui.add(egui::DragValue::new(&mut n).range(1..=200));
                });
                g.mul = Some(n);
            }
            "SRU" => {
                let fine = !g.subscript.trim().is_empty() && !g.subscript.contains('"');
                field(ui, "Polymer label", &mut g.subscript, fine);
                pattern(ui, &mut g.connectivity);
            }
            "COP" => {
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
            }
            "SUP" => {
                let fine = !g.name.trim().is_empty();
                field(ui, "Name", &mut g.name, fine);
            }
            "nucleotideComponent" => {
                let all = ["SUGAR", "BASE", "PHOSPHATE"];
                let mut i = all.iter().position(|a| g.class.as_deref() == Some(a)).unwrap_or(0);
                combo(ui, "Component", &mut i, &["Sugar", "Base", "Phosphate"]);
                g.class = Some(all[i].into());
            }
            _ => {}
        }
    }
}

/// A text field with a list of usual values beside it.
fn suggest(ui: &mut Ui, label: &str, text: &mut String, all: &[&str]) {
    let l = ui.label(label);
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(text).desired_width(250.0)).labelled_by(l.id);
        if !all.is_empty() {
            ui.menu_button("\u{23f7}", |ui| {
                for v in all {
                    if ui.button(*v).clicked() {
                        *text = v.to_string();
                    }
                }
            });
        }
    });
    ui.end_row();
}

// ---- text ----

const SYMBOLS: &str = "\u{b0}\u{b1}\u{b7}\u{d7}\u{2190}\u{2191}\u{2192}\u{2193}\u{2194}\u{21cc}\
    \u{2206}\u{221e}\u{2248}\u{2260}\u{2264}\u{2265}\u{3b1}\u{3b2}\u{3b3}\u{3b4}\u{3b5}\u{3b8}\
    \u{3bb}\u{3bc}\u{3bd}\u{3c0}\u{3c3}\u{3c4}\u{3c6}\u{3c8}\u{3c9}\u{393}\u{394}\u{3a3}\u{3a9}";

fn text_editor(
    app: &mut Ketcher,
    ctx: &Context,
    id: Option<Id>,
    at: Vec2,
    rich: &mut Rich,
) -> bool {
    let size = app.settings.font_size as f32;
    let answer = window(ctx, "Text Editor", APPLY, true, |ui| {
        ui.set_width(440.0);
        ui.horizontal(|ui| {
            let next = rich.next.clone();
            let button = |ui: &mut Ui, icon: &str, name: &str, on: bool| {
                crate::app::icon_button(ui, icon, name, on, 24.0).clicked()
            };
            if button(ui, "text-bold", "Bold", next.bold) {
                rich.apply(|r| r.bold = !next.bold);
            }
            if button(ui, "text-italic", "Italic", next.italic) {
                rich.apply(|r| r.italic = !next.italic);
            }
            if button(ui, "text-subscript", "Subscript", next.subscript) {
                rich.apply(|r| (r.subscript, r.superscript) = (!next.subscript, false));
            }
            if button(ui, "text-superscript", "Superscript", next.superscript) {
                rich.apply(|r| (r.subscript, r.superscript) = (false, !next.superscript));
            }
            ui.menu_button("\u{3a9}", |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.set_max_width(230.0);
                    for c in SYMBOLS.chars() {
                        if ui.button(c.to_string()).clicked() {
                            rich.insert(&c.to_string());
                        }
                    }
                });
            });
            let mut px = next.size.unwrap_or(f64::from(size)) as u32;
            let l = ui.label("Font Size");
            let drag = ui.add(egui::DragValue::new(&mut px).range(4..=144)).labelled_by(l.id);
            if drag.changed() {
                rich.apply(|r| r.size = Some(px.into()));
            }
        });
        rich.show(ui, size).request_focus();
        Answer::Stay
    });
    if answer == Answer::Apply {
        let options = app.editor.options.clone();
        let paragraphs = rich.paragraphs();
        let empty = rich.text.trim().is_empty();
        app.editor.edit(|s| {
            let pos = id.and_then(|i| s.texts.get(i)).map_or(at, |t| t.pos);
            let mut text = Text { pos, paragraphs, ..Text::default() };
            text.size = text_size(&text, &options);
            match id {
                Some(i) if empty => drop(s.texts.remove(i)),
                Some(i) => {
                    if let Some(t) = s.texts.get_mut(i) {
                        *t = text;
                    }
                }
                None if empty => {}
                None => drop(s.texts.add(text)),
            }
        });
    }
    answer == Answer::Stay
}

// ---- tables ----

/// Column and row in the usual 18 column table.
fn cell(e: &Element) -> (usize, usize) {
    let n = usize::from(e.number);
    match n {
        1 => (0, 0),
        2 => (17, 0),
        57..=71 => (n - 57 + 2, 8),
        89..=103 => (n - 89 + 2, 9),
        _ => {
            let (first, period) = match n {
                3..=10 => (3, 1),
                11..=18 => (11, 2),
                19..=36 => (19, 3),
                37..=54 => (37, 4),
                55..=86 => (55, 5),
                _ => (87, 6),
            };
            let i = n - first;
            let column = match period {
                1 | 2 if i >= 2 => i + 10,
                5 | 6 if i >= 17 => i - 14,
                _ => i,
            };
            (column, period)
        }
    }
}

fn shade(kind: &str) -> Color32 {
    let c = match kind {
        "alkali" => 0xffd9d9,
        "alkaline-earth" => 0xffe8cc,
        "transition" => 0xfff6cc,
        "post-transition" => 0xdceee0,
        "metalloid" => 0xd5f0f0,
        "other-nonmetal" => 0xd9e6ff,
        "halogen" => 0xe6dcff,
        "noble" => 0xf5dcf2,
        "lanthanide" => 0xe9f3d0,
        "actinide" => 0xf0e0d6,
        _ => 0xeeeeee,
    };
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn periodic(
    app: &mut Ketcher,
    ctx: &Context,
    kind: &mut usize,
    chosen: &mut Vec<&'static str>,
) -> bool {
    let mut done = false;
    let answer = window(ctx, "Periodic Table", APPLY, !chosen.is_empty(), |ui| {
        ui.horizontal(|ui| {
            for (i, name) in ["Single", "List", "Not List"].into_iter().enumerate() {
                if ui.radio_value(kind, i, name).clicked() && i == 0 {
                    chosen.truncate(1);
                }
            }
            if *kind > 0 {
                ui.label(chosen.join(", "));
            }
        });
        let size = vec2(35.0, 33.0);
        let (area, _) = ui.allocate_exact_size(
            vec2(18.0 * (size.x + 2.0), 10.0 * (size.y + 2.0)),
            egui::Sense::hover(),
        );
        for e in &ELEMENTS {
            let (x, y) = cell(e);
            let gap = if y >= 8 { 5.0 } else { 0.0 };
            let at = area.min + vec2(x as f32 * (size.x + 2.0), y as f32 * (size.y + 2.0) - gap);
            let on = chosen.contains(&e.label);
            let ink = canvas::color(e.color);
            let mut b = egui::Button::new(RichText::new(e.label).size(15.0).color(ink));
            b = b.fill(shade(e.kind)).corner_radius(3.0);
            if on {
                b = b.stroke(egui::Stroke::new(2.0, canvas::HOVER_LINE));
            }
            let r = ui.place(egui::Rect::from_min_size(at, size), b);
            let about = format!("{} {}\n{}", e.number, e.title, e.mass);
            let r = r.on_hover_text(about);
            if r.clicked() {
                if *kind == 0 {
                    *chosen = vec![e.label];
                } else if on {
                    chosen.retain(|c| *c != e.label);
                } else {
                    chosen.push(e.label);
                }
            }
            done |= *kind == 0 && r.double_clicked();
        }
        Answer::Stay
    });
    if (done || answer == Answer::Apply) && !chosen.is_empty() {
        let mut atom = Atom::new(chosen[0], Vec2::default());
        if *kind > 0 {
            let number = |l: &&str| element(l).map(|e| u32::from(e.number));
            let ids = chosen.iter().filter_map(number).collect();
            atom.label = "L#".into();
            atom.atom_list = Some(AtomList { not_list: *kind == 2, ids });
        }
        app.choose_atom(atom);
        return false;
    }
    answer == Answer::Stay
}

// ---- templates ----

/// The template libraries, read when first shown.
#[derive(Default)]
pub struct Libraries {
    all: BTreeMap<usize, Vec<Rc<Template>>>,
    scenes: HashMap<(usize, usize), (Struct, Scene)>,
}

impl Libraries {
    pub fn get(&mut self, tab: usize) -> &[Rc<Template>] {
        self.all.entry(tab).or_insert_with(|| {
            library::read(
                [library::STRUCTURES, library::FUNCTIONAL_GROUPS, library::SALTS_AND_SOLVENTS][tab],
            )
        })
    }

    fn drawing(&mut self, tab: usize, i: usize, o: &Options) -> &(Struct, Scene) {
        let mol = self.get(tab)[i].mol.clone();
        self.scenes.entry((tab, i)).or_insert_with(|| {
            let mut mol = mol;
            // Show the structure behind the abbreviation.
            mol.sgroups.retain(|_, g| g.kind != "SUP");
            let scene = Scene::new(&mol, o);
            (mol, scene)
        })
    }
}

impl TemplateForm {
    pub fn on_tab(tab: usize) -> TemplateForm {
        TemplateForm { tab, search: String::new() }
    }

    fn show(&mut self, app: &mut Ketcher, ctx: &Context) -> bool {
        let mut picked = None;
        let answer = window(ctx, "Templates", &["Close"], true, |ui| {
            let height = (ctx.content_rect().height() - 220.0).clamp(150.0, 460.0);
            ui.horizontal(|ui| {
                let tabs = ["Template Library", "Functional Groups", "Salts and Solvents"];
                for (i, name) in tabs.into_iter().enumerate() {
                    ui.selectable_value(&mut self.tab, i, name);
                }
                let hint = "Search by elements";
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(hint));
            });
            let wanted = self.search.trim().to_lowercase();
            let (tab, mut groups) = (self.tab, Vec::<(String, Vec<usize>)>::new());
            for (i, t) in app.libraries.get(tab).iter().enumerate() {
                if !t.name.to_lowercase().contains(&wanted)
                    && !t.group.to_lowercase().contains(&wanted)
                {
                    continue;
                }
                match groups.iter_mut().find(|g| g.0 == t.group) {
                    Some(g) => g.1.push(i),
                    None => groups.push((t.group.clone(), vec![i])),
                }
            }
            egui::ScrollArea::vertical().min_scrolled_height(height).max_height(height).show(
                ui,
                |ui| {
                    ui.set_width(650.0);
                    if groups.is_empty() {
                        ui.label("Nothing found");
                    }
                    let single = groups.len() == 1;
                    for (name, items) in &groups {
                        let mut cells = |ui: &mut Ui| {
                            ui.horizontal_wrapped(|ui| {
                                for i in items {
                                    if template_cell(ui, app, tab, *i) {
                                        picked = Some(*i);
                                    }
                                }
                            });
                        };
                        if single {
                            cells(ui);
                        } else {
                            egui::CollapsingHeader::new(name)
                                .open((!wanted.is_empty()).then_some(true))
                                .show(ui, cells);
                        }
                    }
                },
            );
            Answer::Stay
        });
        if let Some(i) = picked {
            let template = app.libraries.get(self.tab)[i].clone();
            app.choose(match self.tab {
                0 => Tool::Template(template),
                t => Tool::Group { template, lone: t == 2 },
            });
        }
        answer == Answer::Stay && picked.is_none()
    }
}

fn template_cell(ui: &mut Ui, app: &mut Ketcher, tab: usize, i: usize) -> bool {
    let name = app.libraries.get(tab)[i].name.clone();
    let (rect, r) = ui.allocate_exact_size(vec2(122.0, 118.0), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
    if !ui.is_rect_visible(rect) {
        return false;
    }
    let line = if r.hovered() { canvas::HOVER_LINE } else { Color32::from_gray(210) };
    let stroke = egui::Stroke::new(1.0, line);
    ui.painter().rect(rect, 4.0, Color32::WHITE, stroke, egui::StrokeKind::Inside);
    let options = Options { stereo_flags: false, ..Options::default() };
    let (mol, scene) = app.libraries.drawing(tab, i, &options);
    let inside = rect.shrink2(vec2(8.0, 6.0));
    let picture = egui::Rect::from_min_max(inside.min, inside.max - vec2(0.0, 18.0));
    let bounds = scene.bounds().unwrap_or(Rect::centered(v2(0.0, 0.0), 1.0, 1.0));
    let view = View::fit(bounds, picture, 0.8);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    canvas::paint(&painter, &view, scene, mol, &mut app.pictures, 1.0);
    let mut job = egui::text::LayoutJob::simple_singleline(
        name.clone(),
        egui::FontId::proportional(11.0),
        Color32::from_gray(60),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(inside.width());
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let at = inside.center_bottom() - vec2(galley.size().x / 2.0, 13.0);
    painter.galley(at, galley, Color32::BLACK);
    r.on_hover_text(name).clicked()
}

// ---- checks ----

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

// ---- settings ----

fn settings_form(ui: &mut Ui, s: &mut Settings, tab: &mut usize) {
    ui.set_width(480.0);
    ui.horizontal_wrapped(|ui| {
        let tabs = ["General", "Stereochemistry", "Atoms", "Bonds", "Calculations", "Debugging"];
        for (i, name) in tabs.into_iter().enumerate() {
            ui.selectable_value(tab, i, name);
        }
    });
    ui.separator();
    let flag =
        |ui: &mut Ui, label: &str, v: &mut bool| drop(row(ui, label, |ui| ui.checkbox(v, "")));
    let value = |ui: &mut Ui, label: &str, v: &mut f64, max: f64| {
        row(ui, label, |ui| {
            let step = if max > 50.0 { 0.5 } else { 0.05 };
            ui.add(egui::DragValue::new(v).range(0.1..=max).speed(step).max_decimals(2));
        });
    };
    let paint = |ui: &mut Ui, label: &str, c: &mut [u8; 3]| {
        row(ui, label, |ui| ui.color_edit_button_srgb(c));
    };
    ui.allocate_ui(vec2(480.0, 330.0), |ui| {
        ui.set_min_height(330.0);
        grid(ui, "settings", |ui| match *tab {
            0 => {
                combo(ui, "Reset to Select Tool", &mut s.reset_to_select, &settings::RESET);
                row(ui, "Rotation Step", |ui| {
                    ui.add(
                        egui::DragValue::new(&mut s.rotation_step)
                            .range(1.0..=90.0)
                            .suffix("\u{b0}"),
                    )
                });
                flag(ui, "Show valence warnings", &mut s.show_valence_warnings);
                flag(ui, "Atom coloring", &mut s.atom_coloring);
                value(ui, "Font size, px", &mut s.font_size, 96.0);
                value(ui, "Sub font size, px", &mut s.sub_size, 96.0);
                value(ui, "Reaction component margin size, px", &mut s.component_margin, 1000.0);
                let mut dpi = usize::from(s.high_resolution);
                combo(ui, "Image resolution", &mut dpi, &["Low (72 DPI)", "High (600 DPI)"]);
                s.high_resolution = dpi == 1;
            }
            1 => {
                flag(ui, "Show the Stereo flags", &mut s.stereo_flags);
                combo(
                    ui,
                    "Label display at stereogenic centers",
                    &mut s.stereo_labels,
                    &settings::STEREO_LABELS,
                );
                flag(ui, "Ignore the chiral flag", &mut s.ignore_chiral_flag);
                paint(ui, "Absolute Center Color", &mut s.color_abs);
                paint(ui, "AND Centers Color", &mut s.color_and);
                paint(ui, "OR Centers Color", &mut s.color_or);
                combo(
                    ui,
                    "Color stereogenic centers",
                    &mut s.stereo_colors,
                    &settings::STEREO_COLORS,
                );
                flag(ui, "Fade And/Or center labels", &mut s.fade_stereo_labels);
            }
            2 => {
                flag(ui, "Display carbon explicitly", &mut s.carbon_explicitly);
                flag(ui, "Display charge", &mut s.show_charge);
                flag(ui, "Display valence", &mut s.show_valence);
                combo(ui, "Show hydrogen labels", &mut s.hydrogen_labels, &settings::HYDROGENS);
                combo(ui, "Valence model", &mut s.valence_mode, &settings::VALENCE);
            }
            3 => {
                flag(ui, "Aromatic Bonds as circle", &mut s.aromatic_circle);
                value(ui, "Bond length, px", &mut s.bond_length, 1000.0);
                value(ui, "Bond spacing, % of length", &mut s.bond_spacing, 100.0);
                value(ui, "Bond thickness, px", &mut s.bond_thickness, 96.0);
                value(ui, "Stereo (Wedge) bond width, px", &mut s.stereo_bond_width, 96.0);
                value(ui, "Hash spacing", &mut s.hash_spacing, 96.0);
            }
            4 => {
                flag(ui, "Smart-layout", &mut s.smart_layout);
                flag(ui, "Ignore stereochemistry errors", &mut s.ignore_stereo_errors);
                flag(ui, "Ignore pseudoatoms at mass", &mut s.ignore_pseudoatoms);
                flag(ui, "Add Rsites at mass calculation", &mut s.count_rsites);
                flag(ui, "Add Isotopes at mass calculation", &mut s.count_isotopes);
                flag(ui, "Skip superatoms when aromatizing", &mut s.skip_superatoms);
                flag(ui, "Dearomatize on load", &mut s.dearomatize_on_load);
            }
            _ => {
                flag(ui, "Show atom Ids", &mut s.atom_ids);
                flag(ui, "Show bonds Ids", &mut s.bond_ids);
            }
        });
    });
    ui.horizontal(|ui| {
        if ui.button("Set ACS Settings").clicked() {
            s.set_acs();
        }
        if ui.button("Reset to Default").clicked() {
            *s = Settings::default();
        }
    });
}

// ---- saving ----

fn save(app: &mut Ketcher, ctx: &Context, form: &mut SaveForm) -> bool {
    if form.text.is_none() && form.job.is_none() {
        app.start_preview(form);
    }
    let (mut copy, mut write) = (false, false);
    let ending = files::ending(form.format, app.editor.doc.is_reaction());
    let binary = matches!(files::SAVES[form.format].2, files::Save::Png);
    let answer = window(ctx, "Save Structure", &["Close"], true, |ui| {
        grid(ui, "save", |ui| {
            let named = !form.name.is_empty();
            field(ui, "File name", &mut form.name, named);
            let before = form.format;
            combo(
                ui,
                "File format",
                &mut form.format,
                &files::SAVES.iter().map(|s| s.0).collect::<Vec<_>>(),
            );
            if before != form.format {
                (form.text, form.job) = (None, None);
            }
        });
        let ready = matches!(form.text, Some(Ok(_)));
        match &form.text {
            None => drop(ui.spinner()),
            Some(Err(e)) => drop(ui.colored_label(Color32::RED, e)),
            Some(Ok(t)) if !binary => {
                egui::ScrollArea::both().max_height(300.0).show(ui, |ui| {
                    let mut t = t.as_str();
                    let edit = egui::TextEdit::multiline(&mut t).code_editor();
                    ui.add(edit.desired_width(600.0).desired_rows(14));
                });
            }
            Some(Ok(_)) => {
                let dpi = app.settings.image_dpi();
                ui.label(format!("An image on white, at {dpi} dots per inch."));
            }
        }
        ui.horizontal(|ui| {
            copy = ui.add_enabled(ready, egui::Button::new("Copy to Clipboard")).clicked();
            write = ui.add_enabled(ready, egui::Button::new("Save to File...")).clicked();
        });
        Answer::Stay
    });
    if copy && binary {
        app.copy_image();
    } else if copy && let Some(Ok(t)) = &form.text {
        ctx.copy_text(t.clone());
    }
    if write && let Some(Ok(t)) = &form.text {
        let saved = app.save_file_dialog(&form.name, ending, form.format, t);
        return !saved && app.dialog.is_none();
    }
    answer == Answer::Stay
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_ranges() {
        assert_eq!(round("C 44.12345 H 5.0 > 12", 2), "C 44.12 H 5.00 > 12");
        assert!(range_is_valid(">0") && range_is_valid("1,3-5") && range_is_valid(""));
        assert!(!range_is_valid("x") && !range_is_valid("1-") && !range_is_valid("1,,2"));
        let charge = |t: &str| {
            let mut f = AtomForm::new(Atom::new("N", Vec2::default()), vec![0]);
            f.charge = t.into();
            f.charge()
        };
        assert_eq!([charge("+"), charge("2-"), charge("-3"), charge("")], [1, -2, -3, 0].map(Some));
        assert_eq!([charge("16"), charge("+2-"), charge("x")], [None; 3]);
    }

    #[test]
    fn every_element_has_its_own_cell() {
        let cells: BTreeSet<_> = ELEMENTS.iter().map(cell).collect();
        assert_eq!(cells.len(), 118);
        let at = |l: &str| cell(element(l).unwrap());
        assert_eq!(
            [at("C"), at("Fe"), at("Hf"), at("Pt"), at("Og")],
            [(13, 1), (7, 3), (3, 5), (9, 5), (17, 6)]
        );
    }
}
