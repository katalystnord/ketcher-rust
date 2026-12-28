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
use ketcher_core::mol;
use ketcher_core::monomers::Kinds;
use ketcher_core::scene::{Options, Scene, text_size};
use ketcher_indigo::{Action, Properties};

use crate::app::Ketcher;
use crate::app::chevron;
use crate::canvas::{self, View};
use crate::create::CreateForm;
use crate::files;
use crate::rich::Rich;
use crate::settings::{self, Settings};
use crate::theme;
use crate::view3d::{self, View3d};
use crate::worker::{Output, Purpose};

pub enum Dialog {
    Create(Box<CreateForm>),
    Atom(Box<AtomForm>),
    Bond {
        ids: Vec<Id>,
        kind: usize,
        topology: BondTopology,
        center: usize,
        query: Option<String>,
    },
    SGroup(Box<GroupForm>),
    RGroupLabel {
        atom: Option<Id>,
        at: Vec2,
        mask: u32,
    },
    RGroupFragment {
        atom: Id,
        number: Option<u32>,
    },
    Logic {
        number: u32,
        group: RGroup,
    },
    Attachment {
        atom: Id,
        primary: bool,
        secondary: bool,
    },
    Text {
        id: Option<Id>,
        at: Vec2,
        rich: Rich,
    },
    Abbreviation(Id),
    Periodic {
        kind: usize,
        chosen: Vec<&'static str>,
    },
    Extended,
    Templates(Box<TemplateForm>),
    Stereo {
        atoms: Vec<Id>,
        label: String,
    },
    Automap {
        mode: usize,
    },
    Check {
        on: [bool; 12],
        results: Option<Vec<(String, String)>>,
    },
    Values {
        values: Option<Box<Properties>>,
        decimals: [usize; 3],
    },
    Settings {
        form: Box<Settings>,
        tab: usize,
        /// What went wrong with a settings file, if anything.
        trouble: Option<String>,
    },
    View3d(Box<View3d>),
    Open {
        text: String,
        /// Place in the list of formats; the first is to find out.
        kind: usize,
    },
    /// Choose the attachment points of a bond between two monomers.
    Joint {
        ids: [Id; 2],
        names: [String; 2],
        points: [Vec<String>; 2],
        chosen: [usize; 2],
    },
    Save(SaveForm),
    About,
    SaveTemplate {
        name: String,
        /// The atom a new copy is placed by, and the bond it is joined along.
        atom: Option<Id>,
        bond: Option<Id>,
        trouble: Option<String>,
    },
    Message {
        title: String,
        text: String,
    },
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
                Dialog::Bond { kind, topology: b.topology, center, query, ids }
            }
            Request::SGroup { id, atoms } => {
                let sel = s.selection_of(&atoms);
                let group = id.and_then(|id| s.sgroups.get(id)).cloned().unwrap_or_else(|| {
                    let mut g = SGroup::new(SGroupKind::Data, atoms.into_iter().collect());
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
            Request::Joint(a, b) => Dialog::joint(s, a, b)?,
            Request::Refuse(why) => Dialog::message("Error message", why),
            // Handled by the window itself, with a file dialog.
            Request::Image(_) => return None,
        })
    }

    /// Which of the free attachment points of two monomers to bond.
    fn joint(s: &Struct, a: Id, b: Id) -> Option<Dialog> {
        let kinds = Kinds::of(s);
        let names = [a, b].map(|m| s.monomers.get(m).map(|m| m.alias.clone()));
        let [Some(first), Some(second)] = names else { return None };
        let points = [s.free_points(a, &kinds), s.free_points(b, &kinds)];
        let (ids, names) = ([a, b], [first, second]);
        Some(Dialog::Joint { ids, names, points, chosen: [0, 0] })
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
pub enum Answer {
    Stay,
    Cancel,
    Apply,
    /// The button on the left.
    Other,
}

/// A window in the middle, with everything behind it out of reach. The first
/// button is the main one; one that starts with `<` goes to the left.
pub fn window(
    ctx: &Context,
    title: &str,
    width: f32,
    buttons: &[&str],
    ready: bool,
    content: impl FnOnce(&mut Ui) -> Answer,
) -> Answer {
    let modal = egui::Modal::new(egui::Id::new(("dialog", title)))
        .backdrop_color(Color32::from_black_alpha(36))
        .frame(egui::Frame::new().fill(Color32::WHITE).corner_radius(8.0));
    let modal = modal.show(ctx, |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        let (head, _) = ui.allocate_exact_size(vec2(width, 36.0), egui::Sense::hover());
        let font = egui::FontId::proportional(14.0);
        let at = head.left_center() + vec2(12.0, 0.0);
        ui.painter().text(at, egui::Align2::LEFT_CENTER, title, font, theme::TEXT);
        let line = egui::Stroke::new(1.0, theme::DISABLED);
        ui.painter().hline(head.x_range(), head.bottom(), line);
        let cross = head.right_center() - vec2(20.0, 0.0);
        let cross = egui::Rect::from_center_size(cross, vec2(24.0, 24.0));
        let close = ui.interact(cross, ui.id().with("close"), egui::Sense::click());
        close.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Close window")
        });
        if close.hovered() {
            ui.painter().rect_filled(cross, 4.0, theme::LIGHT);
        }
        theme::paint_icon(ui, "close", cross.shrink(2.0), Color32::BLACK);

        let body = egui::Frame::new().inner_margin(egui::Margin::same(12));
        let mut answer = body
            .show(ui, |ui| {
                ui.set_width(width - 24.0);
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.spacing_mut().text_edit_width = f32::INFINITY;
                content(ui)
            })
            .inner;
        let foot = egui::Margin { left: 12, right: 12, top: 4, bottom: 12 };
        egui::Frame::new().inner_margin(foot).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_width(width - 24.0);
                for name in buttons.iter().filter_map(|b| b.strip_prefix('<')) {
                    if theme::button(ui, name, false, ready).clicked() {
                        answer = Answer::Other;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (i, b) in buttons.iter().filter(|b| !b.starts_with('<')).enumerate() {
                        let applies = i == 0 && *b != "Close";
                        if theme::button(ui, b, i == 0, ready || !applies).clicked() {
                            answer = if applies { Answer::Apply } else { Answer::Cancel };
                        }
                    }
                });
            });
        });
        if close.clicked() { Answer::Cancel } else { answer }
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

