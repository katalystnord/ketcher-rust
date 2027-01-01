//! Puts a scene on the screen.

use std::collections::HashMap;

use base64::Engine as _;
use egui::epaint::{CubicBezierShape, Mesh, PathShape};
use egui::{Color32, FontFamily, FontId, Painter, Pos2, Shape, Stroke, pos2, vec2};
use ketcher_core::edit::Selection;
use ketcher_core::font::Style;
use ketcher_core::geom::{Rect, Vec2, v2};
use ketcher_core::model::{Id, SGroup, ShapeMode, Struct};
use ketcher_core::scene::{Color, Form, Item, Options, Paint, Scene, Seg};

/// The blues are those of GridForge's logo, #3fa0dc and #2374b5; the fills are
/// tints of the first, so that letters and bonds stay easy to read on them.
pub const SELECTED: Color32 = Color32::from_rgb(0xa9, 0xd4, 0xef);
pub const HOVERED: Color32 = Color32::from_rgb(0xdc, 0xee, 0xf9);
pub const HOVER_LINE: Color32 = Color32::from_rgb(0x23, 0x74, 0xb5);
/// The mark of an attachment group.
const MARKER: Color32 = Color32::from_rgb(0xb4, 0xb9, 0xd6);

/// From scene coordinates to the screen.
#[derive(Debug, Clone, Copy)]
pub struct View {
    pub scale: f32,
    /// Where the scene's origin is.
    pub origin: Pos2,
}

impl View {
    pub fn pos(&self, p: Vec2) -> Pos2 {
        self.origin + vec2(p.x as f32, p.y as f32) * self.scale
    }
    pub fn rect(&self, r: Rect) -> egui::Rect {
        egui::Rect::from_min_max(self.pos(r.min), self.pos(r.max))
    }
    pub fn back(&self, p: Pos2) -> Vec2 {
        let v = (p - self.origin) / self.scale;
        v2(f64::from(v.x), f64::from(v.y))
    }
    /// Fit a scene's bounds into a rectangle, no larger than `max`.
    pub fn fit(bounds: Rect, into: egui::Rect, max: f32) -> View {
        let (w, h) = (bounds.width().max(1.0) as f32, bounds.height().max(1.0) as f32);
        let scale = (into.width() / w).min(into.height() / h).min(max);
        let c = bounds.center();
        View { scale, origin: into.center() - vec2(c.x as f32, c.y as f32) * scale }
    }
}

pub fn color(c: Color) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// The bundled fonts, by the names used here.
pub fn install_fonts(ctx: &egui::Context) {
    use ketcher_core::font;
    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (name, data) in [
        ("canvas", font::REGULAR),
        ("canvas-bold", font::BOLD),
        ("canvas-italic", font::ITALIC),
        ("canvas-bold-italic", font::BOLD_ITALIC),
    ] {
        fonts.font_data.insert(name.into(), egui::FontData::from_static(data).into());
        let mut family = vec![name.to_string()];
        family.extend(fallback.clone());
        fonts.families.insert(FontFamily::Name(name.into()), family);
    }
    fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "canvas".into());
    ctx.set_fonts(fonts);
}

pub fn family(style: Style) -> FontFamily {
    FontFamily::Name(
        match (style.bold, style.italic) {
            (false, false) => "canvas",
            (true, false) => "canvas-bold",
            (false, true) => "canvas-italic",
            (true, true) => "canvas-bold-italic",
        }
        .into(),
    )
}

/// Pictures on the canvas, decoded once.
#[derive(Default)]
pub struct Pictures(HashMap<(usize, u64), Option<egui::TextureHandle>>);

impl Pictures {
    fn get(
        &mut self,
        ctx: &egui::Context,
        m: &ketcher_core::model::Image,
    ) -> Option<egui::TextureId> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        // Enough to tell pictures apart without reading megabytes every frame.
        let n = m.data.len();
        let part = |a: usize, b: usize| m.data.get(a.min(n)..b.min(n));
        (part(0, 256), part(n / 2, n / 2 + 256), part(n.saturating_sub(256), n)).hash(&mut h);
        let texture = self.0.entry((n, h.finish())).or_insert_with(|| {
            let bytes = base64::engine::general_purpose::STANDARD.decode(&m.data).ok()?;
            let most = ctx.input(|i| i.max_texture_side);
            let image =
                if m.format.contains("svg") { svg(&bytes, 1024.0) } else { bitmap(&bytes, most) };
            Some(ctx.load_texture("picture", image?, egui::TextureOptions::LINEAR))
        });
        texture.as_ref().map(egui::TextureHandle::id)
    }
}

