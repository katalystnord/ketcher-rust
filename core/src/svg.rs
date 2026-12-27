//! SVG export of a [`Scene`].

use std::fmt::Write;

use crate::geom::Rect;
use crate::model::Struct;
use crate::scene::{Color, Form, Options, Paint, Scene, Seg};

/// An SVG document of the whole structure, with a margin in pixels.
pub fn export(s: &Struct, o: &Options, margin: f64) -> String {
    let scene = Scene::new(s, o);
    let bounds = scene
        .bounds()
        .unwrap_or(Rect::centered(Default::default(), 1.0, 1.0));
    let b = bounds.expand(margin, margin);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
         width=\"{w}\" height=\"{h}\" viewBox=\"{x} {y} {w} {h}\">\n",
        x = n(b.min.x),
        y = n(b.min.y),
        w = n(b.width()),
        h = n(b.height()),
    );
    for mark in &scene.marks {
        write_form(&mut out, s, &mark.form);
    }
    out.push_str("</svg>\n");
    out
}

/// A number with at most three decimals.
fn n(v: f64) -> String {
    let t = format!("{:.3}", v + 0.0);
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" { "0".into() } else { t.into() }
}

fn hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn paint(p: &Paint) -> String {
    let mut out = format!(" fill=\"{}\"", p.fill.map_or("none".into(), hex));
    if let Some(c) = p.stroke {
        write!(
            out,
            " stroke=\"{}\" stroke-width=\"{}\"",
            hex(c),
            n(p.width)
        )
        .unwrap();
        match p.dash {
            Some((on, off)) => write!(out, " stroke-dasharray=\"{} {}\"", n(on), n(off)).unwrap(),
            None => out.push_str(" stroke-linecap=\"round\" stroke-linejoin=\"round\""),
        }
    }
    out
}

fn write_form(out: &mut String, s: &Struct, form: &Form) {
    match form {
        Form::Path(segs, p) => {
            let mut d = String::new();
            for seg in segs {
                match seg {
                    Seg::Move(a) => write!(d, "M{} {}", n(a.x), n(a.y)),
                    Seg::Line(a) => write!(d, "L{} {}", n(a.x), n(a.y)),
                    Seg::Curve(a, b, c) => {
                        let v = [a.x, a.y, b.x, b.y, c.x, c.y].map(n);
                        write!(d, "C{}", v.join(" "))
                    }
                    Seg::Close => write!(d, "Z"),
                }
                .unwrap();
            }
            writeln!(out, "<path d=\"{d}\"{}/>", paint(p)).unwrap();
        }
        Form::Ellipse {
            center,
            radius,
            paint: p,
        } => {
            let (x, y, a, b) = (n(center.x), n(center.y), n(radius.x), n(radius.y));
            writeln!(
                out,
                "<ellipse cx=\"{x}\" cy=\"{y}\" rx=\"{a}\" ry=\"{b}\"{}/>",
                paint(p)
            )
            .unwrap();
        }
        Form::Rect {
            rect,
            corner,
            paint: p,
        } => {
            let (x, y) = (n(rect.min.x), n(rect.min.y));
            let (w, h, r) = (n(rect.width()), n(rect.height()), n(*corner));
            let p = paint(p);
            writeln!(
                out,
                "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"{r}\"{p}/>"
            )
            .unwrap();
        }
        Form::Text {
            pos,
            text,
            size,
            style,
            color,
            opacity,
        } => {
            let mut extra = String::new();
            if style.bold {
                extra.push_str(" font-weight=\"bold\"");
            }
            if style.italic {
                extra.push_str(" font-style=\"italic\"");
            }
            if *opacity < 1.0 {
                write!(extra, " fill-opacity=\"{}\"", n(*opacity)).unwrap();
            }
            writeln!(
                out,
                "<text x=\"{}\" y=\"{}\" font-family=\"Arial, 'Liberation Sans', sans-serif\" \
                 font-size=\"{}\" fill=\"{}\" xml:space=\"preserve\"{extra}>{}</text>",
                n(pos.x),
                n(pos.y),
                n(*size),
                hex(*color),
                escape(text)
            )
            .unwrap();
        }
        Form::Image { rect, id } => {
            let Some(image) = s.images.get(*id) else {
                return;
            };
            let (x, y, w, h) = (
                n(rect.min.x),
                n(rect.min.y),
                n(rect.width()),
                n(rect.height()),
            );
            let (format, data) = (escape(&image.format), escape(&image.data));
            writeln!(
                out,
                "<image x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" \
                 preserveAspectRatio=\"none\" xlink:href=\"data:{format};base64,{data}\"/>"
            )
            .unwrap();
        }
    }
}