/// Width for a field: a column of a grid, or the whole line below its label.
fn wide(ui: &Ui) -> f32 {
    let width = ui.spacing().text_edit_width;
    if width.is_finite() { width } else { ui.available_width() }
}

const APPLY: &[&str] = &["Apply", "Cancel"];

fn row<T>(ui: &mut Ui, label: &str, content: impl FnOnce(&mut Ui) -> T) -> T {
    let l = ui.label(label);
    let out = ui.scope(content);
    out.response.labelled_by(l.id);
    ui.end_row();
    out.inner
}

pub fn field(ui: &mut Ui, label: &str, text: &mut String, valid: bool) {
    let l = ui.label(label);
    outlined(ui, valid, |ui| {
        let width = wide(ui);
        ui.add(theme::line(text).desired_width(width)).labelled_by(l.id);
    });
    ui.end_row();
}

/// Show fields with a wrong value in red.
pub fn outlined(ui: &mut Ui, valid: bool, content: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        if !valid {
            let w = &mut ui.visuals_mut().widgets;
            for look in [&mut w.inactive, &mut w.hovered, &mut w.active] {
                look.bg_stroke.color = theme::ERROR;
            }
            ui.visuals_mut().selection.stroke.color = theme::ERROR;
        }
        content(ui);
    });
}

