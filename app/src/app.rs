//! The window: menus, toolbars, canvas and keyboard.

mod bars;
mod clipboard;
mod commands;
mod documents;
mod menus;
mod view;

use std::path::PathBuf;
use std::rc::Rc;

use egui::{Color32, Context, Pos2, Rect, Ui, vec2};
use ketcher_core::edit::Selection;
use ketcher_core::editor::{Editor, Pointer, Request};
use ketcher_core::geom::{Vec2, v2};
use ketcher_core::library;
use ketcher_core::model::{Id, Struct};
use ketcher_core::monomers::Library;
use ketcher_core::scene::{Item, Scene};

use crate::canvas::{self, Pictures};
use crate::dialogs::{self, Answer, Dialog, Libraries};
use crate::macromolecules::Panel;
use crate::properties::Measuring;
use crate::sequence::Sequencing;
use crate::settings::Settings;
use crate::theme;
use crate::worker::Worker;

use clipboard::OwnPicture;
use commands::{LEFT, LEFT_MACRO};

pub use bars::chevron;
pub use commands::{buttons, commands};

pub struct Ketcher {
    pub editor: Editor,
    pub settings: Settings,
    pub dialog: Option<Dialog>,
    pub worker: Worker,
    pub libraries: Libraries,
    pub pictures: Pictures,
    /// Findings of the check that are not Indigo's.
    pub own_checks: Vec<(String, String)>,
    /// Command of the tool in hand, for the pressed-in button.
    pub active: String,
    pub zoom: f32,
    /// Where the scene's origin is, from the canvas's corner.
    offset: egui::Vec2,
    canvas: Rect,
    /// Tool last used from each button with several.
    last_used: Vec<&'static str>,
    pub is_macro: bool,
    pub library: Library,
    pub panel: Panel,
    pub sequencing: Sequencing,
    pub measuring: Measuring,
    recent: Vec<&'static str>,
    rings: Vec<Rc<ketcher_core::edit::Template>>,
    /// Transformation being calculated, and the document it is for.
    pub(crate) pending: Option<(u64, u64)>,
    preview: u64,
    pointer: Pointer,
    /// What the canvas menu is for, and where it was asked for.
    context: Option<Item>,
    context_at: Vec2,
    /// What to light up while the pointer is on an entry of a menu.
    pub(crate) lit: Selection,
    pub(crate) center_soon: bool,
    pub path: Option<PathBuf>,
    /// The file being read, which is `path` when that is done.
    opening: Option<PathBuf>,
    saved: Struct,
    pub leaving: bool,
    copied: Option<(String, Struct)>,
    ghost: Option<(Struct, Scene)>,
    /// What the pointer has been on, and since when.
    resting: (Option<ketcher_core::scene::Item>, f64),
    clipboard: Option<clipboard_rs::ClipboardContext>,
    own_picture: Option<OwnPicture>,
    /// Text on its way to the clipboard.
    to_copy: Option<String>,
}