/// A picture to show, made smaller when a side is longer than the graphics card
/// takes. The document keeps the picture as it is.
fn bitmap(bytes: &[u8], most: usize) -> Option<egui::ColorImage> {
    let mut image = image::load_from_memory(bytes).ok()?;
    if image.width().max(image.height()) as usize > most {
        image = image.thumbnail(most as u32, most as u32);
    }
    let image = image.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, &image))
}

fn svg(bytes: &[u8], longest: f32) -> Option<egui::ColorImage> {
    let (size, data) = crate::files::render_svg(bytes, |w, h| longest / w.max(h))?;
    Some(egui::ColorImage::from_rgba_premultiplied(size, &data))
}

pub fn paint(
    painter: &Painter,
    view: &View,
    scene: &Scene,
    doc: &Struct,
    pictures: &mut Pictures,
    fade: f32,
) {
    paint_as(painter, view, scene, doc, pictures, fade, &|_| None);
}

/// Paint with other colors for some lines.
pub fn paint_as(
    painter: &Painter,
    view: &View,
    scene: &Scene,
    doc: &Struct,
    pictures: &mut Pictures,
    fade: f32,
    other: &dyn Fn(Item) -> Option<ketcher_core::scene::Color>,
) {
    let clip = painter.clip_rect().expand(20.0);
    for mark in &scene.marks {
        match &mark.form {
            Form::Path(segs, paint) => {
                let mut paint = *paint;
                if let (Some(color), Some(stroke)) = (other(mark.item), &mut paint.stroke) {
                    *stroke = color;
                }
                path(painter, view, segs, &paint, fade, clip);
            }
            Form::Ellipse { center, radius, paint } => {
                let r = vec2(radius.x as f32, radius.y as f32) * view.scale;
                let (fill, stroke) = brush(paint, view, fade);
                painter.add(egui::epaint::EllipseShape {
                    center: view.pos(*center),
                    radius: r,
                    fill,
                    stroke,
                    angle: 0.0,
                });
            }
            Form::Rect { rect, corner, paint } => {
                let (fill, stroke) = brush(paint, view, fade);
                let corner = *corner as f32 * view.scale;
                painter.rect(view.rect(*rect), corner, fill, stroke, egui::StrokeKind::Middle);
            }
            Form::Text { pos, text, size, style, color: c, opacity } => {
                let color = color(*c).gamma_multiply(*opacity as f32 * fade);
                let at = view.pos(*pos);
                if clip.contains(at) {
                    baseline_text(painter, at, text, *size as f32 * view.scale, *style, color);
                }
            }
            Form::Image { rect, id } => {
                let Some(m) = doc.images.get(*id) else { continue };
                let rect = view.rect(*rect);
                let uv = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                match pictures.get(painter.ctx(), m) {
                    Some(t) => {
                        painter.image(t, rect, uv, Color32::WHITE.gamma_multiply(fade));
                    }
                    None => {
                        let line = Stroke::new(1.0, Color32::GRAY);
                        painter.rect_stroke(rect, 0.0, line, egui::StrokeKind::Middle);
                    }
                }
            }
        }
    }
}

pub fn baseline_text(p: &Painter, at: Pos2, text: &str, size: f32, style: Style, color: Color32) {
    let font = FontId::new(size, family(style));
    let galley = p.layout_no_wrap(text.to_string(), font, color);
    let base = galley.rows.first().and_then(|r| r.glyphs.first().map(|g| r.pos.y + g.pos.y));
    p.galley(at - vec2(0.0, base.unwrap_or(0.0)), galley, color);
}

fn brush(p: &Paint, view: &View, fade: f32) -> (Color32, Stroke) {
    let of = |c: Color| color(c).gamma_multiply(fade);
    let fill = p.fill.map_or(Color32::TRANSPARENT, of);
    let stroke = p
        .stroke
        .map_or(Stroke::NONE, |c| Stroke::new((p.width as f32 * view.scale).max(0.5), of(c)));
    (fill, stroke)
}

