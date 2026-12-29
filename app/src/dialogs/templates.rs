//! The structure library, and saving to it.

use std::collections::{BTreeMap, HashMap};

use egui::{Color32, Context, Ui, vec2};
use ketcher_core::edit::Template;
use ketcher_core::editor::Tool;
use ketcher_core::geom::{Rect, Vec2, v2};
use ketcher_core::model::{Id, SGroupKind, Struct};
use ketcher_core::scene::{Options, Scene};
use ketcher_core::{library, mol};
use std::rc::Rc;

use super::parts::{Answer, field, grid, window};
use crate::app::{Ketcher, chevron};
use crate::canvas::{self, View};
use crate::error::Result;
use crate::theme;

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
    ) -> Result<()> {
        let mut text = mol::write(mol)?;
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

#[derive(Default)]
pub struct TemplateForm {
    tab: usize,
    search: String,
}

impl TemplateForm {
    pub fn on_tab(tab: usize) -> TemplateForm {
        TemplateForm { tab, search: String::new() }
    }

    pub(super) fn show(&mut self, app: &mut Ketcher, ctx: &Context) -> bool {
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

pub(super) fn save_template(
    app: &mut Ketcher,
    ctx: &Context,
    name: &mut String,
    atom: &mut Option<Id>,
    bond: &mut Option<Id>,
    trouble: &mut Option<String>,
) -> bool {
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
                *trouble = Some(e.to_string());
                true
            }
        }
    }
}