pub fn combo<T: AsRef<str>>(ui: &mut Ui, label: &str, value: &mut usize, names: &[T]) {
    let l = ui.label(label);
    let width = wide(ui);
    egui::ComboBox::from_id_salt(label)
        .width(width)
        .icon(|ui, rect, look, open| chevron(ui, rect.center(), open, look.fg_stroke.color))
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

pub fn grid<T>(ui: &mut Ui, id: &str, content: impl FnOnce(&mut Ui) -> T) -> T {
    let rows = egui::Grid::new(id).num_columns(2).spacing([12.0, 7.0]);
    rows.show(ui, |ui| {
        ui.spacing_mut().text_edit_width = 170.0;
        content(ui)
    })
    .inner
}

fn query_field(ui: &mut Ui, query: &mut Option<String>, start: impl FnOnce() -> String) -> bool {
    let mut on = query.is_some();
    if theme::check(ui, &mut on, "Custom Query").changed() {
        *query = on.then(start);
    }
    let Some(q) = query else { return true };
    let width = ui.available_width();
    ui.add(theme::line(q).desired_width(width));
    let fine = !q.trim().is_empty() && !q.contains(' ') && q.len() <= QUERY_LENGTH;
    if !fine {
        let text = format!("1 to {QUERY_LENGTH} characters, without spaces");
        ui.colored_label(theme::ERROR, text);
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
        Dialog::RGroupFragment { atom, number } => {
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
        Dialog::Logic { number, group } => {
            let fine = range_is_valid(&group.range);
            let others: Vec<u32> =
                app.editor.doc.rgroups.keys().copied().filter(|n| n != number).collect();
            let answer = window(ctx, "R-Group Logic Condition", 330.0, APPLY, fine, |ui| {
                grid(ui, "logic", |ui| {
                    field(ui, "Occurrence", &mut group.range, fine);
                    row(ui, "RestH", |ui| theme::check(ui, &mut group.resth, ""));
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
        Dialog::Joint { ids, names, points, chosen } => {
            let answer = window(
                ctx,
                "Select Attachment Points",
                340.0,
                &["Connect", "Cancel"],
                true,
                |ui| {
                    ui.columns(2, |ui| {
                        for (i, ui) in ui.iter_mut().enumerate() {
                            ui.label(theme::bold(&names[i]));
                            for (n, p) in points[i].iter().enumerate() {
                                if theme::radio(ui, chosen[i] == n, p).clicked() {
                                    chosen[i] = n;
                                }
                            }
                        }
                    });
                    Answer::Stay
                },
            );
            if answer == Answer::Apply {
                let end = |i: usize| (ids[i], points[i][chosen[i]].as_str());
                app.editor.edit(|s| {
                    s.add_link(end(0), end(1), false);
                });
            }
            answer == Answer::Stay
        }
        Dialog::Text { id, at, rich } => text_editor(app, ctx, *id, *at, rich),
        Dialog::Abbreviation(group) => {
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
        Dialog::Periodic { kind, chosen } => periodic(app, ctx, kind, chosen),
        Dialog::Extended => {
            let mut picked = None;
            let answer = window(ctx, "Extended Table", 390.0, &["Close"], true, |ui| {
                picked = generics_table(ui);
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
            let answer =
                window(ctx, "Enhanced Stereochemistry", 300.0, APPLY, !label.is_empty(), |ui| {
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
        Dialog::Automap { mode } => {
            let answer = window(ctx, "Reaction Auto-Mapping", 300.0, APPLY, true, |ui| {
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
        Dialog::Values { values, decimals } => {
            let answer = window(ctx, "Calculated Values", 260.0, &["Close"], true, |ui| {
                let Some(v) = values else {
                    ui.spinner();
                    return Answer::Stay;
                };
                let mut line = |label: &str, text: &str, places: Option<usize>, rows: usize| {
                    ui.label(format!("{label}:"));
                    ui.horizontal(|ui| {
                        let mut shown =
                            places.map_or(text.to_string(), |i| round(text, decimals[i]));
                        let whole = places.is_none() || rows > 1;
                        let width = if whole { 236.0 } else { 170.0 };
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
                Answer::Stay
            });
            answer == Answer::Stay
        }
        Dialog::Settings { form, tab, trouble } => {
            let answer = window(ctx, "Settings", 520.0, APPLY, true, |ui| {
                settings_form(ui, form, tab, trouble);
                Answer::Stay
            });
            if answer == Answer::Apply {
                app.apply_settings((**form).clone());
            }
            answer == Answer::Stay
        }
        Dialog::Open { text, kind } => {
            let mut from_file = false;
            let buttons = &["Add to Canvas", "Cancel", "<Open as New Project"];
            let answer =
                window(ctx, "Open Structure", 520.0, buttons, !text.trim().is_empty(), |ui| {
                    from_file = theme::button(ui, "Open from File...", false, true).clicked();
                    ui.label("or paste text: SMILES, InChI, Molfile, KET, HELM and others");
                    combo(ui, "Format", kind, &files::OPENS.map(|o| o.0));
                    egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                        let edit = egui::TextEdit::multiline(text).code_editor();
                        ui.add(edit.desired_width(496.0).desired_rows(12));
                    });
                    Answer::Stay
                });
            let new = answer == Answer::Other;
            if from_file {
                app.open_file_dialog();
                return;
            }
            if new || answer == Answer::Apply {
                let purpose = if new { Purpose::Open } else { Purpose::Insert };
                match files::OPENS[*kind].1 {
                    None => app.read(text.as_bytes(), purpose),
                    Some(input) => app.read_as(text.trim().into(), input, purpose),
                }
            }
            // Reading may have put up a message.
            if app.dialog.is_some() {
                return;
            }
            answer == Answer::Stay && !new
        }
        Dialog::Create(form) => form.show(app, ctx),
        Dialog::Save(form) => save(app, ctx, form),
        Dialog::View3d(view) => {
            let space = ctx.content_rect().size() * vec2(0.6, 0.6);
            let look = app.settings.look_3d();
            let answer = window(ctx, "3D View", space.x + 24.0, &["Apply", "Cancel"], true, |ui| {
                let sense = egui::Sense::click_and_drag();
                let (rect, r) = ui.allocate_exact_size(space, sense);
                r.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "3D structure")
                });
                view.handle(&r);
                view.paint(&ui.painter_at(rect), rect, &app.editor.doc, look);
                let text = "Stereocenters can be changed after the strong 3D rotation";
                ui.colored_label(theme::GRAY, text);
                Answer::Stay
            });
            if answer == Answer::Apply {
                app.editor.edit(|s| view.apply(s));
            }
            answer == Answer::Stay
        }
        Dialog::About => {
            let answer = window(ctx, "About", 320.0, &["Close"], true, |ui| {
                ui.label(theme::bold("Ketcher in Rust").size(18.0));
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
        Dialog::SaveTemplate { name, atom, bond, trouble } => {
            let ready = !name.trim().is_empty();
            let buttons = &["Save", "Cancel"];
            let mol = app.editor.doc.clone();
            let options = Options { stereo_flags: false, ..Options::default() };
            let scene = Scene::new(&mol, &options);
            let answer = window(ctx, "Save to Templates", 420.0, buttons, ready, |ui| {
                grid(ui, "save-template", |ui| {
                    field(ui, "Template name", name, ready);
                });
                ui.label("Click an atom to place new copies by, and a bond to join them along.");
                attachment_picture(ui, app, &mol, &scene, &options, atom, bond);
                if let Some(e) = &trouble {
                    ui.colored_label(theme::ERROR, e.as_str());
                }
                ui.label("It goes in the structure library, under Template Library.");
                Answer::Stay
            });
            if answer != Answer::Apply {
                answer == Answer::Stay
            } else {
                match app.libraries.keep(name, &mol, *atom, *bond) {
                    Ok(()) => {
                        let text = format!("\"{}\" is in the structure library now.", name.trim());
                        app.say("Save to Templates", text);
                        false
                    }
                    Err(e) => {
                        *trouble = Some(e);
                        true
                    }
                }
            }
        }
        Dialog::Message { title, text } => {
            let answer = window(ctx, title, 420.0, &["Close"], true, |ui| {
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

// ---- S-groups ----

impl GroupForm {
    fn show(&mut self, app: &mut Ketcher, ctx: &Context) -> bool {
        let g = &mut self.group;
        let ready = match g.kind {
            SGroupKind::Data => !g.field_name.is_empty() && !g.field_value.is_empty(),
            SGroupKind::Sru => !g.subscript.trim().is_empty() && !g.subscript.contains('"'),
            SGroupKind::Superatom => !g.name.trim().is_empty(),
            _ => true,
        };
        let problem = &self.problem;
        let answer = window(ctx, "S-Group Properties", 300.0, APPLY, ready, |ui| {
            let mut kind = GROUP_KINDS.iter().position(|k| k.0 == g.kind).unwrap_or(0);
            let before = kind;
            combo(ui, "Type", &mut kind, &GROUP_KINDS.each_ref().map(|k| k.1));
            if kind != before {
                let fresh = SGroup::new(GROUP_KINDS[kind].0.clone(), g.atoms.clone());
                *g = SGroup { context: g.context.take(), absolute: g.absolute, ..fresh };
                match g.kind {
                    SGroupKind::Multiple => g.mul = Some(1),
                    SGroupKind::Superatom => g.expanded = Some(true),
                    SGroupKind::NucleotideComponent => g.class = Some("SUGAR".into()),
                    _ => {}
                }
            }
            Self::fields(ui, g);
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
                field(ui, "Polymer label", &mut g.subscript, fine);
                pattern(ui, &mut g.connectivity);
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

/// A text field with a list of usual values beside it.
fn suggest(ui: &mut Ui, label: &str, text: &mut String, all: &[&str]) {
    let l = ui.label(label);
    ui.horizontal(|ui| {
        let width = ui.available_width() - if all.is_empty() { 0.0 } else { 36.0 };
        outlined(ui, !text.is_empty(), |ui| {
            ui.add(theme::line(text).desired_width(width)).labelled_by(l.id);
        });
        if !all.is_empty() {
            let r = ui.add(egui::Button::new("").min_size(vec2(28.0, 24.0)));
            chevron(ui, r.rect.center(), false, theme::TEXT);
            egui::Popup::menu(&r).show(|ui| {
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for v in all {
                        if ui.selectable_label(text == v, *v).clicked() {
                            *text = v.to_string();
                        }
                    }
                });
            });
        }
    });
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
    let answer = window(ctx, "Text Editor", 420.0, APPLY, true, |ui| {
        ui.horizontal(|ui| {
            let next = rich.next.clone();
            let button = |ui: &mut Ui, icon: &str, name: &str, on: bool| {
                theme::icon_button(ui, icon, name, on).clicked()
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

/// Titles of the extended table, with their places in the window.
const TITLES: [(&str, f32, f32); 9] = [
    ("Atom Generics", 0.0, 7.0),
    ("Special Nodes", 193.0, 7.0),
    ("Group Generics", 0.0, 121.0),
    ("Acyclic", 0.0, 179.0),
    ("Cyclic", 193.0, 179.0),
    ("Acyclic Carbo", 6.0, 233.0),
    ("Cyclic Carbo", 199.0, 233.0),
    ("Acyclic Hetero", 6.0, 333.0),
    ("Cyclic Hetero", 199.0, 333.0),
];
/// Its buttons: place, note, whether that is above, and labels.
type Generics = (f32, f32, &'static str, bool, &'static [&'static str]);
const BUTTONS: [Generics; 22] = [
    (0.0, 18.0, "any atom", false, &["A", "AH"]),
    (78.0, 18.0, "except C or H", false, &["Q", "QH"]),
    (0.0, 64.0, "any metal", false, &["M", "MH"]),
    (78.0, 64.0, "any halogen", false, &["X", "XH"]),
    (193.0, 18.0, "", false, &["H+", "D", "T"]),
    (193.0, 46.0, "", false, &["R", "Pol", "*"]),
    (0.0, 132.0, "", false, &["G", "GH"]),
    (78.0, 132.0, "", false, &["G*", "GH*"]),
    (0.0, 190.0, "", false, &["ACY", "ACH"]),
    (193.0, 190.0, "", false, &["CYC", "CYH"]),
    (281.0, 190.0, "no carbon", true, &["CXX", "CXH"]),
    (6.0, 244.0, "", false, &["ABC", "ABH"]),
    (94.0, 244.0, "alkynyl", true, &["AYL", "AYH"]),
    (6.0, 290.0, "alkyl", true, &["ALK", "ALH"]),
    (94.0, 290.0, "alkenyl", true, &["AEL", "AEH"]),
    (199.0, 244.0, "", false, &["CBC", "CBH"]),
    (287.0, 244.0, "aryl", true, &["ARY", "ARH"]),
    (199.0, 290.0, "cycloalkyl", true, &["CAL", "CAH"]),
    (287.0, 290.0, "cycloalkenyl", true, &["CEL", "CEH"]),
    (6.0, 344.0, "", false, &["AHC", "AHH"]),
    (94.0, 344.0, "", false, &["AOX", "AOH"]),
    (199.0, 344.0, "", false, &["CHC", "CHH"]),
];
const HETERO_ARYL: Generics = (287.0, 344.0, "hetero aryl", true, &["HAR", "HAH"]);

fn generics_table(ui: &mut Ui) -> Option<&'static str> {
    let (area, _) = ui.allocate_exact_size(vec2(366.0, 374.0), egui::Sense::hover());
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(area));
    ui.spacing_mut().button_padding = vec2(0.0, 0.0);
    let p = ui.painter().clone();
    let line = egui::Stroke::new(1.0, theme::LINE);
    let lines = |points: &[(f32, f32)]| {
        p.line(points.iter().map(|(x, y)| area.min + vec2(*x, *y)).collect(), line);
    };
    // Group generics are acyclic or cyclic, and those carbo or hetero.
    lines(&[(14.0, 158.0), (14.0, 163.0), (202.0, 163.0), (202.0, 169.0)]);
    lines(&[(14.0, 163.0), (14.0, 169.0)]);
    for x in [0.0, 193.0] {
        lines(&[(x, 218.0), (x, 333.0), (x + 4.0, 333.0)]);
        lines(&[(x, 233.0), (x + 4.0, 233.0)]);
    }
    let bold = egui::FontFamily::Name("canvas-bold".into());
    for (text, x, y) in TITLES {
        let ink = if y > 200.0 { theme::GRAY } else { theme::TEXT };
        let font = egui::FontId::new(12.0, bold.clone());
        p.text(area.min + vec2(x, y), egui::Align2::LEFT_CENTER, text, font, ink);
    }
    let mut picked = None;
    for (x, y, note, above, labels) in BUTTONS.into_iter().chain([HETERO_ARYL]) {
        let mut at = area.min + vec2(x, y);
        for label in labels {
            let narrow =
                matches!(*label, "A" | "Q" | "M" | "X" | "H+" | "D" | "R" | "Pol" | "G" | "G*");
            let size = vec2(if narrow { 26.0 } else { 36.0 }, 24.0);
            let font = egui::FontId::proportional(14.0);
            let b = egui::Button::new(RichText::new(*label).font(font).color(theme::GRAY));
            let b = b.stroke(egui::Stroke::new(1.0, theme::GRAY)).min_size(size);
            let r = ui.place(egui::Rect::from_min_size(at, size), b);
            let about = GENERICS.iter().flat_map(|g| g.items).find(|i| i.0 == *label);
            if r.on_hover_text(about.map_or("", |a| a.1)).clicked() {
                picked = Some(*label);
            }
            at.x += size.x + 4.0;
        }
        let middle = (area.left() + x + at.x - 4.0) / 2.0;
        let y = area.top() + if above { y - 8.0 } else { y + 31.0 };
        let font = egui::FontId::proportional(10.0);
        p.text(egui::pos2(middle, y), egui::Align2::CENTER_CENTER, note, font, theme::FAINT);
    }
    picked
}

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
        "alkali" => 0xffa2a5,
        "alkaline-earth" => 0xffe0b5,
        "transition" => 0xffd2d4,
        "post-transition" => 0xc5c5c5,
        "metalloid" => 0xe2e2be,
        "other-nonmetal" => 0xe8ff94,
        "halogen" => 0xfffea6,
        "noble" => 0xc2ffff,
        "lanthanide" => 0xf4c8f4,
        "actinide" => 0xfd98cb,
        _ => 0xe8e8e8,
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
    let answer =
        window(ctx, "Periodic Table", 520.0, &["Add", "Cancel"], !chosen.is_empty(), |ui| {
            let size = vec2(24.0, 24.0);
            let (area, _) = ui.allocate_exact_size(vec2(496.0, 262.0), egui::Sense::hover());
            let place = |x: usize, y: usize| {
                area.min + vec2(19.0 + 27.0 * x as f32, 20.0 + 27.0 * y as f32)
            };
            let small = egui::FontId::proportional(8.0);
            let middle = egui::Align2::CENTER_CENTER;
            for x in 0..18 {
                let at = place(x, 0) + vec2(12.0, -12.0);
                ui.painter().text(at, middle, (x + 1).to_string(), small.clone(), theme::FAINT);
            }
            for y in 0..7 {
                let at = place(0, y) + vec2(-12.0, 10.0);
                ui.painter().text(at, middle, (y + 1).to_string(), small.clone(), theme::FAINT);
            }
            for (x, y, stars) in [(2, 5, "*"), (2, 6, "**"), (1, 7, "*"), (1, 8, "**")] {
                let at = place(x, y) + vec2(12.0, 10.0);
                ui.painter().text(at, middle, stars, small.clone(), theme::FAINT);
            }
            for e in &ELEMENTS {
                // The two rows below the table follow it without a gap.
                let (x, y) = cell(e);
                let at = place(x, y.min(7) + y.saturating_sub(8));
                let on = chosen.contains(&e.label);
                let ink = if on { Color32::WHITE } else { theme::GRAY };
                let fill = if on { theme::GRAY } else { shade(e.kind) };
                let b =
                    egui::Button::new("").fill(fill).stroke(egui::Stroke::NONE).corner_radius(3.0);
                let r = ui.place(egui::Rect::from_min_size(at, size), b);
                r.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, e.label)
                });
                if r.hovered() {
                    let line = egui::Stroke::new(1.0, theme::LINE_HOVER);
                    ui.painter().rect_stroke(r.rect, 3.0, line, egui::StrokeKind::Outside);
                }
                let p = ui.painter();
                p.text(
                    at + vec2(12.0, 15.0),
                    middle,
                    e.label,
                    egui::FontId::proportional(12.0),
                    ink,
                );
                let font = egui::FontId::proportional(6.0);
                let corner = egui::Align2::RIGHT_TOP;
                p.text(at + vec2(22.0, 2.0), corner, e.number.to_string(), font, ink);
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
            ui.horizontal(|ui| {
                for (i, name) in ["Single", "List", "Not List"].into_iter().enumerate() {
                    if theme::radio(ui, *kind == i, name).clicked() {
                        *kind = i;
                        if i == 0 {
                            chosen.truncate(1);
                        }
                    }
                }
                if *kind > 0 {
                    ui.label(chosen.join(", "));
                }
            });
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
    /// The templates the user has saved, as the file they are kept in.
    own: String,
}

impl Libraries {
    pub fn get(&mut self, tab: usize) -> &[Rc<Template>] {
        let own = self.own.clone();
        self.all.entry(tab).or_insert_with(|| {
            let mut all = library::read(
                [library::STRUCTURES, library::FUNCTIONAL_GROUPS, library::SALTS_AND_SOLVENTS][tab],
            );
            // The user's own go in the first tab, as their own group.
            if tab == 0 {
                all.extend(library::read(&own));
            }
            all
        })
    }

    /// The templates the user has saved, as a file.
    pub fn own(&self) -> &str {
        &self.own
    }

    /// Take them back from a file, at the start.
    pub fn restore(&mut self, text: String) {
        self.own = text;
        self.forget();
    }

    /// Keep one more, under a name of the user's choosing, placed by an atom
    /// and joined along a bond if the user picked them.
    pub fn keep(
        &mut self,
        name: &str,
        mol: &Struct,
        atom: Option<Id>,
        bond: Option<Id>,
    ) -> Result<(), String> {
        let mut text = mol::write(mol).map_err(|e| e.to_string())?;
        // The first line of a molfile is its name.
        let rest = text.find('\n').map(|i| text.split_off(i)).unwrap_or_default();
        text = name.trim().to_string() + &rest;
        // A molfile numbers its atoms and bonds in the order they are written.
        let place =
            |want: Id, ids: Vec<Id>| ids.iter().position(|id| *id == want).map(|i| i.to_string());
        let mut props = Vec::new();
        if let Some(i) = atom.and_then(|a| place(a, mol.atoms.ids().collect())) {
            props.push(("atomid".to_string(), i));
        }
        if let Some(i) = bond.and_then(|b| place(b, mol.bonds.ids().collect())) {
            props.push(("bondid".to_string(), i));
        }
        let record = mol::SdfRecord { molfile: text, props };
        self.own += &mol::write_sdf(&[record]);
        self.forget();
        Ok(())
    }

    /// Read the libraries again, next time they are asked for.
    fn forget(&mut self) {
        self.all.clear();
        self.scenes.clear();
    }

    fn drawing(&mut self, tab: usize, i: usize, o: &Options) -> &(Struct, Scene) {
        let mol = self.get(tab)[i].mol.clone();
        self.scenes.entry((tab, i)).or_insert_with(|| {
            let mut mol = mol;
            // Show the structure behind the abbreviation.
            mol.sgroups.retain(|_, g| g.kind != SGroupKind::Superatom);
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
        let answer = window(ctx, "Structure Library", 564.0, &["Close"], true, |ui| {
            let height = (ctx.content_rect().height() - 260.0).clamp(120.0, 420.0);
            let hint = "      Search by elements...";
            let field =
                theme::line(&mut self.search).hint_text(hint).background_color(theme::LIGHT);
            let r = ui.add(field.desired_width(540.0));
            if self.search.is_empty() {
                let at = r.rect.left_center() + vec2(16.0, 0.0);
                let glass = egui::Rect::from_center_size(at, vec2(18.0, 18.0));
                theme::paint_icon(ui, "search", glass, theme::PRIMARY);
            }
            let names = ["Template Library", "Functional Groups", "Salts and Solvents"];
            theme::tabs(ui, &mut self.tab, &names);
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
            let scroll = egui::ScrollArea::vertical().id_salt(tab).auto_shrink(false);
            scroll.min_scrolled_height(height).max_height(height).show(ui, |ui| {
                if groups.is_empty() {
                    ui.label("Nothing found");
                }
                let single = groups.len() == 1;
                for (name, items) in &groups {
                    if !single && !library_group(ui, name, items.len(), !wanted.is_empty()) {
                        continue;
                    }
                    ui.horizontal_wrapped(|ui| {
                        for i in items {
                            if template_cell(ui, app, tab, *i) {
                                picked = Some(*i);
                            }
                        }
                    });
                }
            });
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

/// The line of a group of templates; says whether the group is open.
fn library_group(ui: &mut Ui, name: &str, count: usize, search: bool) -> bool {
    let id = ui.id().with(("group", name));
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let size = vec2(ui.available_width(), 34.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let name = name.replace("alpha-", "\u{3b1}-").replace("beta-", "\u{3b2}-");
    let text = format!("{name} ({count})");
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, open, &text));
    if r.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    open |= search;
    let p = ui.painter();
    if r.hovered() {
        p.rect_filled(rect, 0.0, theme::LIGHT);
    }
    p.hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, theme::LINE));
    let at = rect.left_center();
    chevron(ui, at + vec2(12.0, 0.0), open, theme::TEXT);
    // A folder.
    let c = at + vec2(38.0, 0.0);
    let corners = [(-8.0, 6.0), (-8.0, -6.0), (-2.0, -6.0), (0.0, -4.0), (8.0, -4.0), (8.0, 6.0)];
    let corners = corners.map(|(x, y)| c + vec2(x, y)).to_vec();
    p.add(egui::Shape::closed_line(corners, egui::Stroke::new(1.5, theme::TEXT)));
    let font = egui::FontId::proportional(14.0);
    p.text(at + vec2(56.0, 0.0), egui::Align2::LEFT_CENTER, text, font, theme::TEXT);
    open
}

/// The structure, with the atom new copies are placed by and the bond they
/// are joined along; either can be clicked.
fn attachment_picture(
    ui: &mut Ui,
    app: &mut Ketcher,
    mol: &Struct,
    scene: &Scene,
    o: &Options,
    atom: &mut Option<Id>,
    bond: &mut Option<Id>,
) {
    let (rect, r) = ui.allocate_exact_size(vec2(388.0, 220.0), egui::Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let stroke = egui::Stroke::new(1.0, theme::LINE);
    ui.painter().rect(rect, 4.0, Color32::WHITE, stroke, egui::StrokeKind::Inside);
    let bounds = scene.bounds().unwrap_or(Rect::centered(v2(0.0, 0.0), 1.0, 1.0));
    let view = View::fit(bounds, rect.shrink(12.0), 1.0);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let at = |p: Vec2| view.pos(p * o.scale);
    // What has been chosen, under the structure's own lines.
    let chosen = theme::PRIMARY.gamma_multiply(0.45);
    if let Some(b) = bond.and_then(|b| mol.bonds.get(b)) {
        let (p1, p2) = (at(mol.pos(b.begin)), at(mol.pos(b.end)));
        painter.line_segment([p1, p2], egui::Stroke::new(7.0, chosen));
    }
    if let Some(a) = atom.filter(|a| mol.atoms.contains(*a)) {
        painter.circle_filled(at(mol.pos(a)), 8.0, chosen);
    }
    canvas::paint(&painter, &view, scene, mol, &mut app.pictures, 1.0);
    // Clicking picks whichever is nearer, an atom or a bond.
    let Some(p) = r.interact_pointer_pos().filter(|_| r.clicked()) else { return };
    let p = view.back(p) * (1.0 / o.scale);
    let near_atom = mol.atoms.iter().map(|(id, a)| (a.pos.dist(p), id));
    let near_atom = near_atom.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(d, _)| *d < 0.6);
    let near_bond = mol.bonds.iter().map(|(id, b)| {
        (ketcher_core::geom::dist_to_segment(p, mol.pos(b.begin), mol.pos(b.end)), id)
    });
    let near_bond = near_bond.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(d, _)| *d < 0.3);
    match (near_atom, near_bond) {
        (Some((da, a)), Some((db, _))) if da <= db => *atom = Some(a),
        (_, Some((_, b))) => *bond = Some(b),
        (Some((_, a)), None) => *atom = Some(a),
        (None, None) => {}
    }
}

fn template_cell(ui: &mut Ui, app: &mut Ketcher, tab: usize, i: usize) -> bool {
    let name = app.libraries.get(tab)[i].name.clone();
    let (rect, r) = ui.allocate_exact_size(vec2(122.0, 118.0), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
    if !ui.is_rect_visible(rect) {
        return false;
    }
    let line = if r.hovered() { theme::LINE_HOVER } else { theme::LINE };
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

fn settings_form(ui: &mut Ui, s: &mut Settings, tab: &mut usize, trouble: &mut Option<String>) {
    let names =
        ["General", "Stereochemistry", "Atoms", "Bonds", "Calculations", "3D Viewer", "Debugging"];
    theme::tabs(ui, tab, &names);
    ui.add_space(6.0);
    let flag =
        |ui: &mut Ui, label: &str, v: &mut bool| drop(row(ui, label, |ui| theme::check(ui, v, "")));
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
            5 => {
                combo(ui, "Display mode", &mut s.mode_3d, &view3d::MODES);
                combo(ui, "Background color", &mut s.theme_3d, &view3d::THEMES);
                combo(ui, "Label coloring", &mut s.labels_3d, &view3d::LABELS);
            }
            _ => {
                flag(ui, "Show atom Ids", &mut s.atom_ids);
                flag(ui, "Show bonds Ids", &mut s.bond_ids);
            }
        });
    });
    ui.horizontal(|ui| {
        if theme::button(ui, "Set ACS Settings", false, true).clicked() {
            s.set_acs();
        }
        if theme::button(ui, "Reset to Default", false, true).clicked() {
            *s = Settings::default();
        }
        if theme::button(ui, "Save Settings...", false, true).clicked() {
            *trouble = save_settings(s).err();
        }
        if theme::button(ui, "Load Settings...", false, true).clicked() {
            *trouble = load_settings(s).err();
        }
    });
    if let Some(why) = trouble {
        ui.label(egui::RichText::new(why.clone()).color(theme::ERROR));
    }
}

/// Write the settings where the user says. Nothing happens if they say nowhere.
fn save_settings(s: &Settings) -> Result<(), String> {
    let picked = rfd::FileDialog::new()
        .set_file_name("ketcher-settings.json")
        .add_filter("Settings", &["json"])
        .save_file();
    let Some(path) = picked else { return Ok(()) };
    std::fs::write(&path, s.to_file()).map_err(|e| format!("{}: {e}", path.display()))
}

/// Read settings from a file of Ketcher's, or one of ours.
fn load_settings(s: &mut Settings) -> Result<(), String> {
    let picked = rfd::FileDialog::new().add_filter("Settings", &["json"]).pick_file();
    let Some(path) = picked else { return Ok(()) };
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    s.from_file(&text)
}

// ---- saving ----

fn save(app: &mut Ketcher, ctx: &Context, form: &mut SaveForm) -> bool {
    if form.text.is_none() && form.job.is_none() {
        app.start_preview(form);
    }
    let ready = matches!(form.text, Some(Ok(_)));
    // A template is one structure, drawn out: not a reaction, and not empty.
    let doc = &app.editor.doc;
    let keepable = !doc.atoms.is_empty() && !doc.is_reaction();
    let mut to_templates = false;
    let buttons = &["Save to File...", "Cancel", "<Copy to Clipboard"];
    let ending = files::ending(form.format, app.editor.doc.is_reaction());
    let binary = matches!(files::SAVES[form.format].2, files::Save::Png);
    let answer = window(ctx, "Save Structure", 560.0, buttons, ready, |ui| {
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
        match &form.text {
            None => drop(ui.spinner()),
            Some(Err(e)) => drop(ui.colored_label(theme::ERROR, e)),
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
        if theme::button(ui, "Save to Templates", false, keepable).clicked() && keepable {
            to_templates = true;
        }
        Answer::Stay
    });
    if to_templates {
        let name = form.name.clone();
        let one = Dialog::SaveTemplate { name, atom: None, bond: None, trouble: None };
        app.dialog = Some(one);
        return false;
    }
    let (copy, write) = (answer == Answer::Other, answer == Answer::Apply);
    if copy && binary {
        app.copy_image();
    } else if copy && let Some(Ok(t)) = &form.text {
        ctx.copy_text(t.clone());
    }
    if write && let Some(Ok(t)) = &form.text {
        let saved = app.save_file_dialog(&form.name, ending, form.format, t);
        return !saved && app.dialog.is_none();
    }
    answer != Answer::Cancel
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