/// The outline of a closed shape. egui draws the sharp corners of a closed line
/// as spikes, such as the tip of a wedge, but cuts off those of an open line. So
/// this is an open one, which begins and ends halfway along a side.
fn outline(points: &[Pos2], stroke: Stroke) -> PathShape {
    let mut points = points.to_vec();
    while points.len() > 2 && points.first() == points.last() {
        points.pop();
    }
    if let (Some(first), Some(last)) = (points.first(), points.last()) {
        let seam = first.lerp(*last, 0.5);
        points.insert(0, seam);
        points.push(seam);
    }
    PathShape::line(points, stroke)
}

fn path(painter: &Painter, view: &View, segs: &[Seg], p: &Paint, fade: f32, clip: egui::Rect) {
    let (fill, stroke) = brush(p, view, fade);
    let mut line: Vec<Pos2> = Vec::new();
    let finish = |line: &mut Vec<Pos2>, closed: bool| {
        let points = std::mem::take(line);
        if points.len() < 2 || !clip.intersects(egui::Rect::from_points(&points)) {
            return;
        }
        if fill != Color32::TRANSPARENT && points.len() > 2 {
            painter.add(fill_polygon(&points, fill));
            // Meshes have hard edges; a hairline smooths them.
            if stroke.is_empty() {
                painter.add(outline(&points, Stroke::new(0.6, fill)));
            }
        }
        if stroke.is_empty() {
            return;
        }
        if let Some((on, off)) = p.dash {
            let mut points = points;
            if closed {
                points.push(points[0]);
            }
            let (on, off) = (on as f32 * view.scale, off as f32 * view.scale);
            // A line to an atom absurdly far away gets longer dashes, or egui
            // would never come to the end of it.
            let length: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
            let most = ketcher_core::scene::MOST_PIECES as f32;
            let longer = (length / (on + off) / most).max(1.0);
            if longer.is_finite() {
                painter.extend(Shape::dashed_line(&points, stroke, on * longer, off * longer));
            }
        } else if closed {
            painter.add(outline(&points, stroke));
        } else {
            painter.add(PathShape::line(points, stroke));
        }
    };
    for seg in segs {
        match seg {
            Seg::Move(a) => {
                finish(&mut line, false);
                line.push(view.pos(*a));
            }
            Seg::Line(a) => line.push(view.pos(*a)),
            Seg::Curve(a, b, c) => {
                let Some(from) = line.last().copied() else { continue };
                let points = [from, view.pos(*a), view.pos(*b), view.pos(*c)];
                let curve = CubicBezierShape::from_points_stroke(
                    points,
                    false,
                    Color32::TRANSPARENT,
                    Stroke::NONE,
                );
                line.extend(curve.flatten(Some(0.1)).into_iter().skip(1));
            }
            Seg::Close => finish(&mut line, true),
        }
    }
    finish(&mut line, false);
}

