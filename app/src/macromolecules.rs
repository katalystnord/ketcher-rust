//! Macromolecules mode: the switch, the monomer library and its tools.

use std::collections::BTreeSet;
use std::rc::Rc;

use egui::{Color32, Rect, Sense, Stroke, Ui, vec2};
use ketcher_core::editor::Tool;
use ketcher_core::monomers::{Class, Entry, Library};
use ketcher_core::scene::monomer_colors;

use crate::app::{Ketcher, chevron};
use crate::canvas;
use crate::theme;

pub const WIDTH: f32 = 262.0;
const TABS: [&str; 4] = ["\u{2605}", "Peptides", "RNA", "CHEM"];
const BACK: Color32 = Color32::from_rgb(0xe1, 0xe5, 0xea);
const PRESET: Color32 = Color32::from_rgb(0xfa, 0xa5, 0x00);

/// State of the library beside the canvas.
pub struct Panel {
    search: String,
    pub tab: usize,
    is_hidden: bool,
    is_snake: bool,
    /// Section of the RNA tab that is open.
    section: usize,
    /// Keys of the favorites.
    pub favorites: BTreeSet<String>,
    card_width: f32,
    /// The one in hand.
    chosen: Option<String>,
}

impl Default for Panel {
    fn default() -> Panel {
        Panel {
            search: String::new(),
            tab: 1,
            is_hidden: false,
            is_snake: false,
            section: 0,
            favorites: BTreeSet::new(),
            card_width: 71.0,
            chosen: None,
        }
    }
}

const SECTIONS: [&str; 5] = ["Presets", "Sugars", "Bases", "Phosphates", "Nucleotides"];

/// Tab of an entry, and its section there.
fn place(e: &Entry) -> (usize, usize) {
    match e.kind.class {
        _ if e.is_preset => (2, 0),
        Class::Peptide => (1, 0),
        Class::Sugar => (2, 1),
        Class::Base => (2, 2),
        Class::Phosphate => (2, 3),
        Class::Nucleotide => (2, 4),
        Class::Chem => (3, 0),
    }
}

/// The small button that hides the library or brings it back.
fn fold(ui: &mut Ui, sign: &str, name: &str) -> egui::Response {
    let r = ui.add(egui::Button::new(sign).min_size(vec2(28.0, 24.0)));
    let kind = egui::WidgetType::Button;
    r.widget_info(|| egui::WidgetInfo::labeled(kind, true, name));
    r.on_hover_text(name)
}

/// What a card did.
enum Use {
    Take,
    Append,
    Favor,
}

impl Ketcher {
    pub fn set_macro(&mut self, ctx: &egui::Context, on: bool) {
        self.is_macro = on;
        self.editor.options.snake = self.is_snake();
        self.editor.refresh();
        self.panel.chosen = None;
        self.editor.cancel();
        self.run(ctx, "select-rectangle");
    }

