//! Every window that opens over the canvas.

mod atoms;
mod checks;
mod files;
mod groups;
mod name;
mod parts;
mod settings;
mod slides;
mod tables;
mod templates;
mod text;

use std::collections::BTreeSet;

use egui::{Context, vec2};
use ketcher_core::editor::Request;
use ketcher_core::geom::Vec2;
use ketcher_core::label;
use ketcher_core::model::{BondTopology, Id, RGroup, SGroup, SGroupKind, Struct};
use ketcher_core::monomers::{Kinds, LinkEnd};
use ketcher_core::polymer::{Chain, Unit};
use ketcher_core::scene::Item;
use ketcher_core::unroll;
use ketcher_indigo::Properties;

use crate::app::Ketcher;
use crate::chains::ChainChange;
use crate::create::CreateForm;
use crate::names::Names;
use crate::rich::Rich;
use crate::settings::Settings;
use crate::theme;
use crate::view3d::View3d;

use atoms::{AtomForm, CENTERS};
use groups::GroupForm;

pub use atoms::{BONDS, query_menu};
pub use checks::check_results;
pub use files::SaveForm;
pub use name::NameForm;
pub use parts::{Answer, combo, field, grid, outlined, window};
pub use slides::SlidesForm;
pub use templates::{Libraries, TemplateForm};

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
    /// Type what an atom is: an element or a group.
    Label {
        item: Item,
        text: String,
    },
    /// How many units of a polymer to write out.
    Unroll {
        group: Id,
        count: u32,
    },
    Values {
        values: Option<Box<Properties>>,
        names: Names,
        decimals: [usize; 3],
    },
    /// The same for polymers, with how many there are of each unit.
    Chains {
        chains: Vec<(Chain, Vec<f64>)>,
        /// Ions that belong to none of them.
        left_out: Vec<String>,
        decimals: usize,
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
        /// The bond to change, if it is there already.
        link: Option<Id>,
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
    /// Type a name, get the structure.
    Name(Box<NameForm>),
    /// The structures of a PowerPoint file.
    Slides(Box<SlidesForm>),
    /// Something to agree to before it is done.
    Confirm {
        title: String,
        text: String,
        change: Agreed,
    },
}

/// What is done once someone has agreed to it.
#[derive(Debug, Clone, PartialEq)]
pub enum Agreed {
    Chains(ChainChange),
    /// Take a preset out of the library, by its key.
    DeletePreset(String),
    /// Change all monomers of a kind, starting from the first.
    EditMonomers(Id, BTreeSet<Id>),
    Delete(ketcher_core::edit::Selection),
}

impl Dialog {
    pub fn message(title: &str, text: impl Into<String>) -> Dialog {
        Dialog::Message { title: title.into(), text: text.into() }
    }

