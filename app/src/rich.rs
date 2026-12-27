//! Editing text with bold, italic, raised and lowered parts.

use std::ops::Range;
use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Color32, FontId, Galley, Stroke, TextBuffer, Ui};
use ketcher_core::font::Style;
use ketcher_core::model::{Paragraph, TextRun};

/// Text and the look of each of its characters.
#[derive(Debug, Clone, Default)]
pub struct Rich {
    pub text: String,
    /// One for each character. The text inside these is empty.
    looks: Vec<TextRun>,
    paragraphs: Vec<Paragraph>,
    /// The look of what is typed next.
    pub next: TextRun,
    pub chosen: Range<usize>,
}

impl Rich {
    pub fn new(paragraphs: &[Paragraph]) -> Rich {
        let mut out = Rich { paragraphs: paragraphs.to_vec(), ..Rich::default() };
        for (i, p) in paragraphs.iter().enumerate() {
            if i > 0 {
                out.push("\n", &TextRun::default());
            }
            for r in &p.runs {
                out.push(&r.text, &TextRun { text: String::new(), ..r.clone() });
            }
        }
        out
    }

    fn push(&mut self, text: &str, look: &TextRun) {
        self.text.push_str(text);
        self.looks.extend(text.chars().map(|_| look.clone()));
    }

    pub fn paragraphs(&self) -> Vec<Paragraph> {
        let mut out = vec![Paragraph::default()];
        for (c, look) in self.text.chars().zip(&self.looks) {
            if c == '\n' {
                out.push(Paragraph::default());
                continue;
            }
            let runs = &mut out.last_mut().expect("never empty").runs;
            match runs.last_mut() {
                Some(r) if TextRun { text: String::new(), ..r.clone() } == *look => r.text.push(c),
                _ => runs.push(TextRun { text: c.into(), ..look.clone() }),
            }
        }
        for (p, old) in out.iter_mut().zip(&self.paragraphs) {
            (p.alignment, p.indent) = (old.alignment.clone(), old.indent.clone());
        }
        out
    }

    /// Bring the looks in line with text that was typed over.
    fn follow(&mut self, before: &str) {
        let (old, new): (Vec<char>, Vec<char>) =
            (before.chars().collect(), self.text.chars().collect());
        let same = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let room = old.len().min(new.len()) - same;
        let tail = old.iter().rev().zip(new.iter().rev()).take(room);
        let end = tail.take_while(|(a, b)| a == b).count();
        let typed = vec![self.next.clone(); new.len() - end - same];
        self.looks.splice(same..old.len() - end, typed);
    }

    /// Change the look of what is selected, or of what is typed next.
    pub fn apply(&mut self, change: impl Fn(&mut TextRun)) {
        change(&mut self.next);
        let range = self.chosen.start..self.chosen.end.min(self.looks.len());
        if let Some(looks) = self.looks.get_mut(range) {
            looks.iter_mut().for_each(change);
        }
    }

    /// Put text at the cursor.
    pub fn insert(&mut self, text: &str) {
        let at = self.chosen.end.min(self.looks.len());
        let byte = self.text.char_indices().nth(at).map_or(self.text.len(), |(i, _)| i);
        self.text.insert_str(byte, text);
        let n = text.chars().count();
        self.looks.splice(at..at, vec![self.next.clone(); n]);
        self.chosen = at + n..at + n;
    }

    pub fn show(&mut self, ui: &mut Ui, size: f32) -> egui::Response {
        let before = self.text.clone();
        let mut shadow = Rich { text: String::new(), ..self.clone() };
        let mut layouter = |ui: &Ui, text: &dyn TextBuffer, _wrap: f32| -> Arc<Galley> {
            // egui lays the text out again right after a key was pressed.
            if shadow.text != text.as_str() {
                let old = if shadow.text.is_empty() { before.clone() } else { shadow.text.clone() };
                shadow.text = text.as_str().to_string();
                shadow.follow(&old);
            }
            ui.fonts_mut(|f| f.layout_job(shadow.job(size)))
        };
        let out = egui::TextEdit::multiline(&mut self.text)
            .desired_width(f32::INFINITY)
            .desired_rows(10)
            .margin(egui::vec2(7.0, 6.0))
            .layouter(&mut layouter)
            .show(ui);
        let before = std::mem::take(&mut shadow.text);
        drop(before);
        let old = shadow.looks.len();
        if old == self.text.chars().count() {
            self.looks = shadow.looks;
        }
        if let Some(c) = out.cursor_range {
            let r = c.as_sorted_char_range();
            let r = usize::from(r.start)..usize::from(r.end);
            if r != self.chosen {
                // Typing goes on in the look of what is before the cursor.
                let at = if r.is_empty() { r.start.checked_sub(1) } else { Some(r.start) };
                if let Some(look) = at.and_then(|i| self.looks.get(i)) {
                    self.next = look.clone();
                }
                self.chosen = r;
            }
        }
        out.response.response
    }

    fn job(&self, base: f32) -> LayoutJob {
        let mut job = LayoutJob::default();
        for (c, look) in self.text.chars().zip(&self.looks) {
            let size = look.size.map_or(base, |s| s as f32);
            let small = look.subscript || look.superscript;
            let style = Style { bold: look.bold, italic: look.italic };
            let family = crate::canvas::family(style);
            let format = TextFormat {
                font_id: FontId::new(if small { size * 0.6 } else { size }, family),
                color: Color32::BLACK,
                valign: if look.superscript { Align::TOP } else { Align::BOTTOM },
                underline: Stroke::NONE,
                ..TextFormat::default()
            };
            job.append(c.encode_utf8(&mut [0; 4]), 0.0, format);
        }
        job
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold(text: &str) -> TextRun {
        TextRun { text: text.into(), bold: true, ..TextRun::default() }
    }
    fn plain(text: &str) -> TextRun {
        TextRun { text: text.into(), ..TextRun::default() }
    }

    #[test]
    fn looks_stay_with_their_characters() {
        let paragraph = |runs: Vec<TextRun>| Paragraph { runs, ..Paragraph::default() };
        let start = vec![paragraph(vec![plain("ab"), bold("cd")]), paragraph(vec![plain("e")])];
        let mut r = Rich::new(&start);
        assert_eq!(r.paragraphs(), start);
        let old = std::mem::replace(&mut r.text, "aXXbcd\ne".into());
        r.follow(&old);
        assert_eq!(r.paragraphs()[0].runs, [plain("aXXb"), bold("cd")]);
        let old = std::mem::replace(&mut r.text, "aXXbd\ne".into());
        r.follow(&old);
        assert_eq!(r.paragraphs()[0].runs, [plain("aXXb"), bold("d")]);
        r.chosen = 0..1;
        r.apply(|l| l.bold = true);
        assert_eq!(r.paragraphs()[0].runs[0], bold("a"));
        r.chosen = 5..5;
        r.insert("!");
        assert_eq!(r.paragraphs()[0].runs.last(), Some(&bold("d!")));
    }
}
