//! Chains read as letters, strands lined up with what they pair with, and
//! antisense strands.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::geom::v2;
use crate::model::{Id, Struct};
use crate::monomers::{Class, Joint, Kind, Kinds, Library, Link, LinkEnd, STEP};

/// Which letters typing puts on the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typing {
    Rna,
    Dna,
    Peptide,
}

impl Typing {
    pub fn name(self) -> &'static str {
        match self {
            Typing::Rna => "RNA",
            Typing::Dna => "DNA",
            Typing::Peptide => "Peptide",
        }
    }

    fn sugar(self) -> &'static str {
        if self == Typing::Dna { "dR" } else { "R" }
    }
}

/// What one letter of a sequence stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// Sugar, base and the phosphate that leads on to the next one.
    Nucleotide,
    /// Sugar and base.
    Nucleoside,
    /// A nucleotide that is one monomer.
    Whole,
    Peptide,
    /// A phosphate at the end of a chain.
    Phosphate,
    /// Everything without a letter of its own, as one.
    Linker,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub sort: Sort,
    pub letter: String,
    /// Its monomers along the chain, then its base.
    pub monomers: Vec<Id>,
    /// Those bonded to what comes before and after.
    pub first: Id,
    pub last: Id,
    /// What pairs with the other strand.
    pub base: Option<Id>,
    /// Whether base (or amino acid), sugar and phosphate are modified.
    pub modified: [bool; 3],
    /// It leads on to the next nucleotide without a phosphate.
    pub is_bare: bool,
}

impl Node {
    pub fn is_nucleic(&self) -> bool {
        matches!(self.sort, Sort::Nucleotide | Sort::Nucleoside)
    }
    /// Along the chain, without the base.
    fn backbone(&self) -> &[Id] {
        let n = self.monomers.len() - usize::from(self.is_nucleic());
        &self.monomers[..n]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Node(Node),
    /// The chain goes on, past something the other strand has more of.
    Dash,
    Blank,
}

impl Cell {
    pub fn node(&self) -> Option<&Node> {
        if let Cell::Node(n) = self { Some(n) } else { None }
    }
}

/// Chains that belong together: one, or two strands one above the other. The
/// lower strand runs from right to left.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub columns: Vec<[Cell; 2]>,
    pub is_double: bool,
}

/// Chains of a block from left to right, the lower ones turned around.
struct Group([Vec<Vec<Node>>; 2]);

/// The letter of the base that pairs with this one.
pub fn complement(letter: &str, is_dna: bool) -> Option<&'static str> {
    Some(match letter {
        "A" if is_dna => "T",
        "A" => "U",
        "C" => "G",
        "G" => "C",
        "T" | "U" => "A",
        "N" => "N",
        "B" => "V",
        "D" => "H",
        "H" => "D",
        "K" => "M",
        "W" => "W",
        "Y" => "R",
        "M" => "K",
        "R" => "Y",
        "S" => "S",
        "V" => "B",
        _ => return None,
    })
}

/// Line up two rows by the pairs between them. What comes before a pair keeps
/// close to it, and the rest follows the last one.
fn align(n: usize, m: usize, pairs: &[(usize, usize)]) -> Vec<[Option<usize>; 2]> {
    let mut out = Vec::new();
    let (mut a, mut b) = (0, 0);
    for &(x, y) in pairs {
        if x < a || y < b {
            continue;
        }
        let (over, under) = (x - a, y - b);
        let long = over.max(under);
        for i in 0..long {
            let at =
                |from: usize, count: usize| (i + count >= long).then(|| from + i + count - long);
            out.push([at(a, over), at(b, under)]);
        }
        out.push([Some(x), Some(y)]);
        (a, b) = (x + 1, y + 1);
    }
    for i in 0..(n - a).max(m - b) {
        out.push([Some(a + i).filter(|i| *i < n), Some(b + i).filter(|i| *i < m)]);
    }
    out
}