    pub fn check() -> Dialog {
        Dialog::Check { on: [true; 12], results: None }
    }
    pub fn label(s: &Struct, item: Item) -> Dialog {
        let text = match item {
            Item::Atom(a) => s.atoms.get(a).map(label::write),
            Item::SGroup(g) => s.sgroups.get(g).map(|g| g.name.clone()),
            _ => None,
        };
        Dialog::Label { item, text: text.unwrap_or_default() }
    }
    /// Starts from the n that is drawn, if it is a number.
    pub fn unroll(s: &Struct, group: Id) -> Option<Dialog> {
        let drawn = s.sgroups.get(group)?.subscript.trim().parse().ok();
        let count = drawn.filter(|n| (1..=unroll::MOST).contains(n)).unwrap_or(3);
        Some(Dialog::Unroll { group, count })
    }
    pub fn chains(chains: Vec<Chain>, left_out: Vec<String>) -> Dialog {
        // The n that is drawn, if it is a number.
        let drawn = |u: &Unit| u.label.trim().parse().ok().filter(|n| *n > 0.0).unwrap_or(10.0);
        let with_n = |c: Chain| {
            let n = c.units.iter().map(drawn).collect();
            (c, n)
        };
        let chains = chains.into_iter().map(with_n).collect();
        Dialog::Chains { chains, left_out, decimals: 1 }
    }
    pub fn values(names: Names) -> Dialog {
        Dialog::Values { values: None, names, decimals: [3, 3, 1] }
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
            Request::SGroup { id, atoms, shape } => {
                let sel = s.selection_of(&atoms);
                let group = id.and_then(|id| s.sgroups.get(id)).cloned().unwrap_or_else(|| {
                    let mut g = SGroup::new(SGroupKind::Data, atoms.into_iter().collect());
                    g.context = Some(s.context_of(&sel).into());
                    g.absolute = Some(true);
                    g.brackets = shape;
                    g
                });
                Dialog::SGroup(Box::new(GroupForm {
                    id,
                    sel,
                    group,
                    problem: String::new(),
                    started: false,
                }))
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
            Request::Split(sel) => Dialog::Confirm {
                title: "Warning!".into(),
                text: "This action will split the attachment group into disconnected fragments. \
                       The attachment group will be removed. Do you want to continue?"
                    .into(),
                change: Agreed::Delete(sel),
            },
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
        Some(Dialog::Joint { link: None, ids, names, points, chosen: [0, 0] })
    }

    /// The same for a bond that is there, if there is a choice.
    pub fn rejoin(s: &Struct, link: Id) -> Option<Dialog> {
        let l = s.links.get(link).filter(|l| !l.is_hydrogen())?;
        let [LinkEnd::Monomer(a, p), LinkEnd::Monomer(b, q)] = &l.ends else { return None };
        let Dialog::Joint { ids, names, mut points, .. } = Dialog::joint(s, *a, *b)? else {
            return None;
        };
        if points.iter().all(Vec::is_empty) {
            return None;
        }
        let mut chosen = [0, 0];
        for (i, now) in [p, q].into_iter().enumerate() {
            points[i].push(now.clone());
            points[i].sort_by_key(|p| (p.len(), p.clone()));
            chosen[i] = points[i].iter().position(|p| p == now)?;
        }
        Some(Dialog::Joint { link: Some(link), ids, names, points, chosen })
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

/// Show the open dialog, if any, and carry out what it says.
pub fn show(app: &mut Ketcher, ctx: &Context) {
    let Some(mut dialog) = app.dialog.take() else { return };
    let stays = match &mut dialog {
        Dialog::Atom(form) => form.show(app, ctx),
        Dialog::Bond { ids, kind, topology, center, query } => {
            atoms::bond(app, ctx, ids, kind, topology, center, query)
        }
        Dialog::SGroup(form) => form.show(app, ctx),
        Dialog::RGroupLabel { atom, at, mask } => groups::rgroup_label(app, ctx, atom, at, mask),
        Dialog::RGroupFragment { atom, number } => groups::rgroup_fragment(app, ctx, atom, number),
        Dialog::Logic { number, group } => groups::logic(app, ctx, number, group),
        Dialog::Attachment { atom, primary, secondary } => {
            atoms::attachment(app, ctx, atom, primary, secondary)
        }
        Dialog::Joint { link, ids, names, points, chosen } => {
            joint(app, ctx, *link, ids, names, points, chosen)
        }
        Dialog::Text { id, at, rich } => text::text_editor(app, ctx, *id, *at, rich),
        Dialog::Abbreviation(group) => groups::abbreviation(app, ctx, group),
        Dialog::Periodic { kind, chosen } => tables::periodic(app, ctx, kind, chosen),
        Dialog::Extended => tables::extended(app, ctx),
        Dialog::Templates(form) => form.show(app, ctx),
        Dialog::Stereo { atoms, label } => atoms::stereo(app, ctx, atoms, label),
        Dialog::Automap { mode } => checks::automap(app, ctx, mode),
        Dialog::Check { on, results } => checks::check(app, ctx, on, results),
        Dialog::Label { item, text } => atoms::label(app, ctx, *item, text),
        Dialog::Unroll { group, count } => groups::unroll(app, ctx, *group, count),
        Dialog::Values { values, names, decimals } => checks::values(ctx, values, names, decimals),
        Dialog::Chains { chains, left_out, decimals } => {
            checks::chains(ctx, chains, left_out, decimals)
        }
        Dialog::Settings { form, tab, trouble } => settings::settings(app, ctx, form, tab, trouble),
        Dialog::Open { text, kind } => files::open(app, ctx, text, kind),
        Dialog::Create(form) => form.show(app, ctx),
        Dialog::Save(form) => files::save(app, ctx, form),
        Dialog::View3d(view) => view_3d(app, ctx, view),
        Dialog::About => about(app, ctx),
        Dialog::SaveTemplate { name, atom, bond, trouble } => {
            templates::save_template(app, ctx, name, atom, bond, trouble)
        }
        Dialog::Message { title, text } => message(ctx, title, text),
        Dialog::Name(form) => form.show(app, ctx),
        Dialog::Slides(form) => form.show(app, ctx),
        Dialog::Confirm { title, text, change } => {
            let answer = window(ctx, title, 420.0, &["Yes", "Cancel"], true, |ui| {
                ui.label(text.as_str());
                Answer::Stay
            });
            if answer == Answer::Apply {
                match change {
                    Agreed::Chains(change) => app.change_chains(change),
                    Agreed::Delete(sel) => {
                        app.editor.edit(|s| s.delete(sel));
                        app.editor.selection.clear();
                    }
                    Agreed::DeletePreset(key) => app.delete_preset(key),
                    Agreed::EditMonomers(first, ids) => app.edit_monomers(*first, ids.clone()),
                }
            }
            answer == Answer::Stay
        }
    };
    if stays && app.dialog.is_none() {
        app.dialog = Some(dialog);
    }
}

fn joint(
    app: &mut Ketcher,
    ctx: &Context,
    link: Option<Id>,
    ids: &mut [Id; 2],
    names: &mut [String; 2],
    points: &mut [Vec<String>; 2],
    chosen: &mut [usize; 2],
) -> bool {
    let (title, button) = match link {
        Some(_) => ("Edit Attachment Points", "Reconnect"),
        None => ("Select Attachment Points", "Connect"),
    };
    let answer = window(ctx, title, 340.0, &[button, "Cancel"], true, |ui| {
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
    });
    if answer == Answer::Apply {
        let end = |i: usize| (ids[i], points[i][chosen[i]].as_str());
        app.editor.edit(|s| match link {
            // The bond keeps whatever else its file said about it.
            Some(link) => {
                if let Some(l) = s.links.get_mut(link) {
                    l.ends = [0, 1].map(|i| LinkEnd::Monomer(end(i).0, end(i).1.into()));
                }
            }
            None => drop(s.add_link(end(0), end(1), false)),
        });
    }
    answer == Answer::Stay
}

fn view_3d(app: &mut Ketcher, ctx: &Context, view: &mut View3d) -> bool {
    let space = ctx.content_rect().size() * vec2(0.6, 0.6);
    let look = app.settings.look_3d();
    let answer = window(ctx, "3D View", space.x + 24.0, &["Apply", "Cancel"], true, |ui| {
        let sense = egui::Sense::click_and_drag();
        let (rect, r) = ui.allocate_exact_size(space, sense);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "3D structure"));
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

fn about(app: &Ketcher, ctx: &Context) -> bool {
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

fn message(ctx: &Context, title: &str, text: &str) -> bool {
    let answer = window(ctx, title, 420.0, &["Close"], true, |ui| {
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| ui.label(text));
        Answer::Stay
    });
    answer == Answer::Stay
}