/// Fill any simple polygon, by cutting off one corner at a time.
fn fill_polygon(points: &[Pos2], color: Color32) -> Shape {
    let mut left: Vec<Pos2> = points.to_vec();
    left.dedup_by(|a, b| a.distance(*b) < 1e-3);
    let mut mesh = Mesh::default();
    let turn = |a: Pos2, b: Pos2, c: Pos2| {
        let (u, v) = (b - a, c - b);
        u.x * v.y - u.y * v.x
    };
    let n = left.len();
    let area: f32 = (0..n)
        .map(|i| {
            let (a, b) = (left[i], left[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    if area < 0.0 {
        left.reverse();
    }
    while left.len() >= 3 {
        let n = left.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
            let clear = |p: &Pos2| {
                let inside =
                    turn(a, b, *p) >= 0.0 && turn(b, c, *p) >= 0.0 && turn(c, a, *p) >= 0.0;
                !inside || *p == a || *p == b || *p == c
            };
            turn(a, b, c) >= 0.0 && left.iter().all(clear)
        });
        let i = ear.unwrap_or(0);
        let at = mesh.vertices.len() as u32;
        for p in [left[(i + n - 1) % n], left[i], left[(i + 1) % n]] {
            mesh.colored_vertex(p, color);
        }
        mesh.add_triangle(at, at + 1, at + 2);
        left.remove(i);
    }
    Shape::mesh(mesh)
}

/// Plates behind selected or hovered things.
pub struct Highlights<'a> {
    pub doc: &'a Struct,
    pub scene: &'a Scene,
    pub options: &'a Options,
}

impl Highlights<'_> {
    fn pos(&self, atom: Id) -> Vec2 {
        let group = self.doc.contracted_group_of(atom).and_then(|g| self.doc.sgroups.get(g));
        let p = group.map_or_else(|| self.doc.pos(atom), |g| self.doc.contracted_pos(g));
        p * self.options.scale
    }

    /// The marks in the middle of attachment groups. One with a bond shows its
    /// mark only when it is selected or under the pointer.
    pub fn markers(&self, painter: &Painter, view: &View, sel: &Selection, hover: Option<Item>) {
        for id in self.doc.attachment_groups.ids() {
            let item = Item::AttachmentGroup(id);
            let (selected, hovered) = (sel.contains(&item), hover == Some(item));
            let bonded = self.doc.has_haptic(id);
            let Some(center) = self.doc.group_center(id) else { continue };
            if bonded && !selected && !hovered {
                continue;
            }
            // Ketcher's drawing of it is 43 units wide.
            let unit = 2.0 * self.options.font_size as f32 * view.scale / 43.0;
            let c = view.pos(center * self.options.scale);
            let fill = if selected { SELECTED } else { Color32::WHITE };
            let edge = if hovered { Stroke::new(2.0 * unit, HOVER_LINE) } else { Stroke::NONE };
            painter.circle(c, 20.5 * unit, fill, edge);
            let color = if selected || hovered { HOVER_LINE } else { MARKER };
            let line = Stroke::new(if bonded { 2.0 } else { 1.4 } * unit, color);
            painter.circle_stroke(c, 6.5 * unit, line);
            // A cross through the circle when there is a bond, else around it.
            let (from, to) = if bonded { (0.0, 6.5) } else { (3.5, 11.5) };
            for d in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
                painter.line_segment([c + d * from * unit, c + d * to * unit], line);
            }
        }
    }

    pub fn paint(
        &self,
        painter: &Painter,
        view: &View,
        items: &Selection,
        fill: Color32,
        line: Stroke,
    ) {
        let r = self.options.font_size as f32 * view.scale;
        let plate = |a: Pos2, b: Pos2, r: f32| {
            let side = (b - a).normalized().rot90() * r;
            painter.add(PathShape::convex_polygon(
                capsule(a, b, side),
                fill,
                egui::epaint::PathStroke::from(line),
            ));
        };
        for item in items {
            match *item {
                Item::Bond(id) => {
                    let Some(b) = self.doc.bonds.get(id) else { continue };
                    if self.hidden(b.begin) && self.hidden(b.end) {
                        continue;
                    }
                    plate(view.pos(self.pos(b.begin)), view.pos(self.pos(b.end)), r * 0.55);
                }
                Item::Atom(id) if !self.doc.atoms.contains(id) => {}
                Item::Atom(id) => match self.doc.contracted_group_of(id) {
                    Some(g) => self.group(painter, view, g, fill, line),
                    None => match self.scene.labels.get(&id) {
                        // Wide labels get a plate that covers them.
                        Some(b) if b.width() > 1.1 * self.options.font_size => {
                            let pad = 0.38 * self.options.font_size;
                            let rect = view.rect(b.expand(pad, pad));
                            painter.rect(rect, 0.76 * r, fill, line, egui::StrokeKind::Middle);
                        }
                        _ => drop(painter.circle(view.pos(self.pos(id)), r, fill, line)),
                    },
                },
                Item::SGroup(id) => {
                    if self.doc.sgroups.get(id).is_some_and(SGroup::is_contracted) {
                        self.group(painter, view, id, fill, line);
                    } else if let Some(b) = self.scene.brackets.get(&id) {
                        painter.rect(view.rect(*b), 2.0, fill, line, egui::StrokeKind::Middle);
                    }
                }
                Item::SGroupData(id) => {
                    if let Some(b) = self.scene.data.get(&id) {
                        painter.rect(view.rect(*b), 2.0, fill, line, egui::StrokeKind::Middle);
                    }
                }
                Item::RGroup(n) => {
                    let of = self.doc.atoms.values().filter(|a| a.rgroup == Some(n));
                    if let Some(b) = Rect::of_points(of.map(|a| a.pos * self.options.scale)) {
                        let rect = view.rect(b.expand(20.0, 20.0));
                        painter.rect(rect, 2.0, fill, line, egui::StrokeKind::Middle);
                    }
                }
                // These have marks of their own.
                Item::Decoration | Item::AttachmentGroup(_) => {}
                Item::Haptic(id) => {
                    let ends = self.doc.haptics.get(id).map(|h| h.ends);
                    let ends = ends.map(|e| e.map(|e| self.doc.haptic_pos(e)));
                    if let Some([Some(a), Some(b)]) = ends {
                        let at = |p: Vec2| view.pos(p * self.options.scale);
                        plate(at(a), at(b), r * 0.55);
                    }
                }
                Item::Monomer(id) => {
                    if let Some(m) = self.doc.monomers.get(id) {
                        let r = 21.0 / 40.0 * self.options.scale as f32 * view.scale;
                        painter.circle(view.pos(m.pos * self.options.scale), r, fill, line);
                    }
                }
                Item::Link(id) => {
                    let mark = self.scene.marks.iter().find(|m| m.item == Item::Link(id));
                    if let Some(Form::Path(segs, _)) = mark.map(|m| &m.form) {
                        let mut from = None;
                        for seg in segs {
                            let (Seg::Move(to) | Seg::Line(to) | Seg::Curve(_, _, to)) = seg else {
                                continue;
                            };
                            if let (Some(from), Seg::Line(_)) = (from, seg) {
                                plate(view.pos(from), view.pos(*to), 0.3 * r);
                            }
                            from = Some(*to);
                        }
                    }
                }
                other => {
                    let Some(b) = self.doc.selection_bounds(&Selection::from([other])) else {
                        continue;
                    };
                    let ends = match other {
                        Item::Arrow(i) => self.doc.arrows.get(i).map(|a| a.pos),
                        Item::Shape(i) => self
                            .doc
                            .shapes
                            .get(i)
                            .filter(|s| s.mode == ShapeMode::Line)
                            .map(|s| s.pos),
                        _ => None,
                    };
                    let scale = self.options.scale;
                    if let Some([a, b]) = ends {
                        plate(view.pos(a * scale), view.pos(b * scale), r * 0.7);
                    } else {
                        let rect = view.rect(b.scale(scale)).expand(0.4 * r);
                        painter.rect(rect, 3.0, fill, line, egui::StrokeKind::Middle);
                    }
                }
            }
        }
    }

    fn hidden(&self, atom: Id) -> bool {
        self.doc.contracted_group_of(atom).is_some()
    }

    fn group(&self, painter: &Painter, view: &View, id: Id, fill: Color32, line: Stroke) {
        let Some(g) = self.doc.sgroups.get(id) else { return };
        let size = self.options.font_size;
        let label = self.doc.contracted_atom(g).and_then(|a| self.scene.labels.get(&a));
        let Some(r) = label else { return };
        let b = Rect::centered(r.center(), r.width() + size * 0.8, r.height() + size * 0.65);
        painter.rect(view.rect(b), 4.0, fill, line, egui::StrokeKind::Middle);
    }
}

/// A stadium around a line. `side` points from the line to its edge.
fn capsule(a: Pos2, b: Pos2, side: egui::Vec2) -> Vec<Pos2> {
    let arc = |c: Pos2, from: f32| {
        (0..=8).map(move |i| {
            let t = from + std::f32::consts::PI * i as f32 / 8.0;
            c + side * t.cos() - side.rot90() * t.sin()
        })
    };
    arc(b, 0.0).chain(arc(a, std::f32::consts::PI)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::epaint::{TessellationOptions, Tessellator};

    #[test]
    fn the_tip_of_a_wedge_is_not_a_spike() {
        let wedge = [pos2(50.0, 80.0), pos2(43.0, 5.0), pos2(57.0, 5.0)];
        let stroke = Stroke::new(4.0, Color32::BLACK);
        let mut drawn = Mesh::default();
        let options = TessellationOptions::default();
        Tessellator::new(1.0, options, [1, 1], Vec::new())
            .tessellate_path(&outline(&wedge, stroke), &mut drawn);
        let lowest = drawn.vertices.iter().map(|v| v.pos.y).fold(0.0, f32::max);
        // Half the line's width, and the soft edge.
        assert!((80.0..83.0).contains(&lowest), "{lowest}");
    }
}
