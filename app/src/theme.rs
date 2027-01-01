//! The look of Ketcher: its colors, sizes and controls.

use egui::{Color32, CornerRadius, FontFamily, FontId, Rect, RichText, Sense, Stroke, Ui, vec2};

use crate::icons::icon;

/// The blues are those of GridForge's logo, where Ketcher has teal.
pub const PRIMARY: Color32 = Color32::from_rgb(0x23, 0x74, 0xb5);
pub const PRIMARY_HOVER: Color32 = Color32::from_rgb(0x2c, 0x85, 0xcb);
/// Behind what is selected.
pub const PALE: Color32 = Color32::from_rgb(0xc8, 0xe3, 0xf5);
pub const CANVAS: Color32 = Color32::from_rgb(0xfc, 0xfc, 0xfc);
pub const LIGHT: Color32 = Color32::from_rgb(0xef, 0xf2, 0xf5);
/// What cannot be used or changed, and lines between parts.
pub const DISABLED: Color32 = Color32::from_rgb(0xe1, 0xe5, 0xea);
/// The box around what is selected, and its handle.
pub const FRAME: Color32 = Color32::from_rgb(0xb4, 0xb9, 0xd6);
/// Outlines of fields.
pub const LINE: Color32 = Color32::from_rgb(0xca, 0xd3, 0xdd);
pub const LINE_HOVER: Color32 = Color32::from_rgb(0x3f, 0xa0, 0xdc);
pub const TEXT: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
pub const GRAY: Color32 = Color32::from_rgb(0x58, 0x58, 0x58);
pub const FAINT: Color32 = Color32::from_rgb(0xae, 0xae, 0xae);
pub const ERROR: Color32 = Color32::from_rgb(0xf4, 0x07, 0x24);

pub fn bold(text: impl Into<String>) -> RichText {
    RichText::new(text).family(FontFamily::Name("canvas-bold".into()))
}

pub fn install(ctx: &egui::Context) {
    use egui::TextStyle::{Body, Button, Heading, Monospace, Small};
    let mut v = egui::Visuals::light();
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(4);
    v.window_fill = Color32::WHITE;
    v.panel_fill = CANVAS;
    v.extreme_bg_color = Color32::WHITE;
    v.window_stroke = Stroke::new(1.0, DISABLED);
    v.popup_shadow = shadow(3, 10, 60);
    v.selection.bg_fill = PALE;
    v.selection.stroke = Stroke::new(1.0, PRIMARY);
    v.hyperlink_color = PRIMARY;
    v.error_fg_color = ERROR;
    let w = &mut v.widgets;
    w.noninteractive.fg_stroke.color = TEXT;
    w.noninteractive.bg_stroke = Stroke::new(1.0, DISABLED);
    for (look, fill, line) in [
        (&mut w.inactive, Color32::WHITE, LINE),
        (&mut w.hovered, LIGHT, LINE_HOVER),
        (&mut w.active, LIGHT, LINE_HOVER),
        (&mut w.open, Color32::WHITE, LINE_HOVER),
    ] {
        (look.bg_fill, look.weak_bg_fill) = (fill, fill);
        look.bg_stroke = Stroke::new(1.0, line);
        look.fg_stroke = Stroke::new(1.2, TEXT);
        look.corner_radius = CornerRadius::same(4);
        look.expansion = 0.0;
    }
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_visuals_of(theme, v.clone());
    }
    ctx.all_styles_mut(|s| {
        for (style, size) in [(Body, 13.0), (Button, 13.0), (Heading, 14.0), (Small, 10.0)] {
            s.text_styles.insert(style, FontId::proportional(size));
        }
        s.text_styles.insert(Monospace, FontId::monospace(12.0));
        s.spacing.button_padding = vec2(8.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.menu_margin = egui::Margin::same(6);
    });
}

pub fn shadow(down: i8, blur: u8, alpha: u8) -> egui::Shadow {
    let color = Color32::from_rgba_unmultiplied(103, 104, 132, alpha);
    egui::Shadow { offset: [0, down], blur, spread: 0, color }
}

/// The white box that a group of tools lies in.
pub fn group(margin: egui::Margin) -> egui::Frame {
    let frame = egui::Frame::new().fill(Color32::WHITE).corner_radius(4.0);
    frame.shadow(shadow(2, 5, 60)).inner_margin(margin)
}

/// Draw an icon in one color.
pub fn paint_icon(ui: &Ui, id: &str, rect: Rect, ink: Color32) {
    if let Some(source) = icon(id) {
        // Some are wider than tall; they keep their shape.
        let [w, h] = crate::icons::size(id);
        let fit = vec2(w, h) * (rect.width() / w).min(rect.height() / h);
        let rect = Rect::from_center_size(rect.center(), fit);
        egui::Image::new(source).fit_to_exact_size(fit).tint(ink).paint_at(ui, rect);
    }
}

