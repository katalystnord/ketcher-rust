//! The 3D viewer: turn the structure in space and keep it as it is seen.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Response, Stroke, Vec2, vec2};
use ketcher_core::elements::element;
use ketcher_core::geom::v2;
use ketcher_core::model::{BondKind, BondStereo, Struct};

pub const MODES: [&str; 3] = ["Lines", "Balls and Sticks", "Licorice"];
pub const THEMES: [&str; 2] = ["Light", "Dark"];
pub const LABELS: [&str; 4] = ["No", "Bright", "Black and White", "Black"];

type Point = [f64; 3];
/// Rows of a rotation matrix.
type Matrix = [Point; 3];

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub struct View3d {
    turn: Matrix,
    zoom: f32,
    shift: Vec2,
}

impl Default for View3d {
    fn default() -> Self {
        View3d { turn: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], zoom: 1.0, shift: Vec2::ZERO }
    }
}

/// How the viewer draws, from the settings.
#[derive(Clone, Copy)]
pub struct Look {
    pub mode: usize,
    pub dark: bool,
    pub labels: usize,
}

fn center(s: &Struct) -> Point {
    let n = s.atoms.len().max(1) as f64;
    let sum = s.atoms.values().fold([0.0; 3], |c, a| [c[0] + a.pos.x, c[1] + a.pos.y, c[2] + a.z]);
    sum.map(|v| v / n)
}

impl View3d {
    /// Turn about the vertical axis, then about the horizontal one.
    pub fn rotate(&mut self, across: f64, down: f64) {
        let (s, c) = across.sin_cos();
        let (t, d) = down.sin_cos();
        // z points to the viewer, y down.
        let by: Matrix = [[c, 0., s], [s * t, d, -c * t], [-s * d, t, c * d]];
        let old = self.turn;
        let column = |j: usize| [old[0][j], old[1][j], old[2][j]];
        self.turn = by.map(|row| [0, 1, 2].map(|j| dot(row, column(j))));
    }

    fn turned(&self, p: Point, about: Point) -> Point {
        let p = [p[0] - about[0], p[1] - about[1], p[2] - about[2]];
        self.turn.map(|row| dot(row, p))
    }

    /// Give the atoms the places they are seen in. From behind, a wedge that
    /// came towards the viewer goes away.
    pub fn apply(&self, s: &mut Struct) {
        let c = center(s);
        for a in s.atoms.values_mut() {
            let [x, y, z] = self.turned([a.pos.x, a.pos.y, a.z], c);
            a.pos = v2(x + c[0], y + c[1]);
            a.z = if z.abs() < 1e-9 { 0.0 } else { z };
        }
        if self.turn[2][2] < 0.0 {
            for b in s.bonds.values_mut().filter(|b| b.kind == BondKind::Single) {
                b.stereo = match b.stereo {
                    BondStereo::Up => BondStereo::Down,
                    BondStereo::Down => BondStereo::Up,
                    other => other,
                };
            }
        }
    }

    /// Dragging turns, dragging with the right button moves, the wheel zooms.
    pub fn handle(&mut self, r: &Response) {
        let d = r.drag_delta();
        if r.dragged_by(egui::PointerButton::Primary) {
            self.rotate(f64::from(d.x) * 0.01, f64::from(d.y) * 0.01);
        } else if r.dragged() {
            self.shift += d;
        }
        if r.hovered() {
            let (wheel, pinch) = r.ctx.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            self.zoom = (self.zoom * (wheel * 0.003).exp() * pinch).clamp(0.2, 8.0);
        }
    }

    pub fn paint(&self, painter: &Painter, rect: Rect, s: &Struct, look: Look) {
        let back = if look.dark { Color32::from_gray(0x20) } else { Color32::from_gray(0xcc) };
        painter.rect_filled(rect, 0.0, back);
        let c = center(s);
        let distance = |a: &ketcher_core::model::Atom| {
            let d = [a.pos.x - c[0], a.pos.y - c[1], a.z - c[2]];
            dot(d, d).sqrt()
        };
        let radius = s.atoms.values().map(distance).fold(1.0, f64::max) as f32 + 0.6;
        let scale = 0.5 * rect.width().min(rect.height()) / radius * self.zoom;
        let eye = f64::from(radius) * 5.0;
        let place = |id| {
            let a = s.atoms.get(id)?;
            let p = self.turned([a.pos.x, a.pos.y, a.z], c);
            let near = (eye / (eye - p[2])) as f32;
            let at = rect.center() + self.shift + vec2(p[0] as f32, p[1] as f32) * scale * near;
            Some((at, p[2], near * scale))
        };

        // From the back to the front.
        let mut parts: Vec<(f64, Part)> = Vec::new();
        for (id, a) in s.atoms.iter() {
            let Some((at, z, size)) = place(id) else { continue };
            let color = color(&a.label, look.dark);
            let ball = match look.mode {
                0 => 0.0,
                1 => 0.25,
                _ => 0.13,
            };
            if ball > 0.0 {
                parts.push((z, Part::Ball(at, ball * size, color)));
            }
            if look.labels > 0 && a.label != "C" {
                let front = z + 0.3;
                parts.push((front, Part::Label(at, a.label.clone(), color)));
            }
        }
        for b in s.bonds.values() {
            let (Some(p), Some(q)) = (place(b.begin), place(b.end)) else { continue };
            let label = |id| s.atoms.get(id).map_or("C", |a| a.label.as_str());
            let ends = [color(label(b.begin), look.dark), color(label(b.end), look.dark)];
            let lines = match b.kind {
                BondKind::Double | BondKind::Aromatic => 2,
                BondKind::Triple => 3,
                _ => 1,
            };
            let (size, width) = (0.5 * (p.2 + q.2), [0.0, 0.1, 0.26][look.mode.min(2)]);
            // Licorice has one stick for every kind of bond.
            let lines = if look.mode == 2 { 1 } else { lines };
            let side = (q.0 - p.0).normalized().rot90() * size * 0.13;
            for i in 0..lines {
                let off = side * (i as f32 - 0.5 * (lines - 1) as f32);
                let (a, b) = (p.0 + off, q.0 + off);
                let middle = a + 0.5 * (b - a);
                let width = (width * size).max(1.5);
                parts
                    .push((0.75 * p.1 + 0.25 * q.1 - 0.01, Part::Stick(a, middle, width, ends[0])));
                parts
                    .push((0.25 * p.1 + 0.75 * q.1 - 0.01, Part::Stick(middle, b, width, ends[1])));
            }
        }
        parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, part) in &parts {
            part.paint(painter, back, look);
        }
    }
}

