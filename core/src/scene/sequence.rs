//! The sequence layout: chains as rows of letters. Sizes are Ketcher's, for a
//! scale of 40 pixels.

use std::collections::HashMap;

use super::*;
use crate::monomers::Kinds;
use crate::strands::{Block, Cell, Node, Sort};

/// How many letters fit in a row, unless it is changed.
pub const LINE: usize = 30;
/// Space between letters, and the extra gap every ten of them.
const STEP: f64 = 20.0;
const GAP: f64 = 10.0;
const EVERY: usize = 10;
/// Where the first letter sits, and how far apart the rows are.
const START: Vec2 = Vec2 { x: 41.5, y: 41.5 };
const ROW: f64 = 47.0;
/// The second strand, and the room a row with one takes up.
pub const UNDER: f64 = 30.0;
const DOUBLE: f64 = 53.0;
const BETWEEN_CHAINS: f64 = 33.0;

const LETTER: f64 = 20.0;
const COUNTER: f64 = 12.0;
const INK: Color = [0x33, 0x33, 0x33];
const NUMBER: Color = [0x7c, 0x7c, 0x7f];
const MODIFIED: Color = [0xca, 0xd3, 0xdd];
const EDGE: Color = [0x58, 0x58, 0x58];
const BOLD: Style = Style { bold: true, italic: false };

/// Where one letter of a block sits, and what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct Letter {
    pub at: Vec2,
    pub node: Node,
    /// Which strand it is on.
    pub row: usize,
    /// Which column of its block it is in.
    pub index: usize,
    /// Which block, counting from the top.
    pub block: usize,
}

/// A place in the layout where a letter sits, or could.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    pub at: Vec2,
    pub block: usize,
    /// Which column of the block, or none for the empty place at its end.
    pub column: Option<usize>,
    pub is_double: bool,
}

/// Lay the blocks out, in pixels at Ketcher's scale, with every place a letter
/// sits or could, the empty one at the end of each chain included.
pub fn layout(blocks: &[Block], line: usize) -> (Vec<Letter>, Vec<Slot>) {
    let (mut out, mut cells) = (Vec::new(), Vec::new());
    let mut y = START.y;
    for (b, block) in blocks.iter().enumerate() {
        // One more cell at the end, to type into.
        let count = block.columns.len() + 1;
        for part in (0..count).collect::<Vec<usize>>().chunks(line.max(1)) {
            for (i, c) in part.iter().enumerate() {
                let x = START.x + i as f64 * STEP + (i / EVERY) as f64 * GAP;
                let column = (*c < block.columns.len()).then_some(*c);
                cells.push(Slot { at: v2(x, y), block: b, column, is_double: block.is_double });
                let Some(column) = block.columns.get(*c) else { continue };
                for (row, cell) in column.iter().enumerate() {
                    let Cell::Node(node) = cell else { continue };
                    let at = v2(x, y + if row == 1 { UNDER } else { 0.0 });
                    out.push(Letter { at, node: node.clone(), row, index: *c, block: b });
                }
            }
            y += ROW + if block.is_double { DOUBLE } else { 0.0 };
        }
        y += BETWEEN_CHAINS;
    }
    (out, cells)
}

impl Letter {
    /// Counting from the start of the strand, over the letters that count.
    fn numbered(&self) -> bool {
        matches!(self.node.sort, Sort::Peptide | Sort::Nucleotide | Sort::Nucleoside | Sort::Whole)
    }
}

