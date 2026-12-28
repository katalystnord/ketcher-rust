//! The periodic table and the table of generic groups.

use egui::{Color32, Context, RichText, Ui, vec2};
use ketcher_core::elements::{ELEMENTS, Element, element};
use ketcher_core::generics::GENERICS;
use ketcher_core::geom::Vec2;
use ketcher_core::model::{Atom, AtomList};

use super::parts::{Answer, window};
use crate::app::Ketcher;
use crate::theme;

/// Its buttons: place, note, whether that is above, and labels.
type Generics = (f32, f32, &'static str, bool, &'static [&'static str]);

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

pub(super) fn periodic(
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

pub(super) fn extended(app: &mut Ketcher, ctx: &Context) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_element_has_its_own_cell() {
        let cells: std::collections::BTreeSet<_> = ELEMENTS.iter().map(cell).collect();
        assert_eq!(cells.len(), 118);
        let at = |l: &str| cell(element(l).unwrap());
        assert_eq!(
            [at("C"), at("Fe"), at("Hf"), at("Pt"), at("Og")],
            [(13, 1), (7, 3), (3, 5), (9, 5), (17, 6)]
        );
    }
}