enum Part {
    Ball(Pos2, f32, Color32),
    Stick(Pos2, Pos2, f32, Color32),
    Label(Pos2, String, Color32),
}

impl Part {
    fn paint(&self, painter: &Painter, back: Color32, look: Look) {
        match self {
            Part::Ball(at, r, color) => {
                // Lit from the upper left.
                painter.circle_filled(*at, *r, color.lerp_to_gamma(Color32::BLACK, 0.35));
                for i in 1..=8 {
                    let t = i as f32 / 8.0;
                    let at = *at - vec2(0.3, 0.3) * *r * t;
                    let light = color
                        .lerp_to_gamma(Color32::BLACK, 0.3 * (1.0 - t))
                        .lerp_to_gamma(Color32::WHITE, 0.45 * t * t);
                    painter.circle_filled(at, r * (1.0 - 0.9 * t).max(0.06), light);
                }
            }
            Part::Stick(a, b, width, color) => {
                painter.line_segment([*a, *b], Stroke::new(*width, *color));
                if *width > 4.0 {
                    // A lit line along the stick.
                    let up = (*b - *a).normalized().rot90() * *width * 0.18;
                    let up = if up.y > 0.0 { -up } else { up };
                    let light = color.lerp_to_gamma(Color32::WHITE, 0.4);
                    painter.line_segment([*a + up, *b + up], Stroke::new(*width * 0.25, light));
                }
            }
            Part::Label(at, text, color) => {
                let (ink, back) = match look.labels {
                    1 => (*color, back),
                    2 => (Color32::WHITE, Color32::BLACK),
                    _ => (Color32::BLACK, back),
                };
                let font = FontId::new(14.0, egui::FontFamily::Name("canvas-bold".into()));
                let text = painter.layout_no_wrap(text.clone(), font, ink);
                let area = Align2::CENTER_CENTER.anchor_size(*at, text.size());
                painter.rect_filled(area.expand2(vec2(2.0, 0.0)), 2.0, back);
                painter.galley(area.min, text, ink);
            }
        }
    }
}

fn color(label: &str, dark: bool) -> Color32 {
    let gray = Color32::from_gray(if dark { 0xb0 } else { 0x50 });
    match label {
        "C" => gray,
        "H" => Color32::WHITE,
        _ => element(label).map_or(gray, |e| {
            let [r, g, b] = e.color;
            Color32::from_rgb(r, g, b)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ketcher_core::mol;

    #[test]
    fn half_a_turn_swaps_sides_and_wedges_and_a_whole_one_nothing() {
        let text = "\n\n\n  2  1  0  0  0  0  0  0  0  0999 V2000\n    0.0000    0.0000    0.0000 \
                    C   0  0  0  0  0  0  0  0  0  0  0  0\n    1.0000    0.0000    0.5000 O   \
                    0  0  0  0  0  0  0  0  0  0  0  0\n  1  2  1  1  0  0  0\nM  END\n";
        let start = mol::read(text).unwrap();
        let mut half = View3d::default();
        half.rotate(std::f64::consts::PI, 0.0);
        let mut s = start.clone();
        half.apply(&mut s);
        let ids: Vec<_> = s.atoms.ids().collect();
        let (c, o) = (s.atoms.get(ids[0]).unwrap(), s.atoms.get(ids[1]).unwrap());
        assert!((c.pos.x - 1.0).abs() < 1e-9 && o.pos.x.abs() < 1e-9);
        assert!((c.z - o.z - 0.5).abs() < 1e-9);
        assert_eq!(s.bonds.values().next().unwrap().stereo, BondStereo::Down);
        half.apply(&mut s);
        for id in ids {
            assert!((s.pos(id) - start.pos(id)).len() < 1e-9);
        }
        assert_eq!(s.bonds, start.bonds);
    }
}