    pub fn mode_menu(&mut self, ui: &mut Ui) {
        const MODES: [(&str, &str); 2] =
            [("molecules-mode", "Molecules"), ("macromolecules-mode", "Macromolecules")];
        let (icon, name) = MODES[usize::from(self.is_macro)];
        let (rect, r) = ui.allocate_exact_size(vec2(150.0, 28.0), Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Mode"));
        let ink = if r.hovered() { theme::PRIMARY_HOVER } else { theme::TEXT };
        let box_of =
            |x: f32| Rect::from_center_size(rect.left_center() + vec2(x, 0.0), vec2(20.0, 20.0));
        theme::paint_icon(ui, icon, box_of(14.0), ink);
        let left = egui::Align2::LEFT_CENTER;
        let font = egui::FontId::new(13.0, egui::FontFamily::Name("canvas-bold".into()));
        ui.painter().text(rect.left_center() + vec2(29.0, 0.0), left, name, font, ink);
        chevron(ui, rect.right_center() - vec2(10.0, 0.0), false, ink);
        let ctx = ui.ctx().clone();
        egui::Popup::menu(&r).show(|ui| {
            ui.set_width(150.0);
            for (i, (_, name)) in MODES.iter().enumerate() {
                let on = (i == 1) == self.is_macro;
                if ui.selectable_label(on, format!("{name} mode")).clicked() && !on {
                    self.set_macro(&ctx, i == 1);
                }
            }
        });
    }

    pub fn is_snake(&self) -> bool {
        self.is_macro && self.panel.is_snake
    }

    /// Lay the chains out in rows that fit the canvas.
    pub fn arrange(&mut self) {
        if self.editor.doc.monomers.is_empty() {
            return;
        }
        let per_row = self.per_row();
        self.editor.edit(|s| s.arrange_in_rows(per_row));
        self.center_soon = true;
    }

    fn per_row(&self) -> usize {
        ((self.canvas_width() / 60.0) as usize).saturating_sub(2).max(1)
    }

    /// Two buttons for how chains are laid out.
    pub fn layout_buttons(&mut self, ui: &mut Ui) {
        let snake = self.panel.is_snake;
        for (icon, name, is) in [
            ("flex-layout-mode", "Flex layout", false),
            ("snake-layout-mode", "Snake layout", true),
        ] {
            if theme::icon_button(ui, icon, name, snake == is).clicked() {
                self.panel.is_snake = is;
                self.editor.options.snake = is;
                self.editor.refresh();
                if is {
                    self.arrange();
                }
            }
        }
    }

    pub fn library_width(&self) -> f32 {
        if self.panel.is_hidden { 58.0 } else { WIDTH }
    }

    pub fn library_panel(&mut self, ui: &mut Ui) {
        if self.panel.is_hidden {
            let r = fold(ui, "\u{ab}", "Show library");
            if r.clicked() {
                self.panel.is_hidden = false;
            }
            return;
        }
        let mut used = None;
        theme::group(egui::Margin::same(0)).show(ui, |ui| {
            ui.set_min_size(ui.available_size() - vec2(0.0, 6.0));
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let field = theme::line(&mut self.panel.search);
                    let field = field.hint_text("Search by name...").background_color(theme::LIGHT);
                    ui.add(field.desired_width(ui.available_width() - 36.0));
                    let r = fold(ui, "\u{bb}", "Hide library");
                    self.panel.is_hidden = r.clicked();
                });
            });
            theme::tabs(ui, &mut self.panel.tab, &TABS);
            egui::Frame::new().fill(BACK).inner_margin(8.0).show(ui, |ui| {
                let scroll = egui::ScrollArea::vertical().id_salt(self.panel.tab);
                scroll.auto_shrink(false).show(ui, |ui| used = self.panel.cards(ui, &self.library));
            });
        });
        let Some((i, how)) = used else { return };
        let entry = &self.library.entries[i];
        let key = entry.key.clone();
        match how {
            Use::Favor => {
                if !self.panel.favorites.remove(&key) {
                    self.panel.favorites.insert(key);
                }
            }
            Use::Take => {
                let piece = self.library.piece(entry);
                self.panel.chosen = Some(key);
                self.active = "monomer".into();
                self.choose(Tool::Monomer(Rc::new(piece)));
            }
            Use::Append => {
                let piece = self.library.piece(entry);
                let is_first = self.editor.doc.is_empty();
                let rows = self.is_snake().then(|| self.per_row());
                self.editor.edit(|s| {
                    s.append(&piece, None);
                    if let Some(n) = rows {
                        s.arrange_in_rows(n);
                    }
                });
                if is_first {
                    self.center_soon = true;
                }
            }
        }
    }

    pub fn chosen_monomer_is_stale(&mut self) {
        if !matches!(self.editor.tool, Tool::Monomer(_)) {
            self.panel.chosen = None;
        }
    }
}

