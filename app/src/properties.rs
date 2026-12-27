//! The properties of a macromolecule, worked out by Indigo and shown in a
//! window at the foot of the canvas.

use std::time::{Duration, Instant};

use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use ketcher_core::ket;
use ketcher_core::properties::{Chain, read};

use crate::app::Ketcher;
use crate::theme;
use crate::worker::{Output, Purpose};

/// Concentrations are given in one of these.
#[derive(Clone, Copy, PartialEq)]
pub enum Molar {
    Nano,
    Micro,
    Milli,
}

impl Molar {
    pub fn name(self) -> &'static str {
        match self {
            Molar::Nano => "nM",
            Molar::Micro => "\u{3bc}M",
            Molar::Milli => "mM",
        }
    }

    /// How many of these make one mole per liter.
    fn per_liter(self) -> f64 {
        match self {
            Molar::Nano => 1e9,
            Molar::Micro => 1e6,
            Molar::Milli => 1e3,
        }
    }
}

pub const UNITS: [Molar; 3] = [Molar::Nano, Molar::Micro, Molar::Milli];

/// What the properties window keeps between frames.
pub struct Measuring {
    pub shown: bool,
    /// What Indigo last said, chain by chain.
    pub chains: Vec<Chain>,
    /// Peptides or RNA and DNA.
    pub tab: usize,
    /// Unipositive ions, and the oligonucleotide itself.
    pub ions: (String, Molar),
    pub oligos: (String, Molar),
    /// The state of the document the answer is for, and when to ask again.
    had: u64,
    ask_at: Option<Instant>,
}

impl Default for Measuring {
    fn default() -> Measuring {
        Measuring {
            shown: false,
            chains: Vec::new(),
            tab: 0,
            ions: ("140".into(), Molar::Milli),
            oligos: ("200".into(), Molar::Nano),
            had: u64::MAX,
            ask_at: None,
        }
    }
}

/// Grams per mole, written the way Ketcher writes them.
fn mass_text(mass: f64) -> String {
    let (scale, unit) = match mass {
        m if m < 1e3 => (1.0, "Da"),
        m if m < 1e6 => (1e3, "kDa"),
        _ => (1e6, "MDa"),
    };
    format!("{:.2} {unit}", mass / scale)
}

const ROW: f32 = 22.0;
const INK: Color32 = Color32::from_rgb(0x58, 0x58, 0x58);

impl Ketcher {
    fn concentration(&self, which: &(String, Molar)) -> f64 {
        which.0.replace(',', ".").parse::<f64>().unwrap_or(0.0) / which.1.per_liter()
    }

    /// Ask Indigo again, once the drawing has stood still for a moment.
    pub fn measure_soon(&mut self) {
        self.measuring.ask_at = Some(Instant::now() + Duration::from_millis(400));
    }

    /// Send the question when its moment has come.
    pub fn measure(&mut self, ctx: &egui::Context) {
        if !self.measuring.shown || !self.is_macro {
            return;
        }
        if self.measuring.had != self.editor.revision {
            self.measuring.had = self.editor.revision;
            self.measure_soon();
        }
        let Some(at) = self.measuring.ask_at else { return };
        if Instant::now() < at {
            ctx.request_repaint_after(at - Instant::now());
            return;
        }
        self.measuring.ask_at = None;
        let part = self.chosen_part();
        if part.monomers.is_empty() {
            self.measuring.chains.clear();
            return;
        }
        let (ket, set) = (ket::write(&part), self.settings.engine());
        let upc = self.concentration(&self.measuring.ions);
        let nac = self.concentration(&self.measuring.oligos);
        self.worker.run(Purpose::MacroValues, move |e| {
            e.macro_properties(&ket, upc, nac, &set).map(Output::Text)
        });
    }

    /// Indigo answered.
    pub fn measured(&mut self, json: &str) {
        self.measuring.chains = read(json);
        let first = self.measuring.chains.first();
        // Show the tab there is something in.
        if let Some(c) = first
            && !c.has_peptides()
            && c.has_nucleotides()
        {
            self.measuring.tab = 1;
        }
    }