impl Struct {
    /// The nodes of every chain, from top to bottom.
    pub fn sequences(&self, kinds: &Kinds) -> Vec<Vec<Node>> {
        let at = self.at_points();
        let of: BTreeMap<Id, Kind> =
            self.monomers.iter().map(|(id, m)| (id, kinds.get(m))).collect();
        let class = |id: Id| of.get(&id).filter(|k| !k.is_unresolved).map(|k| k.class);
        let base_of = |id: Id| {
            let (b, _) = *at.get(&(id, "R3")).filter(|_| class(id) == Some(Class::Sugar))?;
            (class(b) == Some(Class::Base)).then_some(b)
        };
        let hanging: BTreeSet<Id> = self.monomers.ids().filter_map(base_of).collect();
        let mut chains = self.chains();
        chains.retain(|c| !c.iter().all(|id| hanging.contains(id)));
        // From the top, and a little from the left.
        let weight = |c: &Vec<Id>| {
            let p = self.monomers.get(c[0]).map_or(v2(0.0, 0.0), |m| m.pos);
            p.y + 0.01 * p.x
        };
        chains.sort_by(|a, b| weight(a).total_cmp(&weight(b)));

        let read = |chain: Vec<Id>| {
            let mut out: Vec<Node> = Vec::new();
            let is_linker = |id: Id| match class(id) {
                Some(Class::Sugar) => base_of(id).is_none(),
                c => matches!(c, Some(Class::Chem | Class::Phosphate | Class::Base)),
            };
            let mut i = 0;
            while let Some(&id) = chain.get(i) {
                let kind = &of[&id];
                let next = chain.get(i + 1).copied();
                let mut node = Node {
                    sort: Sort::Linker,
                    letter: "@".into(),
                    monomers: vec![id],
                    first: id,
                    last: id,
                    base: None,
                    modified: [false; 3],
                    is_bare: false,
                };
                let letter = |id: Id, k: &Kind| {
                    let own = if k.choices > 0 {
                        self.monomers.get(id).map(|m| m.alias.clone())
                    } else {
                        Some(k.analog.clone())
                    };
                    own.filter(|l| l.chars().count() == 1).unwrap_or_else(|| "@".into())
                };
                let changed = |k: &Kind| k.is_modified && k.choices == 0;
                match class(id) {
                    None => (node.sort, node.letter) = (Sort::Unknown, "?".into()),
                    Some(Class::Peptide) => {
                        (node.sort, node.letter) = (Sort::Peptide, letter(id, kind));
                        node.modified[0] = changed(kind) && node.letter != "@";
                    }
                    Some(Class::Nucleotide) => {
                        (node.sort, node.letter) = (Sort::Whole, letter(id, kind));
                        node.base = Some(id);
                    }
                    Some(Class::Sugar) if base_of(id).is_some() => {
                        let base = base_of(id).expect("just seen");
                        (node.sort, node.letter) = (Sort::Nucleoside, letter(base, &of[&base]));
                        node.modified = [changed(&of[&base]), changed(kind), false];
                        node.base = Some(base);
                        let phosphate = next.filter(|n| class(*n) == Some(Class::Phosphate));
                        if let Some(p) = phosphate.filter(|_| i + 2 < chain.len()) {
                            node.sort = Sort::Nucleotide;
                            node.modified[2] = changed(&of[&p]);
                            node.monomers.push(p);
                            node.last = p;
                        }
                        node.is_bare = next.is_some() && phosphate.is_none();
                        node.monomers.push(base);
                    }
                    Some(c) => {
                        let opens = out
                            .last()
                            .is_none_or(|n| matches!(n.sort, Sort::Nucleoside | Sort::Whole));
                        let leads = next.is_none_or(|n| {
                            matches!(class(n), Some(Class::Peptide | Class::Nucleotide))
                                || base_of(n).is_some()
                        });
                        if c == Class::Phosphate && opens && leads {
                            (node.sort, node.letter) = (Sort::Phosphate, "p".into());
                        } else {
                            let rest = chain[i + 1..].iter().copied();
                            node.monomers.extend(rest.take_while(|id| is_linker(*id)));
                            node.last = *node.monomers.last().expect("one at least");
                        }
                    }
                }
                i += node.monomers.len() - usize::from(node.is_nucleic());
                out.push(node);
            }
            out
        };
        chains.into_iter().map(read).collect()
    }

    /// The monomers of the letter this one belongs to.
    pub fn node_of(&self, id: Id, kinds: &Kinds) -> Vec<Id> {
        let has = |n: &&Node| n.monomers.contains(&id);
        let found = self.sequences(kinds).into_iter().flatten().find(|n| has(&n));
        found.map_or_else(|| vec![id], |n| n.monomers)
    }