/// A square button of a toolbar.
pub fn icon_button(ui: &mut Ui, id: &str, name: &str, on: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, on, name));
    if ui.is_rect_visible(rect) {
        let ink = tool_background(ui, &r, on, TEXT);
        paint_icon(ui, id, rect.shrink(2.0), ink);
    }
    r.on_hover_text(name)
}

/// Paint the state of a tool; gives the color to write on it with.
pub fn tool_background(ui: &Ui, r: &egui::Response, on: bool, ink: Color32) -> Color32 {
    let down = on || r.is_pointer_button_down_on();
    if down {
        let fill = if r.hovered() { PRIMARY_HOVER } else { PRIMARY };
        ui.painter().rect_filled(r.rect, 2.0, fill);
    } else if r.has_focus() {
        let line = Stroke::new(1.0, LINE_HOVER);
        ui.painter().rect_stroke(r.rect, 2.0, line, egui::StrokeKind::Inside);
    } else if r.hovered() {
        ui.painter().rect_filled(r.rect, 2.0, LIGHT);
    }
    match (ui.is_enabled(), down) {
        (false, _) => ink.gamma_multiply(0.4),
        (_, true) => Color32::WHITE,
        (_, false) if r.hovered() && ink == TEXT => PRIMARY_HOVER,
        _ => ink,
    }
}

/// A button of a dialog: filled for the main one, else outlined.
pub fn button(ui: &mut Ui, text: &str, main: bool, enabled: bool) -> egui::Response {
    let ink = match (main, enabled) {
        (true, true) => Color32::WHITE,
        (_, false) => TEXT,
        _ => GRAY,
    };
    let mut b = egui::Button::new(RichText::new(text).color(ink)).min_size(vec2(70.0, 24.0));
    if main {
        b = b.fill(if enabled { PRIMARY } else { DISABLED }).stroke(Stroke::NONE);
    } else {
        b = b.stroke(Stroke::new(1.0, GRAY));
    }
    ui.add_enabled(enabled, b)
}

fn mark(ui: &mut Ui, on: bool, text: &str, round: bool) -> egui::Response {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(text.into(), font, TEXT);
    let wide = if text.is_empty() { 16.0 } else { 22.0 + galley.size().x };
    let (rect, r) = ui.allocate_exact_size(vec2(wide, 20.0), Sense::click());
    let kind = if round { egui::WidgetType::RadioButton } else { egui::WidgetType::Checkbox };
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::selected(kind, enabled, on, text));
    let square = Rect::from_center_size(rect.left_center() + vec2(8.0, 0.0), vec2(16.0, 16.0));
    let main = if enabled { PRIMARY } else { FAINT };
    let line = if r.hovered() || r.has_focus() { LINE_HOVER } else { FAINT };
    let p = ui.painter();
    let c = square.center();
    if round {
        let ring = if on { Stroke::new(4.0, main) } else { Stroke::new(1.5, line) };
        p.circle(c, 7.5 - ring.width / 2.0, Color32::WHITE, ring);
    } else if on {
        p.rect_filled(square, 3.0, main);
        let tick = vec![c + vec2(-4.0, 0.0), c + vec2(-1.2, 3.0), c + vec2(4.0, -3.0)];
        p.line(tick, Stroke::new(1.6, Color32::WHITE));
    } else {
        let inside = egui::StrokeKind::Inside;
        p.rect(square, 3.0, Color32::WHITE, Stroke::new(1.0, line), inside);
    }
    let at = rect.left_center() + vec2(22.0, -galley.size().y / 2.0);
    p.galley(at, galley, TEXT);
    r
}

pub fn check(ui: &mut Ui, on: &mut bool, text: &str) -> egui::Response {
    let mut r = mark(ui, *on, text, false);
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r
}

pub fn radio(ui: &mut Ui, on: bool, text: &str) -> egui::Response {
    mark(ui, on, text, true)
}

/// A field to type in.
pub fn line(text: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).margin(vec2(7.0, 4.0))
}

/// Names of parts one can choose from, the chosen one underlined.
pub fn tabs(ui: &mut Ui, at: &mut usize, names: &[&str]) {
    let fill = egui::Frame::new().fill(LIGHT).inner_margin(egui::Margin::symmetric(8, 0));
    fill.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            for (i, name) in names.iter().enumerate() {
                let on = *at == i;
                let text = if on { bold(*name) } else { RichText::new(*name).color(GRAY) };
                let r = ui.add(egui::Button::new(text).frame(false).min_size(vec2(0.0, 32.0)));
                if on || r.hovered() {
                    let ink = if on { PRIMARY } else { LINE };
                    let y = r.rect.bottom() - 1.0;
                    ui.painter().hline(r.rect.x_range(), y, Stroke::new(2.0, ink));
                }
                if r.clicked() {
                    *at = i;
                }
            }
        });
    });
}