    /// The window itself, at the foot of the canvas.
    pub fn properties_window(&mut self, ui: &mut Ui, canvas: Rect) {
        if !self.measuring.shown {
            return;
        }
        // The peptide side has a row more in it than the nucleic one.
        let high = if self.measuring.tab == 0 { 224.0 } else { 196.0 };
        let size = vec2(640.0, high);
        let at = pos2(canvas.left() + 8.0, canvas.bottom() - size.y - 8.0);
        let rect = Rect::from_min_size(at, size);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(*ui.layout()));
        ui.painter().rect_filled(rect, 8.0, Color32::WHITE);
        ui.painter().rect_stroke(
            rect,
            8.0,
            Stroke::new(1.0, theme::LINE),
            egui::StrokeKind::Inside,
        );
        ui.allocate_space(vec2(size.x, 0.0));
        // Each tab shows the first chain that has something of its kind.
        let want = |c: &&Chain| {
            if self.measuring.tab == 0 { c.has_peptides() } else { c.has_nucleotides() }
        };
        let chain = self.measuring.chains.iter().find(want).cloned();
        ui.vertical(|ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                match &chain {
                    Some(c) => self.heading(ui, c),
                    None => {
                        let text = egui::RichText::new("No Data Available").color(INK).strong();
                        ui.label(text);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(6.0);
                    if theme::icon_button(ui, "close", "Close", false).clicked() {
                        self.measuring.shown = false;
                    }
                });
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                theme::tabs(ui, &mut self.measuring.tab, &["Peptides", "RNA/DNA"]);
            });
            ui.add_space(4.0);
            match (chain, self.measuring.tab) {
                (Some(c), 0) => self.peptide_properties(ui, &c),
                (Some(c), _) => self.nucleic_properties(ui, &c),
                (None, 0) => nothing_here(ui, "Select monomer, chain or part of a chain"),
                (None, _) => nothing_here(
                    ui,
                    "Select a nucleotide/nucleoside, chain or part of a chain containing \
                     nucleotides/nucleosides",
                ),
            }
        });
    }

    /// The formula and the mass, across the top.
    fn heading(&mut self, ui: &mut Ui, c: &Chain) {
        let formula = if c.formula.is_empty() { "-".to_string() } else { c.formula.clone() };
        ui.label(egui::RichText::new(formula).color(INK).strong().size(14.0));
        if let Some(m) = c.mass {
            ui.label("|");
            ui.label(egui::RichText::new(mass_text(m)).color(INK));
        }
    }

    fn peptide_properties(&mut self, ui: &mut Ui, c: &Chain) {
        if !c.has_peptides() {
            return nothing_here(ui, "Select monomer, chain or part of a chain");
        }
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            value(ui, "Isoelectric Point", c.pka.map(|v| format!("{v:.2}")));
            ui.add_space(10.0);
            value(ui, "Extinction Coef.(1/Mcm)", c.extinction.map(|v| format!("{v:.0}")));
        });
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            counts(ui, &c.peptides, 350.0);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add_space(4.0);
                ui.label(egui::RichText::new("Hydrophobicity").color(INK).size(11.0));
                hydrophobicity(ui, &c.hydrophobicity, vec2(240.0, 72.0));
            });
        });
    }

    fn nucleic_properties(&mut self, ui: &mut Ui, c: &Chain) {
        if !c.has_nucleotides() {
            let text = "Select a nucleotide/nucleoside, chain or part of a chain containing \
                        nucleotides/nucleosides";
            return nothing_here(ui, text);
        }
        let mut again = false;
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.vertical(|ui| {
                value(ui, "Melting Temp. (\u{b0}C)", c.melting.map(|v| format!("{v:.1}")));
                again |= concentration(ui, "[Unipositive Ions]", &mut self.measuring.ions);
                again |= concentration(ui, "[Oligonucleotides]", &mut self.measuring.oligos);
            });
            ui.add_space(10.0);
            ui.vertical(|ui| {
                counts(ui, &c.nucleotides, 260.0);
            });
        });
        if again {
            self.measure_soon();
        }
    }
}

fn nothing_here(ui: &mut Ui, text: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.add_space(8.0);
        ui.label(egui::RichText::new(text).color(INK).size(11.0));
    });
}

/// One named value, or a dash when Indigo gave none.
fn value(ui: &mut Ui, name: &str, text: Option<String>) {
    ui.horizontal(|ui| {
        ui.set_height(ROW);
        ui.label(egui::RichText::new(name).color(INK).size(11.0));
        ui.label(egui::RichText::new(text.unwrap_or_else(|| "-".into())).strong().size(11.0));
    });
}

/// A number with a unit beside it. Says whether it changed.
fn concentration(ui: &mut Ui, name: &str, which: &mut (String, Molar)) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.set_height(ROW);
        ui.label(egui::RichText::new(name).color(INK).size(11.0));
        changed |= ui.add(theme::line(&mut which.0).desired_width(44.0)).changed();
        for unit in UNITS {
            if theme::button(ui, unit.name(), which.1 == unit, true).clicked() {
                which.1 = unit;
                changed = true;
            }
        }
    });
    changed
}

/// How many of each monomer, as bars with the count above them.
fn counts(ui: &mut Ui, all: &[(String, u64)], room: f32) {
    let width = (room / all.len().max(1) as f32).min(22.0);
    let (rect, _) = ui.allocate_exact_size(vec2(room, 102.0), Sense::hover());
    let painter = ui.painter();
    let most = all.iter().map(|(_, n)| *n).max().unwrap_or(1).max(1) as f32;
    let small = FontId::proportional(10.0);
    for (i, (name, n)) in all.iter().enumerate() {
        let x = rect.left() + i as f32 * width + width / 2.0;
        let high = (*n as f32 / most) * 46.0;
        let half = (width / 2.5).min(6.0);
        let foot = rect.bottom() - 30.0;
        let bar = Rect::from_min_max(pos2(x - half, foot - high), pos2(x + half, foot));
        painter.rect_filled(bar, 1.0, theme::PRIMARY);
        let top = pos2(x, bar.top() - 2.0);
        painter.text(top, Align2::CENTER_BOTTOM, n.to_string(), small.clone(), INK);
        painter.text(pos2(x, foot + 2.0), Align2::CENTER_TOP, name, small.clone(), INK);
    }
}

/// The hydrophobicity along the chain, as a line.
fn hydrophobicity(ui: &mut Ui, scores: &[f64], size: egui::Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, theme::LIGHT);
    if scores.len() < 2 {
        return;
    }
    let (low, high) = scores.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let span = (high - low).max(0.001);
    let at = |i: usize, v: f64| -> Pos2 {
        let x = rect.left() + 4.0 + (i as f32 / (scores.len() - 1) as f32) * (rect.width() - 8.0);
        let y = rect.bottom() - 4.0 - ((v - low) / span) as f32 * (rect.height() - 8.0);
        pos2(x, y)
    };
    let line: Vec<Pos2> = scores.iter().enumerate().map(|(i, v)| at(i, *v)).collect();
    painter.add(egui::Shape::line(line, Stroke::new(1.5, theme::PRIMARY)));
}