impl Ketcher {
    pub fn new(ctx: &Context, storage: Option<&dyn eframe::Storage>) -> Ketcher {
        canvas::install_fonts(ctx);
        egui_extras::install_image_loaders(ctx);
        // Like Ketcher, whose canvas and icons are made for a light background.
        ctx.set_theme(egui::Theme::Light);
        theme::install(ctx);
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut settings: Settings =
            storage.and_then(|s| eframe::get_value(s, "settings")).unwrap_or_default();
        settings.keep_to_limits();
        let worker = Worker::new(ctx);
        let (mut library, mut panel) = (Library::get().clone(), Panel::default());
        if let Some(own) = storage.and_then(|s| s.get_string("monomers")) {
            library.restore(&own);
            worker.set_monomers(library.text());
        }
        if let Some(kept) = storage.and_then(|s| eframe::get_value(s, "favorites")) {
            panel.favorites = kept;
        }
        if let Some([snake, line]) =
            storage.and_then(|s| eframe::get_value::<[usize; 2]>(s, "rows"))
        {
            panel.rows = [snake, crate::ruler::whole_line(line)];
        }
        if let Some(kept) = storage.and_then(|s| eframe::get_value(s, "phosphates")) {
            panel.phosphates = kept;
        }
        let mut editor = Editor::new(Struct::default(), settings.options());
        editor.rotation_step = settings.rotation_step;
        let zoom = settings.usual_zoom();
        Ketcher {
            editor,
            settings,
            dialog: None,
            worker,
            libraries: {
                let mut libraries = Libraries::default();
                if let Some(own) = storage.and_then(|s| s.get_string("templates")) {
                    libraries.restore(own);
                }
                libraries
            },
            pictures: Pictures::default(),
            own_checks: Vec::new(),
            active: "select-rectangle".into(),
            zoom,
            offset: vec2(0.0, 0.0),
            canvas: Rect::NOTHING,
            last_used: LEFT
                .iter()
                .chain(LEFT_MACRO)
                .flat_map(|g| g.iter())
                .map(|b| b[0].0)
                .collect(),
            is_macro: false,
            library,
            panel,
            sequencing: Sequencing::default(),
            measuring: Measuring::default(),
            recent: Vec::new(),
            rings: library::read(library::RINGS),
            pending: None,
            preview: 0,
            pointer: Pointer::default(),
            context: None,
            context_at: Vec2::default(),
            lit: Selection::new(),
            center_soon: true,
            path: None,
            opening: None,
            saved: Struct::default(),
            leaving: false,
            copied: None,
            ghost: None,
            resting: (None, 0.0),
            clipboard: None,
            own_picture: None,
            to_copy: None,
        }
    }

    pub(crate) fn say(&mut self, title: &str, text: impl Into<String>) {
        self.dialog = Some(Dialog::message(title, text));
    }

    pub fn apply_settings(&mut self, s: Settings) {
        self.editor.options = s.options();
        self.editor.options.snake = self.is_snake();
        self.editor.options.sequence = self.is_sequence();
        self.editor.options.line = self.panel.rows[1];
        self.editor.rotation_step = s.rotation_step;
        // The drawing keeps its size on the screen; only the percentage changes.
        if s.bond_length != self.settings.bond_length {
            let ratio = self.settings.bond_length / s.bond_length;
            self.zoom_to(self.zoom * ratio as f32, self.canvas.min + self.offset);
        }
        self.settings = s;
        self.editor.refresh();
    }

    fn has_changes(&self) -> bool {
        self.editor.doc != self.saved
    }