impl Builder<'_> {
    pub(super) fn sequence(&mut self) {
        let s = self.s;
        let kinds = Kinds::of(s);
        let k = self.o.scale / 40.0;
        let (letters, cells) = layout(&s.blocks(&kinds), self.o.line);
        let numbers = numbering(&letters);
        for (i, l) in letters.iter().enumerate() {
            let item = Item::Monomer(l.node.first);
            let at = l.at * k;
            let cell = Rect::new(at + v2(-4.0, -16.0) * k, at + v2(16.0, 4.0) * k);
            self.scene.letters.insert(l.node.first, cell);
            let [base, sugar, phosphate] = l.node.modified;
            if base && l.node.is_nucleic() {
                let paint = Paint { stroke: None, width: 0.0, fill: Some(MODIFIED), dash: None };
                let back = Rect::new(at + v2(-2.0, -16.0) * k, at + v2(14.0, 4.0) * k);
                self.add(item, DATA, Form::Rect { rect: back, corner: 2.0 * k, paint });
            }
            if sugar {
                let paint = Paint { stroke: Some(EDGE), width: k, fill: None, dash: None };
                let back = Rect::new(at + v2(-2.0, -16.0) * k, at + v2(14.0, 4.0) * k);
                self.add(item, DATA, Form::Rect { rect: back, corner: 2.0 * k, paint });
            }
            // Ketcher writes these in a typeface whose letters are all the
            // same width; ours are not, so each one is centered in its place.
            let wide = font::width(&l.node.letter, LETTER * k, BOLD);
            let left = at + v2((12.0 * k - wide) / 2.0, 0.0);
            self.add(
                item,
                DATA,
                Form::Text {
                    pos: left,
                    text: l.node.letter.clone(),
                    size: LETTER * k,
                    style: BOLD,
                    color: INK,
                    opacity: 1.0,
                },
            );
            // A modified amino acid is underlined; a modified part of a
            // nucleotide gets a ring, filled when it is the phosphate.
            if l.node.sort == Sort::Peptide && base {
                let paint = Paint { stroke: Some(INK), width: 1.7 * k, fill: None, dash: None };
                let line =
                    vec![Seg::Move(at + v2(0.0, 3.0) * k), Seg::Line(at + v2(12.0, 3.0) * k)];
                self.path(item, DATA, line, paint);
            }
            let ring = match l.node.sort {
                Sort::Nucleotide => phosphate.then_some(true),
                Sort::Nucleoside => l.node.is_bare.then_some(false),
                _ => None,
            };
            if let Some(filled) = ring {
                let fill = filled.then_some(EDGE);
                let stroke = (!filled).then_some(EDGE);
                let paint = Paint { stroke, width: k, fill, dash: None };
                let center = at + v2(12.0, -17.0) * k;
                self.add(item, DATA, Form::Ellipse { center, radius: v2(3.0, 3.0) * k, paint });
            }
            if let Some(n) = numbers[i] {
                let up = if l.row == 1 { 24.0 } else { -24.0 };
                let pos = at + v2(2.0, up) * k;
                let text = n.to_string();
                let size = COUNTER * k;
                let form = Form::Text { pos, text, size, style: BOLD, color: NUMBER, opacity: 1.0 };
                self.add(item, DATA, form);
            }
        }
        self.strand_bonds(&letters, k);
        for slot in cells {
            let at = slot.at * k;
            self.scene.cells.push(Rect::new(at + v2(-4.0, -16.0) * k, at + v2(16.0, 4.0) * k));
        }
    }

    /// Dashed marks between the two strands, where their bases pair.
    fn strand_bonds(&mut self, letters: &[Letter], k: f64) {
        let find = |row: usize, index: usize| {
            letters.iter().find(|l| l.row == row && l.index == index).map(|l| l.at)
        };
        for l in letters.iter().filter(|l| l.row == 0) {
            let Some(under) = find(1, l.index) else { continue };
            let paired = |a: &Node, b: &Node| {
                let (Some(x), Some(y)) = (a.base, b.base) else { return false };
                self.s.links.values().any(|l| l.is_hydrogen() && l.joins(x, y))
            };
            let other = letters.iter().find(|o| o.row == 1 && o.index == l.index);
            if !other.is_some_and(|o| paired(&l.node, &o.node)) {
                continue;
            }
            let dash = Some((2.0 * k, 2.0 * k));
            let paint = Paint { stroke: Some(INK), width: k, fill: None, dash };
            let x = l.at.x + 6.0;
            let way =
                vec![Seg::Move(v2(x, l.at.y + 3.0) * k), Seg::Line(v2(x, under.y - 15.0) * k)];
            self.path(Item::Decoration, DATA, way, paint);
        }
    }
}

/// The number shown above each letter, where one is shown. Numbers count the
/// amino acids or nucleotides of a strand, and are drawn at its ends, beside
/// anything that is neither, and every tenth.
fn numbering(letters: &[Letter]) -> Vec<Option<usize>> {
    let mut counts: HashMap<(usize, usize), usize> = HashMap::new();
    let mut at: Vec<usize> = Vec::with_capacity(letters.len());
    for l in letters {
        let n = counts.entry((l.block, l.row)).or_default();
        if l.numbered() {
            *n += 1;
        }
        at.push(*n);
    }
    let shown = |i: usize| {
        let me = &letters[i];
        if !me.numbered() {
            return false;
        }
        let same = |j: &usize| letters[*j].row == me.row && letters[*j].block == me.block;
        let ends = |j: Option<usize>| j.is_none_or(|j| !letters[j].numbered());
        ends((0..i).rev().find(same))
            || ends((i + 1..letters.len()).find(same))
            || at[i].is_multiple_of(EVERY)
    };
    (0..letters.len()).map(|i| shown(i).then_some(at[i])).collect()
}