impl Panel {
    fn cards(&mut self, ui: &mut Ui, library: &Library) -> Option<(usize, Use)> {
        self.card_width = ((ui.available_width() - 8.0) / 3.0).floor();
        let wanted = self.search.trim().to_lowercase();
        let all = library.entries.iter().enumerate();
        let found: Vec<(usize, &Entry)> = all
            .filter(|(_, e)| match self.tab {
                0 => self.favorites.contains(&e.key),
                t => place(e).0 == t,
            })
            .filter(|(_, e)| {
                e.alias.to_lowercase().contains(&wanted)
                    || e.kind.name.to_lowercase().contains(&wanted)
            })
            .collect();
        if found.is_empty() {
            let text = if self.tab == 0 && wanted.is_empty() {
                "Click the star of a monomer to keep it here."
            } else {
                "Nothing found"
            };
            ui.label(text);
        }
        if self.tab != 2 {
            return self.groups(ui, &found);
        }
        let mut used = None;
        for (n, name) in SECTIONS.iter().enumerate() {
            let part: Vec<_> = found.iter().copied().filter(|(_, e)| place(e).1 == n).collect();
            if part.is_empty() {
                continue;
            }
            let open = self.section == n || !wanted.is_empty();
            let (rect, r) =
                ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
            let text = format!("{name} ({})", part.len());
            r.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, open, &text)
            });
            ui.painter().rect_filled(rect, 4.0, Color32::WHITE);
            let at = rect.left_center();
            chevron(ui, at + vec2(12.0, 0.0), open, theme::TEXT);
            let font = egui::FontId::proportional(13.0);
            let left = egui::Align2::LEFT_CENTER;
            ui.painter().text(at + vec2(24.0, 0.0), left, text, font, theme::TEXT);
            if r.clicked() {
                self.section = if self.section == n { SECTIONS.len() } else { n };
            }
            if open {
                used = self.groups(ui, &part).or(used);
            }
        }
        used
    }

    /// Cards under the letter of the natural monomer they come from.
    fn groups(&self, ui: &mut Ui, found: &[(usize, &Entry)]) -> Option<(usize, Use)> {
        let mut used = None;
        for part in found.chunk_by(|a, b| a.1.kind.analog == b.1.kind.analog) {
            let letter = &part[0].1.kind.analog;
            // Sugars and phosphates all come from one.
            if !letter.is_empty() && matches!(part[0].1.kind.class, Class::Peptide | Class::Base) {
                ui.label(letter);
            }
            for row in part.chunks(3) {
                ui.horizontal(|ui| {
                    for (i, e) in row {
                        if let Some(how) = self.card(ui, e) {
                            used = Some((*i, how));
                        }
                    }
                });
            }
        }
        used
    }

    fn card(&self, ui: &mut Ui, e: &Entry) -> Option<Use> {
        let (rect, r) = ui.allocate_exact_size(vec2(self.card_width, 48.0), Sense::click());
        let on = self.chosen.as_ref() == Some(&e.key);
        r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, &e.alias));
        if !ui.is_rect_visible(rect) {
            return None;
        }
        let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        p.rect_filled(rect, 4.0, Color32::WHITE);
        let strip = match e.kind.class {
            _ if e.is_preset => PRESET,
            Class::Chem => theme::TEXT,
            _ => canvas::color(monomer_colors(&e.kind).0),
        };
        let top = Rect::from_min_size(rect.min, vec2(rect.width(), 8.0));
        let round = egui::CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 };
        p.rect_filled(top, round, strip);
        if e.kind.choices > 0 {
            p.hline(rect.x_range(), top.bottom(), Stroke::new(1.0, theme::LINE));
        }
        let font = egui::FontId::proportional(12.0);
        let left = egui::Align2::LEFT_BOTTOM;
        p.text(rect.left_bottom() + vec2(6.0, -6.0), left, &e.alias, font, theme::TEXT);
        if on || r.hovered() {
            let line = if on {
                Stroke::new(2.0, theme::PRIMARY)
            } else {
                Stroke::new(1.0, theme::LINE_HOVER)
            };
            p.rect_stroke(rect, 4.0, line, egui::StrokeKind::Inside);
        }
        let is_kept = self.favorites.contains(&e.key);
        let star = Rect::from_center_size(rect.right_top() + vec2(-10.0, 17.0), vec2(16.0, 16.0));
        let s = ui.interact(star, r.id.with("star"), Sense::click());
        s.widget_info(|| {
            let name = format!("Favorite {}", e.alias);
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, is_kept, name)
        });
        if is_kept || r.hovered() || s.hovered() {
            let ink = if is_kept { PRESET } else { theme::LINE_HOVER };
            let font = egui::FontId::proportional(13.0);
            ui.painter().text(star.center(), egui::Align2::CENTER_CENTER, "\u{2605}", font, ink);
        }
        if s.clicked() {
            return Some(Use::Favor);
        }
        let tip = format!("{}\nDouble-click to add it to the end of the chain", e.kind.name);
        let r = r.on_hover_text(tip);
        if r.double_clicked() {
            return Some(Use::Append);
        }
        r.clicked().then_some(Use::Take)
    }
}