    fn closing(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) && self.has_changes() && !self.leaving {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.leaving = true;
        }
        if !self.leaving {
            return;
        }
        let buttons = &["Save As...", "Cancel", "<Close without Saving"];
        let answer = dialogs::window(ctx, "Close without saving?", 380.0, buttons, true, |ui| {
            ui.label("The drawing has changes that are not in a file.");
            Answer::Stay
        });
        match answer {
            Answer::Stay => return,
            Answer::Apply => self.dialog = Some(Dialog::save()),
            Answer::Cancel => {}
            Answer::Other => {
                self.saved = self.editor.doc.clone();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        self.leaving = false;
    }

    /// One frame of the whole window.
    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        while let Some((id, purpose, result)) = self.worker.poll() {
            self.finished(id, purpose, result);
        }
        if let Some(text) = self.to_copy.take() {
            ctx.copy_text(text);
        }
        self.keys(&ctx);
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if let Some(path) = dropped.first().and_then(|f| f.path.clone()) {
            self.open_path(&path);
        }

        // The tools lie on the canvas, without lines around them.
        let bar = |left, right, top, bottom| {
            let margin = egui::Margin { left, right, top, bottom };
            egui::Frame::new().fill(theme::CANVAS).inner_margin(margin)
        };
        let top = egui::Panel::top("top").show_separator_line(false).frame(
            egui::Frame::new().fill(Color32::WHITE).inner_margin(egui::Margin::symmetric(12, 6)),
        );
        let under = top.show(ui, |ui| self.top_bar(ui)).response.rect;
        let bottom = egui::Panel::bottom("bottom").show_separator_line(false);
        bottom.frame(bar(6, 6, 0, 6)).show(ui, |ui| self.bottom_bar(ui));
        if self.is_macro {
            self.chosen_monomer_is_stale();
            let panel = egui::Panel::right("library").show_separator_line(false);
            let panel = panel.resizable(false).exact_size(self.library_width() + 12.0);
            panel.frame(bar(0, 12, 6, 0)).show(ui, |ui| self.library_panel(ui));
        }
        for (left, id) in [(true, "left"), (false, "right")] {
            if self.is_macro && !left {
                continue;
            }
            let panel = if left { egui::Panel::left(id) } else { egui::Panel::right(id) };
            let panel = panel.show_separator_line(false).resizable(false).exact_size(58.0);
            panel.frame(bar(0, 0, 0, 0)).show(ui, |ui| {
                let scroll = egui::ScrollArea::vertical().id_salt(id);
                let hidden = egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
                scroll.scroll_bar_visibility(hidden).show(ui, |ui| {
                    let edge = if left { 12 } else { 7 };
                    let margin = egui::Margin { left: edge, right: 0, top: 6, bottom: 6 };
                    egui::Frame::new()
                        .inner_margin(margin)
                        .show(ui, |ui| if left { self.left_bar(ui) } else { self.right_bar(ui) });
                });
            });
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            self.ruler(ui);
            self.canvas_ui(ui);
        });
        // The line below the toolbar, fading out over the canvas.
        for (i, gray) in [235, 239, 242, 246, 248, 250, 251].into_iter().enumerate() {
            let y = under.bottom() + i as f32;
            let row = Rect::from_x_y_ranges(under.x_range(), y..=y + 1.0);
            ui.painter().rect_filled(row, 0.0, Color32::from_gray(gray));
        }

        for request in std::mem::take(&mut self.editor.requests) {
            match request {
                Request::Image(at) => self.place_image(at),
                other => self.dialog = Dialog::from_request(self, other),
            }
        }
        let canvas = self.canvas;
        self.properties_window(ui, canvas);
        self.measure(&ctx);
        dialogs::show(self, &ctx);
        self.closing(&ctx);
    }

    fn title(&self) -> String {
        let name = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy());
        let mark = if self.has_changes() { "*" } else { "" };
        let program = concat!("Ketcher ", env!("CARGO_PKG_VERSION"));
        name.map_or(program.into(), |n| format!("{mark}{n} - {program}"))
    }
}

impl eframe::App for Ketcher {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
        let title = self.title();
        let id = egui::Id::new("title");
        if ui.data(|d| d.get_temp::<String>(id)).as_ref() != Some(&title) {
            ui.data_mut(|d| d.insert_temp(id, title.clone()));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "settings", &self.settings);
        eframe::set_value(storage, "favorites", &self.panel.favorites);
        eframe::set_value(storage, "rows", &self.panel.rows);
        eframe::set_value(storage, "phosphates", &self.panel.phosphates);
        storage.set_string("monomers", self.library.own());
        storage.set_string("templates", self.libraries.own().to_string());
    }
}

/// Where an atom is on the screen, for tests.
pub fn screen_of_atom(app: &Ketcher, id: Id) -> Pos2 {
    app.to_screen(app.editor.doc.atoms.get(id).map_or(v2(0.0, 0.0), |a| a.pos))
}

pub fn screen_of_monomer(app: &Ketcher, id: Id) -> Pos2 {
    app.to_screen(app.editor.doc.monomers.get(id).map_or(v2(0.0, 0.0), |m| m.pos))
}

/// Where the middle of an attachment group is on the screen, for tests.
pub fn screen_of_group(app: &Ketcher, id: Id) -> Pos2 {
    app.to_screen(app.editor.doc.group_center(id).unwrap_or_default())
}