    /// Hydrogen bonds between bases that can pair.
    fn pairs_of(&self, chains: &[Vec<Node>]) -> Vec<[(usize, usize); 2]> {
        let mut places: HashMap<Id, (usize, usize)> = HashMap::new();
        for (c, chain) in chains.iter().enumerate() {
            for (i, n) in chain.iter().enumerate() {
                places.extend(n.base.map(|b| (b, (c, i))));
            }
        }
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for l in self.links.values().filter(|l| l.is_hydrogen()) {
            let place = |i: usize| l.ends[i].monomer().and_then(|m| places.get(&m).copied());
            if let (Some(a), Some(b)) = (place(0), place(1)) {
                // The first bond of a base counts.
                if a.0 != b.0 && !seen.contains(&a) && !seen.contains(&b) {
                    seen.extend([a, b]);
                    out.push([a, b]);
                }
            }
        }
        out
    }

    /// Which chains pair with which.
    fn groups(&self, kinds: &Kinds) -> Vec<Group> {
        let chains = self.sequences(kinds);
        let pairs = self.pairs_of(&chains);
        // Pairs of one chain with another, along the first.
        let between = |a: usize, b: usize| {
            let mut out: Vec<(usize, usize)> = pairs
                .iter()
                .filter_map(|[x, y]| match (x.0 == a && y.0 == b, x.0 == b && y.0 == a) {
                    (true, _) => Some((x.1, y.1)),
                    (_, true) => Some((y.1, x.1)),
                    _ => None,
                })
                .collect();
            out.sort_unstable();
            out
        };
        // Strands run against each other.
        let is_pair = |a: usize, b: usize| {
            let p = between(a, b);
            !p.is_empty() && p.windows(2).all(|w| w[1].1 < w[0].1)
        };
        let mut partners: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); chains.len()];
        for [x, y] in &pairs {
            if !partners[x.0].contains(&y.0) && is_pair(x.0, y.0) {
                partners[x.0].insert(y.0);
                partners[y.0].insert(x.0);
            }
        }
        // The larger one is above, or else the one that was drawn above.
        let size = |c: usize| -> usize {
            let of = |n: &Node| if n.sort == Sort::Whole { 3 } else { n.monomers.len() };
            chains[c].iter().map(of).sum()
        };
        let mut side: Vec<Option<usize>> = vec![None; chains.len()];
        let mut out = Vec::new();
        for start in 0..chains.len() {
            if side[start].is_some() {
                continue;
            }
            side[start] = Some(0);
            let (mut all, mut next) = (vec![start], 0);
            while let Some(&c) = all.get(next) {
                next += 1;
                for &p in &partners[c] {
                    if side[p].is_none() {
                        side[p] = side[c].map(|s| 1 - s);
                        all.push(p);
                    }
                }
            }
            all.sort_unstable();
            let largest = all.iter().copied().rev().max_by_key(|c| size(*c)).expect("one");
            let above = side[largest].expect("set");
            // From left to right, by where they pair with one already placed.
            let mut rows: [Vec<usize>; 2] = [vec![largest], Vec::new()];
            let mut queue = vec![(largest, 0)];
            while let Some((c, row)) = queue.pop() {
                let place = |other: usize| {
                    let p = between(c, other);
                    // The lower row is read backwards.
                    let at = if row == 0 { p.first() } else { p.last() };
                    at.map(|p| if row == 0 { p.0 } else { chains[c].len() - p.0 })
                };
                for &p in &partners[c] {
                    let is_new = !rows[0].contains(&p) && !rows[1].contains(&p);
                    if !is_new || side[p] != Some(if row == 0 { 1 - above } else { above }) {
                        continue;
                    }
                    let to = &mut rows[1 - row];
                    let after =
                        to.iter().position(|o| partners[c].contains(o) && place(*o) > place(p));
                    let last = to.iter().rposition(|o| partners[c].contains(o));
                    to.insert(after.or(last.map(|i| i + 1)).unwrap_or(to.len()), p);
                    queue.push((p, 1 - row));
                }
            }
            let take = |row: usize| {
                let of = rows[row].iter().map(|c| {
                    let mut nodes = chains[*c].clone();
                    if row == 1 {
                        nodes.reverse();
                    }
                    nodes
                });
                of.collect::<Vec<_>>()
            };
            out.push(Group([take(0), take(1)]));
        }
        self.in_reading_order(out)
    }

    /// Ketcher's order for chains: where each one sits, counting y far more
    /// than x, except that a chain a side connection leads to is read right
    /// after the chain it leaves.
    fn in_reading_order(&self, groups: Vec<Group>) -> Vec<Group> {
        fn ids(g: &Group) -> impl Iterator<Item = Id> + '_ {
            g.0.iter().flatten().flatten().flat_map(|n| n.monomers.iter().copied())
        }
        let mut owner: HashMap<Id, usize> = HashMap::new();
        for (i, g) in groups.iter().enumerate() {
            owner.extend(ids(g).map(|m| (m, i)));
        }
        let weight = |g: &Group| {
            let first = ids(g).next();
            let at = first.and_then(|m| self.monomers.get(m)).map_or(v2(0.0, 0.0), |m| m.pos);
            (at.y + 0.01 * at.x, first.unwrap_or_default())
        };
        let mut order: Vec<usize> = (0..groups.len()).collect();
        order.sort_by(|a, b| {
            let (x, y) = (weight(&groups[*a]), weight(&groups[*b]));
            x.0.total_cmp(&y.0).then(x.1.cmp(&y.1))
        });
        // Which groups a side connection leads to, in the order they are met.
        let sides = |g: &Group| {
            let mut out: Vec<usize> = Vec::new();
            for m in ids(g) {
                let here = owner.get(&m).copied();
                let links = self.links.values().filter(|l| !l.is_hydrogen());
                for l in links.filter(|l| l.ends.iter().any(|e| e.monomer() == Some(m))) {
                    let other = l.ends.iter().filter_map(LinkEnd::monomer).find(|o| *o != m);
                    let to = other.and_then(|o| owner.get(&o).copied());
                    if let Some(to) = to.filter(|t| Some(*t) != here && !out.contains(t)) {
                        out.push(to);
                    }
                }
            }
            out
        };
        let mut taken = vec![false; groups.len()];
        let mut read: Vec<usize> = Vec::new();
        for at in order {
            for next in std::iter::once(at).chain(sides(&groups[at])) {
                if !std::mem::replace(&mut taken[next], true) {
                    read.push(next);
                }
            }
        }
        let mut left: Vec<Option<Group>> = groups.into_iter().map(Some).collect();
        read.into_iter().filter_map(|i| left[i].take()).collect()
    }

    /// Pairs between two rows, from left to right.
    fn matches(&self, rows: [&[Option<Id>]; 2]) -> Vec<(usize, usize)> {
        let find = |row: &[Option<Id>]| -> HashMap<Id, usize> {
            row.iter().enumerate().filter_map(|(i, id)| Some(((*id)?, i))).collect()
        };
        let places = rows.map(find);
        let mut out: Vec<(usize, usize)> = Vec::new();
        for l in self.links.values().filter(|l| l.is_hydrogen()) {
            let ends = [l.ends[0].monomer(), l.ends[1].monomer()];
            if let [Some(a), Some(b)] = ends {
                for (a, b) in [(a, b), (b, a)] {
                    if let (Some(x), Some(y)) = (places[0].get(&a), places[1].get(&b)) {
                        out.push((*x, *y));
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// The chains as rows of letters.
    pub fn blocks(&self, kinds: &Kinds) -> Vec<Block> {
        let at = self.at_points();
        let follows = |a: &Node, b: &Node| at.get(&(a.last, "R2")) == Some(&(b.first, "R1"));
        let block = |Group(rows): Group| {
            let is_double = !rows[1].is_empty();
            let rows = rows.map(|r| r.into_iter().flatten().collect::<Vec<Node>>());
            let bases = rows.each_ref().map(|r| r.iter().map(|n| n.base).collect::<Vec<_>>());
            let pairs = self.matches([&bases[0], &bases[1]]);
            let places = align(rows[0].len(), rows[1].len(), &pairs);
            let mut columns: Vec<[Cell; 2]> = places
                .into_iter()
                .map(|p| {
                    [0, 1].map(|r| p[r].map_or(Cell::Blank, |i| Cell::Node(rows[r][i].clone())))
                })
                .collect();
            for row in 0..2 {
                let mut last: Option<usize> = None;
                for i in 0..columns.len() {
                    let Cell::Node(n) = &columns[i][row] else { continue };
                    if let Some(l) = last.filter(|l| l + 1 < i) {
                        let before = columns[l][row].node().expect("a node");
                        let on = if row == 0 { follows(before, n) } else { follows(n, before) };
                        if on {
                            columns[l + 1..i].iter_mut().for_each(|c| c[row] = Cell::Dash);
                        }
                    }
                    last = Some(i);
                }
            }
            Block { columns, is_double }
        };
        self.groups(kinds).into_iter().map(block).collect()
    }

    /// Put the chains in rows of so many monomers: a base below its sugar, and
    /// two strands with their bases towards each other.
    pub fn arrange_in_rows(&mut self, per_row: usize) {
        let kinds = Kinds::of(self);
        let mut to: Vec<(Id, crate::geom::Vec2)> = Vec::new();
        let mut at = v2(1.25, 1.25);
        for Group(rows) in self.groups(&kinds) {
            let is_double = !rows[1].is_empty();
            // Monomers along each strand, with the bases that hang on them.
            let lines = [0, 1].map(|r| {
                let nodes = rows[r].iter().flatten();
                let line = nodes.flat_map(|n| {
                    let base = n.base.filter(|_| n.is_nucleic());
                    let ids = n.backbone().iter().copied();
                    let mut ids: Vec<(Id, Option<Id>, Option<Id>)> = ids
                        .map(|i| {
                            let own = i == n.first;
                            (i, base.filter(|_| own), n.base.filter(|_| own))
                        })
                        .collect();
                    if r == 1 {
                        ids.reverse();
                    }
                    ids
                });
                line.collect::<Vec<_>>()
            });
            let bases = lines.each_ref().map(|l| l.iter().map(|m| m.2).collect::<Vec<_>>());
            let pairs = self.matches([&bases[0], &bases[1]]);
            let columns = align(lines[0].len(), lines[1].len(), &pairs);
            for part in columns.chunks(per_row.max(1)) {
                let mut is_tall = false;
                for (i, column) in part.iter().enumerate() {
                    for r in 0..2 {
                        let Some((id, base, _)) = column[r].map(|j| lines[r][j]) else { continue };
                        let p = at + v2(i as f64, if r == 0 { 0.0 } else { 3.0 }) * STEP;
                        to.push((id, p));
                        if let Some(b) = base {
                            let down = if r == 0 { STEP } else { -STEP };
                            to.push((b, p + v2(0.0, down)));
                            is_tall = true;
                        }
                    }
                }
                at.y += match (is_double, is_tall) {
                    (true, _) => 6.55,
                    (_, true) => 3.55,
                    _ => STEP,
                };
            }
        }
        for (id, p) in to {
            if let Some(m) = self.monomers.get_mut(id) {
                m.pos = p;
            }
        }
    }

    /// Whether an antisense strand can be made for some of these monomers.
    pub fn has_sense(&self, ids: &BTreeSet<Id>) -> bool {
        if ids.is_empty() {
            return false;
        }
        let taken = self.paired();
        let fits = |n: &Node| {
            ids.contains(&n.first)
                && n.base.is_some_and(|b| !taken.contains(&b))
                && complement(&n.letter, false).is_some()
        };
        self.sequences(&Kinds::of(self)).iter().flatten().any(fits)
    }

    /// The letters across from each other that a hydrogen bond could join,
    /// where one of the two is among these monomers.
    pub fn unpaired(&self, ids: &BTreeSet<Id>) -> Vec<[Id; 2]> {
        let on = |n: &Node| n.monomers.iter().any(|m| ids.contains(m));
        let fits = |n: &Node| n.sort != Sort::Linker || n.monomers.len() == 1;
        let bonded = |a: &Node, b: &Node| {
            self.links
                .values()
                .filter(|l| l.is_hydrogen())
                .any(|l| a.monomers.iter().any(|x| b.monomers.iter().any(|y| l.joins(*x, *y))))
        };
        let columns = self.blocks(&Kinds::of(self)).into_iter().flat_map(|b| b.columns);
        let pair = |[over, under]: [Cell; 2]| {
            let (a, b) = (over.node()?, under.node()?);
            let ok = (on(a) || on(b)) && fits(a) && fits(b) && !bonded(a, b);
            ok.then(|| [a, b].map(|n| n.base.unwrap_or(n.first)))
        };
        columns.filter_map(pair).collect()
    }

    /// Hydrogen bonds of the letters these monomers belong to.
    pub fn hydrogen_bonds(&self, ids: &BTreeSet<Id>) -> Vec<Id> {
        let nodes = self.sequences(&Kinds::of(self)).into_iter().flatten();
        let on = nodes.filter(|n| n.monomers.iter().any(|m| ids.contains(m)));
        let all: BTreeSet<Id> = on.flat_map(|n| n.monomers).collect();
        let at = |e: &LinkEnd| e.monomer().is_some_and(|m| all.contains(&m));
        let bonds = self.links.iter().filter(|(_, l)| l.is_hydrogen());
        bonds.filter(|(_, l)| l.ends.iter().any(at)).map(|(id, _)| id).collect()
    }

    /// Whether two chains come apart when these hydrogen bonds go.
    pub fn come_apart(&self, bonds: &[Id]) -> bool {
        let chains = self.sequences(&Kinds::of(self));
        let chain = |e: &LinkEnd| {
            let id = e.monomer()?;
            chains.iter().position(|c| c.iter().any(|n| n.monomers.contains(&id)))
        };
        let pair = |l: &Link| {
            let (a, b) = (chain(&l.ends[0])?, chain(&l.ends[1])?);
            (a != b).then_some((a.min(b), a.max(b)))
        };
        let (mut gone, mut kept) = (BTreeSet::new(), BTreeSet::new());
        for (id, l) in self.links.iter().filter(|(_, l)| l.is_hydrogen()) {
            if bonds.contains(&id) { &mut gone } else { &mut kept }.extend(pair(l));
        }
        !gone.is_subset(&kept)
    }

    /// Monomers with a hydrogen bond.
    fn paired(&self) -> BTreeSet<Id> {
        let bonds = self.links.values().filter(|l| l.is_hydrogen());
        bonds.flat_map(|l| l.ends.iter().filter_map(|e| e.monomer())).collect()
    }

    /// Make the strand that pairs with these monomers. Returns the new ones,
    /// and what could not be done.
    pub fn add_antisense(
        &mut self,
        ids: &BTreeSet<Id>,
        is_dna: bool,
        library: &Library,
    ) -> (BTreeSet<Id>, Option<String>) {
        let kinds = Kinds::of(self);
        let taken = self.paired();
        let (mut new, mut trouble) = (BTreeSet::new(), None);
        let sugar = if is_dna { "dR" } else { "R" };
        let pos = |s: &Struct, id: Id, down: f64| {
            s.monomers.get(id).map_or(v2(0.0, 0.0), |m| m.pos) + v2(0.0, down)
        };
        for chain in self.sequences(&kinds) {
            // The end of the new strand so far.
            let mut end: Option<Id> = None;
            let has_sense = |n: &Node| {
                ids.contains(&n.first)
                    && n.base.is_some_and(|b| !taken.contains(&b))
                    && complement(&n.letter, is_dna).is_some()
            };
            // Runs without a base to pair with are left alone.
            let runs = chain.chunk_by(|a, b| {
                let on = |n: &Node| n.monomers.iter().any(|m| ids.contains(m));
                on(a) == on(b)
            });
            let useful = runs.filter(|r| r.iter().any(has_sense));
            for run in useful {
                end = None;
                for n in run.iter().rev() {
                    let letter = complement(&n.letter, is_dna).filter(|_| has_sense(n));
                    if let (Some(base), Some(letter)) = (n.base, letter) {
                        let key = |of, alias: &str| library.standard(of, alias, is_dna);
                        let p = pos(self, n.first, 3.0 * STEP);
                        let s = key(Class::Sugar, sugar).and_then(|k| library.add(self, &k, p));
                        let p = p - v2(0.0, STEP);
                        let b = key(Class::Base, letter).and_then(|k| library.add(self, &k, p));
                        let (Some(s), Some(b)) = (s, b) else { continue };
                        self.add_link((s, "R3"), (b, "R1"), false);
                        self.add_link((base, ""), (b, ""), true);
                        new.extend([s, b]);
                        let mut start = s;
                        let leads = n.sort == Sort::Nucleotide && ids.contains(&n.last);
                        let to = pos(self, n.last, 3.0 * STEP);
                        let phosphate = key(Class::Phosphate, "P")
                            .filter(|_| leads || n.sort == Sort::Whole)
                            .and_then(|k| library.add(self, &k, to));
                        if let Some(p) = phosphate {
                            self.add_link((p, "R2"), (s, "R1"), false);
                            new.insert(p);
                            start = p;
                        }
                        if let Some(end) = end {
                            self.add_link((end, "R2"), (start, "R1"), false);
                        }
                        end = Some(s);
                        continue;
                    }
                    if n.base.is_some() {
                        // It pairs with something already, or with nothing.
                        end = None;
                        continue;
                    }
                    for id in n.monomers.iter().rev() {
                        if !ids.contains(id) {
                            end = None;
                            continue;
                        }
                        let Some(m) = self.monomers.get(*id).cloned() else { continue };
                        let kind = kinds.get(&m);
                        let has = |p: &str| kind.points.iter().any(|q| q == p);
                        let lacks = [(!has("R1") && end.is_some(), "R1"), (!has("R2"), "R2")];
                        if let Some((_, p)) = lacks.iter().find(|l| l.0) {
                            trouble = Some(format!(
                                "Monomer {} does not have attachment point {p}. Antisense was \
                                 not created for this monomer.",
                                m.alias
                            ));
                            continue;
                        }
                        let to = m.pos + v2(0.0, 3.0 * STEP);
                        let plain = library
                            .standard(Class::Phosphate, "P", is_dna)
                            .filter(|_| kind.class == Class::Phosphate)
                            .and_then(|k| library.add(self, &k, to));
                        let copy = plain.unwrap_or_else(|| {
                            self.monomers.add(crate::monomers::Monomer { pos: to, ..m })
                        });
                        new.insert(copy);
                        if let Some(end) = end {
                            self.add_link((end, "R2"), (copy, "R1"), false);
                        }
                        end = Some(copy);
                    }
                }
            }
            let _ = end;
        }
        (new, trouble)
    }

    /// Put a letter between two nodes, either of which may be missing. The
    /// new monomers come back, with the one a next letter would follow.
    pub fn insert_letter(
        &mut self,
        letter: char,
        before: Option<&Node>,
        after: Option<&Node>,
        how: Typing,
        library: &Library,
    ) -> Result<(BTreeSet<Id>, Node), &'static str> {
        let letter = letter.to_ascii_uppercase().to_string();
        let free = |s: &Struct, id: Id, p: &str| {
            let kinds = Kinds::of(s);
            s.free_points(id, &kinds).iter().any(|q| q == p)
        };
        // The bond between the two it goes between makes way for it.
        let joined = match (before, after) {
            (Some(a), Some(b)) => self.links.values().any(|l| l.joins(a.last, b.first)),
            _ => false,
        };
        let taken = |s: &Struct, n: Option<&Node>, point, of: fn(&Node) -> Id| {
            n.is_some_and(|n| !joined && !free(s, of(n), point))
        };
        if taken(self, before, "R2", |n| n.last) || taken(self, after, "R1", |n| n.first) {
            return Err("No available attachment points to establish bonds for merge.");
        }
        // A chain of its own starts below everything there is.
        let below = || self.bounds().map_or(v2(1.25, 1.25), |b| v2(b.min.x, b.max.y + 2.0 * STEP));
        let at = before
            .and_then(|n| self.monomers.get(n.last))
            .map_or_else(below, |m| m.pos + v2(STEP, 0.0));
        let missing = "There is no such monomer in the library.";
        let mut new: BTreeSet<Id> = BTreeSet::new();
        let mut add = |s: &mut Struct, of, alias: &str, pos| {
            let key = library.standard(of, alias, how == Typing::Dna).ok_or(missing)?;
            let id = library.add(s, &key, pos).ok_or(missing)?;
            new.insert(id);
            Ok::<Id, &'static str>(id)
        };
        // A phosphate of its own, in RNA and DNA.
        if how != Typing::Peptide && letter == "P" {
            let id = add(self, Class::Phosphate, "P", at)?;
            let node = Node {
                sort: Sort::Phosphate,
                letter: "p".into(),
                monomers: vec![id],
                first: id,
                last: id,
                base: None,
                modified: [false; 3],
                is_bare: false,
            };
            self.link_letter(before, &node, after, library)?;
            return Ok((new, node));
        }
        if how == Typing::Peptide {
            let id = add(self, Class::Peptide, &letter, at)?;
            let node = Node {
                sort: Sort::Peptide,
                letter,
                monomers: vec![id],
                first: id,
                last: id,
                base: None,
                modified: [false; 3],
                is_bare: false,
            };
            self.link_letter(before, &node, after, library)?;
            return Ok((new, node));
        }
        let sugar = add(self, Class::Sugar, how.sugar(), at)?;
        let base = add(self, Class::Base, &letter, at + v2(0.0, STEP))?;
        self.add_link((sugar, "R3"), (base, "R1"), false);
        // It takes a phosphate when something follows it.
        let leads = after.is_some_and(|n| n.is_nucleic() || n.sort == Sort::Whole);
        let mut node = Node {
            sort: Sort::Nucleoside,
            letter,
            monomers: vec![sugar, base],
            first: sugar,
            last: sugar,
            base: Some(base),
            modified: [false; 3],
            is_bare: !leads && after.is_some(),
        };
        if leads {
            let p = add(self, Class::Phosphate, "P", at + v2(STEP, 0.0))?;
            self.add_link((sugar, "R2"), (p, "R1"), false);
            node.sort = Sort::Nucleotide;
            node.last = p;
            node.monomers = vec![sugar, p, base];
        }
        self.link_letter(before, &node, after, library)?;
        Ok((new, node))
    }

    pub(crate) fn link_letter(
        &mut self,
        before: Option<&Node>,
        node: &Node,
        after: Option<&Node>,
        library: &Library,
    ) -> Result<(), &'static str> {
        // Typing in the middle of a chain breaks the bond it goes into.
        if let (Some(a), Some(b)) = (before, after) {
            self.part(a.last, b.first);
        }
        if let Some(n) = before {
            let bare = n.sort == Sort::Nucleoside;
            self.join_nodes((n.last, bare), (node.first, node.is_nucleic()), library)?;
        }
        if let Some(n) = after {
            let bare = node.sort == Sort::Nucleoside;
            self.join_nodes((node.last, bare), (n.first, n.is_nucleic()), library)?;
        }
        Ok(())
    }

    /// Bond one node to the next, through a phosphate where one is missing.
    pub fn join_nodes(
        &mut self,
        (a, a_is_bare): (Id, bool),
        (b, b_is_nucleic): (Id, bool),
        library: &Library,
    ) -> Result<(), &'static str> {
        let kinds = Kinds::of(self);
        let free = |s: &Struct, id: Id, p: &str| s.free_points(id, &kinds).iter().any(|q| q == p);
        if !free(self, a, "R2") || !free(self, b, "R1") {
            return Err("No available attachment points to establish bonds for merge.");
        }
        if matches!(self.joint(a, b, false), Joint::Impossible(_)) {
            return Err("There can't be more than 1 bond between two monomers.");
        }
        let mut from = a;
        if a_is_bare && b_is_nucleic {
            let at = self.monomers.get(a).map_or(v2(0.0, 0.0), |m| m.pos);
            from = library
                .standard(Class::Phosphate, "P", false)
                .and_then(|k| library.add(self, &k, at))
                .ok_or("There is no such monomer in the library.")?;
            self.add_link((a, "R2"), (from, "R1"), false);
        }
        self.add_link((from, "R2"), (b, "R1"), false);
        Ok(())
    }

    /// Take the bond between two nodes away. Returns whether there was one.
    pub fn part(&mut self, a: Id, b: Id) -> bool {
        let joins = |l: &crate::monomers::Link| {
            let at = |i: usize, id: Id, p: &str| matches!(&l.ends[i], crate::monomers::LinkEnd::Monomer(m, q) if *m == id && q == p);
            !l.is_hydrogen()
                && (at(0, a, "R2") && at(1, b, "R1") || at(1, a, "R2") && at(0, b, "R1"))
        };
        let found = self.links.iter().find(|(_, l)| joins(l)).map(|(id, _)| id);
        found.is_some_and(|id| self.links.remove(id).is_some())
    }

    /// Delete whole letters, and close the gaps they leave in their chains.
    pub fn cut_out(&mut self, ids: &BTreeSet<Id>, library: &Library) {
        let kinds = Kinds::of(self);
        let chains = self.sequences(&kinds);
        let gone = |n: &Node| n.monomers.iter().any(|m| ids.contains(m));
        let mut joints = Vec::new();
        let mut all: BTreeSet<Id> = ids.clone();
        for mut chain in chains {
            let at = self.at_points();
            let (first, last) = (chain[0].first, chain[chain.len() - 1].last);
            let is_ring = at.get(&(last, "R2")) == Some(&(first, "R1"));
            all.extend(chain.iter().filter(|n| gone(n)).flat_map(|n| n.monomers.clone()));
            if is_ring && let Some(i) = chain.iter().position(|n| !gone(n)) {
                chain.rotate_left(i);
                chain.push(chain[0].clone());
            }
            let kept = chain.iter().position(|n| !gone(n));
            let mut before = kept.unwrap_or(chain.len());
            for i in before + 1..chain.len() {
                if gone(&chain[i]) {
                    continue;
                }
                if i > before + 1 {
                    joints.push((chain[before].clone(), chain[i].clone()));
                }
                before = i;
            }
            // The phosphate that led on to the last one goes with it.
            if let (Some(n), Some(end)) = (chain.get(before), chain.last())
                && before + 1 < chain.len()
                && n.sort == Sort::Nucleotide
                && end.sort == Sort::Nucleoside
            {
                all.insert(n.last);
            }
        }
        let gone = all.into_iter().map(crate::scene::Item::Monomer).collect();
        self.delete(&gone);
        for (a, b) in joints {
            if a.first != b.first {
                let bare = a.sort == Sort::Nucleoside;
                let _ = self.join_nodes((a.last, bare), (b.first, b.is_nucleic()), library);
            }
        }
    }
}
