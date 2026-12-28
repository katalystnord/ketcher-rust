//! MDL molfile V2000, RXN V2000, RG files and SDF.
//!
//! V3000 is left to the Indigo engine, as in Ketcher; reading it here gives
//! [`MolError::NeedsEngine`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

use crate::elements::element;
use crate::geom::{Rect, Vec2, v2};
use crate::model::*;

#[derive(Debug, PartialEq)]
pub enum MolError {
    /// The file is a version this module does not read.
    NeedsEngine,
    Invalid(String),
    /// The structure does not fit the format's fixed columns.
    TooLarge,
}

impl fmt::Display for MolError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            MolError::NeedsEngine => write!(f, "this molfile version needs the Indigo engine"),
            MolError::Invalid(what) => write!(f, "not a valid molfile: {what}"),
            MolError::TooLarge => write!(f, "the structure is too large for a V2000 molfile"),
        }
    }
}
impl std::error::Error for MolError {}

type Result<T> = std::result::Result<T, MolError>;

fn bad<T>(what: &str) -> Result<T> {
    Err(MolError::Invalid(what.into()))
}

/// Characters `from..from + len` of a line; shorter or empty past its end.
fn cut(line: &str, from: usize, len: usize) -> &str {
    let at = |n: usize| line.char_indices().nth(n).map_or(line.len(), |(i, _)| i);
    &line[at(from)..at(from + len)]
}

/// Leading integer as `parseInt` reads it, 0 when there is none.
fn int(s: &str) -> i64 {
    let s = s.trim();
    let end = s
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && matches!(c, '-' | '+'))))
        .map_or(s.len(), |(i, _)| i);
    s[..end].parse().unwrap_or(0)
}

fn field(line: &str, from: usize, len: usize) -> i64 {
    int(cut(line, from, len))
}

/// Read a molfile, RG file or RXN file. The result is not rescaled.
pub fn read(text: &str) -> Result<Struct> {
    let lines: Vec<&str> = text.lines().collect();
    match lines.first() {
        Some(l) if l.starts_with("$RXN") => read_rxn(&lines),
        Some(l) if l.starts_with("$MDL") => read_rg(&lines),
        Some(_) => read_mol(&lines),
        None => bad("the file is empty"),
    }
}

fn read_mol(lines: &[&str]) -> Result<Struct> {
    let mut s = read_ctab(lines.get(3..).unwrap_or(&[]))?;
    s.name = lines[0].trim().into();
    Ok(s)
}

fn read_rxn(lines: &[&str]) -> Result<Struct> {
    if lines[0].split_whitespace().nth(1).is_some_and(|v| v != "V2000") {
        return Err(MolError::NeedsEngine);
    }
    let counts = lines.get(4).copied().unwrap_or("");
    let count = |from: usize| field(counts, from, 3).max(0) as usize;
    let (reactants, products) = (count(0), count(3));
    let starts: Vec<usize> = (5..lines.len()).filter(|i| lines[*i].starts_with("$MOL")).collect();
    let mut mols = Vec::new();
    for (i, start) in starts.iter().enumerate() {
        let part = &lines[start + 1..starts.get(i + 1).copied().unwrap_or(lines.len())];
        mols.push(match part.first() {
            Some(l) if l.starts_with("$MDL") => read_rg(part)?,
            Some(_) => read_mol(part)?,
            None => return bad("an empty molecule in the reaction"),
        });
    }
    let mut lengths: Vec<f64> = mols.iter().filter_map(Struct::median_bond_length).collect();
    lengths.sort_by(f64::total_cmp);
    if let Some(m) = lengths.get(lengths.len() / 2).filter(|m| **m > 1e-3 && **m < 1e3) {
        mols.iter_mut().for_each(|s| s.scale(1.0 / m));
    }
    let mut s = Struct { name: lines.get(1).unwrap_or(&"").trim().into(), ..Struct::default() };
    let bounds: Vec<Option<Rect>> = mols.iter().map(Struct::bounds).collect();
    for m in &mols {
        s.merge(m);
    }
    let side = |from: usize, to: usize| -> Vec<Rect> {
        bounds.iter().take(to).skip(from).flatten().copied().collect()
    };
    let (left, right) = (side(0, reactants), side(reactants, reactants + products));
    for boxes in [&left, &right] {
        for w in boxes.windows(2) {
            let y = (w[0].center().y + w[1].center().y) / 2.0;
            s.pluses.add(v2((w[0].max.x + w[1].min.x) / 2.0, y));
        }
    }
    let whole = |boxes: &[Rect]| boxes.iter().copied().reduce(Rect::union);
    let from = whole(&left).map(|b| v2(b.max.x, b.center().y));
    let to = whole(&right).map(|b| v2(b.min.x, b.center().y));
    let center = match (from, to) {
        (Some(a), Some(b)) => a.lerp(b, 0.5),
        (Some(a), None) => a + v2(1.5, 0.0),
        (None, Some(b)) => b - v2(1.5, 0.0),
        (None, None) => v2(1.0, 0.0),
    };
    let half = v2(1.0, 0.0);
    s.arrows.add(Arrow {
        mode: ArrowMode::OpenAngle,
        pos: [center - half, center + half],
        height: None,
    });
    Ok(s)
}

fn read_rg(lines: &[&str]) -> Result<Struct> {
    let mut s = Struct::default();
    let mut rgroup = None;
    let mut logic = BTreeMap::new();
    let mut i = 0;
    while i < lines.len() {
        match lines[i].trim() {
            "$RGP" => {
                i += 1;
                let n = int(lines.get(i).unwrap_or(&""));
                rgroup = (1..=32).contains(&n).then_some(n as u32);
                if rgroup.is_none() {
                    return bad("an R-group without a number");
                }
            }
            "$CTAB" => {
                let Some(len) = lines[i..].iter().position(|l| l.trim() == "$END CTAB") else {
                    return bad("a $CTAB without its end");
                };
                let mut part = read_ctab(&lines[i + 1..i + len])?;
                part.atoms.values_mut().for_each(|a| a.rgroup = rgroup);
                match rgroup {
                    None => logic = std::mem::take(&mut part.rgroups),
                    Some(n) => {
                        s.rgroups.entry(n).or_default();
                    }
                }
                s.merge(&part);
                i += len;
            }
            "$END MOL" => break,
            _ => {}
        }
        i += 1;
    }
    s.rgroups.extend(logic);
    s.name = lines.get(3).unwrap_or(&"").trim().into();
    Ok(s)
}

/// Pairs from an `nn8 aaa vvv ...` property line.
fn pairs(data: &str) -> Vec<(i64, String)> {
    let n = field(data, 0, 3).max(0) as usize;
    (0..n)
        .map(|i| (field(data, 4 + 8 * i, 3) - 1, cut(data, 8 + 8 * i, 3).trim().to_owned()))
        .collect()
}

#[derive(Default)]
struct RawGroup {
    group: SGroup,
    parent: i64,
    parent_atoms: Vec<Id>,
}

fn read_ctab(lines: &[&str]) -> Result<Struct> {
    let Some(counts) = lines.first() else {
        return bad("there is no counts line");
    };
    match cut(counts, 33, 6).trim() {
        "V2000" => {}
        "V3000" => return Err(MolError::NeedsEngine),
        _ => return bad("the counts line names no known version"),
    }
    let n = |i: usize| field(counts, 3 * i, 3).max(0) as usize;
    let (atoms, bonds, lists, chiral, stext) = (n(0), n(1), n(2), n(4) == 1, n(5));
    let mut rows = lines[1..].iter().copied();
    let mut c = Ctab { atoms, ..Ctab::default() };
    for _ in 0..atoms {
        let Some(l) = rows.next() else {
            return bad("atoms are missing");
        };
        c.s.atoms.add(read_atom(l)?);
    }
    for _ in 0..bonds {
        let Some(l) = rows.next() else {
            return bad("bonds are missing");
        };
        c.bond(l, chiral)?;
    }
    for _ in 0..lists {
        let Some(l) = rows.next() else {
            return bad("atom lists are missing");
        };
        let ids = (0..field(l, 10, 1)).map(|i| field(l, 11 + 4 * i as usize, 3) as u32).collect();
        c.set_list(field(l, 0, 3) - 1, cut(l, 4, 1) == "T", ids);
    }
    let mut rows = rows.skip(stext);
    while let Some(l) = rows.next() {
        if l.starts_with('A') {
            c.alias(field(l, 3, 4) - 1, rows.next().unwrap_or(""));
        } else if l.starts_with('M') {
            let kind = cut(l, 3, 3);
            if kind == "END" {
                break;
            }
            c.property(kind, cut(l, 6, usize::MAX - 6));
        }
    }
    Ok(c.finish())
}

fn read_atom(l: &str) -> Result<Atom> {
    let coord = |i: usize| cut(l, 10 * i, 10).trim().parse::<f64>().ok();
    let (Some(x), Some(y)) = (coord(0), coord(1)) else {
        return bad("an atom has no position");
    };
    Ok(Atom {
        label: cut(l, 31, 3).trim().into(),
        pos: v2(x, 0.0 - y),
        z: coord(2).unwrap_or(0.0),
        charge: match field(l, 36, 3) {
            c @ (1..=3 | 5..=7) => 4 - c as i32,
            _ => 0,
        },
        h_count: field(l, 42, 3) as i32,
        explicit_valence: match field(l, 48, 3) {
            v @ 1..=14 => v as i32,
            15 => 0,
            _ => -1,
        },
        aam: field(l, 60, 3) as i32,
        inv_ret: (field(l, 63, 3) as u8).into(),
        exact_change: field(l, 66, 3) != 0,
        ..Atom::default()
    })
}

/// A connection table while it is being read.
#[derive(Default)]
struct Ctab {
    s: Struct,
    /// How many atoms the file has. They are numbered from 0, as in the pool.
    atoms: usize,
    groups: BTreeMap<i64, RawGroup>,
    charges_reset: bool,
}

impl Ctab {
    fn id(&self, n: i64) -> Option<Id> {
        Some(n as Id).filter(|_| n >= 0 && (n as usize) < self.atoms)
    }

    fn atom(&mut self, n: i64) -> Option<&mut Atom> {
        self.s.atoms.get_mut(self.id(n)?)
    }

    fn bond(&mut self, l: &str, chiral: bool) -> Result<()> {
        let ends = (self.id(field(l, 0, 3) - 1), self.id(field(l, 3, 3) - 1));
        let (Some(begin), Some(end)) = ends else {
            return bad("a bond to an atom that is not there");
        };
        let stereo = BondStereo::from(field(l, 9, 3) as u8);
        self.s.bonds.add(Bond {
            topology: (field(l, 15, 3).clamp(0, 2) as u8).into(),
            reacting_center: field(l, 18, 3) as i32,
            ..Bond::new(begin, end, (field(l, 6, 3) as u8).into(), stereo)
        });
        if let Some(a) = self.s.atoms.get_mut(begin).filter(|_| stereo != BondStereo::None) {
            a.stereo_label = Some(if chiral { "abs" } else { "&1" }.into());
        }
        Ok(())
    }

    fn set_list(&mut self, n: i64, not_list: bool, ids: Vec<u32>) {
        if let Some(a) = self.atom(n) {
            a.label = "L#".into();
            a.atom_list = Some(AtomList { not_list, ids });
        }
    }

    fn alias(&mut self, n: i64, value: &str) {
        let Some(a) = self.atom(n) else { return };
        let quoted = value.trim().strip_prefix('\'').and_then(|v| v.strip_suffix('\''));
        match quoted.filter(|q| !q.is_empty()) {
            Some(q) => a.label = q.into(),
            None => a.alias = Some(value.into()),
        }
    }

    /// An `M` line.
    fn property(&mut self, kind: &str, data: &str) {
        match kind {
            "CHG" | "RAD" | "ISO" | "RBC" | "SUB" | "UNS" | "APO" | "RGP" => {
                self.atom_property(kind, data);
            }
            "LOG" => {
                let number = field(data, 4, 3);
                let group = RGroup {
                    if_then: field(data, 8, 3).max(0) as u32,
                    resth: field(data, 12, 3) == 1,
                    range: cut(data, 16, usize::MAX - 16).trim().into(),
                };
                if (1..=32).contains(&number) {
                    self.s.rgroups.insert(number as u32, group);
                }
            }
            "ALS" => {
                let ids = (0..field(data, 4, 3))
                    .filter_map(|i| element(cut(data, 10 + 4 * i as usize, 4).trim()))
                    .map(|e| u32::from(e.number))
                    .collect();
                self.set_list(field(data, 1, 3) - 1, cut(data, 8, 1) == "T", ids);
            }
            "STY" => {
                for (id, v) in pairs(data) {
                    let group = SGroup { kind: v.as_str().into(), ..SGroup::default() };
                    self.groups.insert(id, RawGroup { group, ..RawGroup::default() });
                }
            }
            "SST" | "SCN" | "SPL" | "SBT" => {
                for (id, v) in pairs(data) {
                    let Some(g) = self.groups.get_mut(&id) else {
                        continue;
                    };
                    match kind {
                        "SST" => g.group.subtype = Some(v),
                        "SCN" => g.group.connectivity = v.to_lowercase(),
                        "SBT" => {
                            let round = int(&v) == 1;
                            g.group.brackets =
                                Some(if round { Brackets::Round } else { Brackets::Square });
                        }
                        _ => g.parent = int(&v),
                    }
                }
            }
            "SDS" => {
                for id in cut(data, 7, usize::MAX - 7).split_whitespace() {
                    if let Some(g) = self.groups.get_mut(&(int(id) - 1)) {
                        g.group.expanded = Some(true);
                    }
                }
            }
            _ => self.group_property(kind, data),
        }
    }

    fn atom_property(&mut self, kind: &str, data: &str) {
        if matches!(kind, "CHG" | "RAD") && !self.charges_reset {
            // These lines replace the charges of the atom block.
            self.s.atoms.values_mut().for_each(|a| a.charge = 0);
            self.charges_reset = true;
        }
        for (id, v) in pairs(data) {
            let v = int(&v) as i32;
            let Some(a) = self.atom(id) else {
                continue;
            };
            match kind {
                "CHG" => a.charge = v,
                "RAD" => a.radical = (v.clamp(0, 3) as u8).into(),
                "ISO" => a.isotope = Some(v),
                "RBC" => a.ring_bond_count = v,
                "SUB" => a.substitution_count = v,
                "UNS" => a.unsaturated = v != 0,
                "APO" => a.attachment_points = if v == -1 { 3 } else { v.clamp(0, 3) as u8 },
                _ => a.rglabel = Some(a.rglabel.unwrap_or(0) | rgroup_mask([v as u32])),
            }
        }
    }

    /// A line about one S-group.
    fn group_property(&mut self, kind: &str, data: &str) {
        let atoms = self.atoms;
        let atom = |n: i64| Some(n as Id).filter(|_| n >= 0 && (n as usize) < atoms);
        let Some(g) = self.groups.get_mut(&(field(data, 0, 4) - 1)) else { return };
        let rest = cut(data, 5, usize::MAX - 5);
        match kind {
            "SAL" | "SPA" => {
                let count = field(data, 4, 4).max(0) as usize;
                let ids = (0..count).filter_map(|i| atom(field(data, 8 + 4 * i, 3) - 1));
                if kind == "SAL" { &mut g.group.atoms } else { &mut g.parent_atoms }.extend(ids);
            }
            "SMT" => g.group.subscript = rest.trim().into(),
            "SCL" => g.group.class = Some(rest.trim().into()),
            "SDT" => g.group.field_name = cut(data, 4, 31).trim().into(),
            "SDD" => {
                let x = cut(rest, 0, 10).trim().parse().unwrap_or(0.0);
                let y: f64 = cut(rest, 10, 10).trim().parse().unwrap_or(0.0);
                g.group.label_pos = Some(v2(x, 0.0 - y));
                g.group.attached = Some(cut(rest, 24, 1) == "A");
                g.group.absolute = Some(cut(rest, 25, 1) == "A");
            }
            "SCD" | "SED" => {
                let v = &mut g.group.field_value;
                v.push_str(rest);
                if kind == "SED" {
                    let t = v.trim_end();
                    let t = t.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(t);
                    *v = t.to_owned();
                }
            }
            "SAP" => {
                for i in 0..field(data, 4, 3).max(0) as usize {
                    let at = 7 + 11 * i;
                    let Some(a) = atom(field(data, at + 1, 3) - 1) else {
                        continue;
                    };
                    let id = cut(data, at + 9, 2).trim();
                    g.group.attachment_points.push(AttachmentPoint {
                        atom: a,
                        leaving: atom(field(data, at + 5, 3) - 1),
                        id: (!id.is_empty()).then(|| id.into()),
                    });
                }
            }
            _ => {}
        }
    }

    /// Everything is read: put the groups in the structure.
    fn finish(self) -> Struct {
        let Ctab { mut s, groups, .. } = self;
        // A data group without atoms annotates its generic parent.
        let parents: BTreeMap<i64, Vec<Id>> = groups
            .iter()
            .filter(|(_, g)| g.group.kind == SGroupKind::Generic)
            .map(|(id, g)| (*id + 1, g.group.atoms.clone()))
            .collect();
        let mut copies = BTreeMap::new();
        for g in groups.into_values() {
            copies.append(&mut finish_group(&mut s, g, &parents));
        }
        if !copies.is_empty() {
            // Groups read before a multiple group may lie over its repeats.
            let kept = |a: Id| copies.get(&a).copied().unwrap_or(a);
            for g in s.sgroups.values_mut() {
                g.atoms.retain(|a| s.atoms.contains(*a));
                for p in &mut g.attachment_points {
                    p.atom = kept(p.atom);
                    p.leaving = p.leaving.map(kept).filter(|a| s.atoms.contains(*a));
                }
                g.attachment_points.retain(|p| s.atoms.contains(p.atom));
            }
            s.sgroups.retain(|_, g| !g.atoms.is_empty());
        }
        s
    }
}

/// Add a group. The atoms a multiple group took away come back, each with the
/// one it repeated.
fn finish_group(
    s: &mut Struct,
    raw: RawGroup,
    parents: &BTreeMap<i64, Vec<Id>>,
) -> BTreeMap<Id, Id> {
    let mut g = raw.group;
    let mut copies = BTreeMap::new();
    match g.kind {
        SGroupKind::Superatom => g.name = std::mem::take(&mut g.subscript),
        SGroupKind::Multiple => {
            let mul = int(&g.subscript).max(1) as usize;
            g.mul = Some(mul as u32);
            g.subscript.clear();
            copies = collapse_multiple(s, &g.atoms, &raw.parent_atoms, mul);
            if !raw.parent_atoms.is_empty() {
                g.atoms = raw.parent_atoms;
            }
        }
        SGroupKind::Sru | SGroupKind::Generic | SGroupKind::Copolymer => {
            if g.connectivity.is_empty() {
                g.connectivity = "eu".into();
            }
        }
        SGroupKind::Data => {
            if g.atoms.is_empty() {
                g.atoms = parents.get(&raw.parent).cloned().unwrap_or_default();
            }
            if g.absolute != Some(true) {
                let c = mass_center(s, &g.atoms);
                g.label_pos = g.label_pos.map(|p| p + c);
            }
        }
        _ => {}
    }
    g.atoms.retain(|a| s.atoms.contains(*a));
    if !g.atoms.is_empty() {
        s.sgroups.add(g);
    }
    copies
}

/// Files spell out every repeat of a multiple group; the editor keeps one.
fn collapse_multiple(s: &mut Struct, atoms: &[Id], parents: &[Id], mul: usize) -> BTreeMap<Id, Id> {
    if parents.is_empty() {
        return BTreeMap::new();
    }
    let copies: BTreeMap<Id, Id> = atoms
        .iter()
        .enumerate()
        .filter(|(i, _)| *i >= parents.len() && *i < parents.len().saturating_mul(mul))
        .map(|(i, a)| (*a, parents[i % parents.len()]))
        // What is repeated stays, even when a damaged file lists it twice.
        .filter(|(a, _)| !parents.contains(a))
        .collect();
    let inner = |a: &Id| copies.contains_key(a) || parents.contains(a);
    s.bonds.retain(|_, b| {
        let copy = copies.contains_key(&b.begin) || copies.contains_key(&b.end);
        !(copy && inner(&b.begin) && inner(&b.end))
    });
    for b in s.bonds.values_mut() {
        b.begin = copies.get(&b.begin).copied().unwrap_or(b.begin);
        b.end = copies.get(&b.end).copied().unwrap_or(b.end);
    }
    copies.keys().for_each(|a| {
        s.atoms.remove(*a);
    });
    copies
}

fn mass_center(s: &Struct, atoms: &[Id]) -> Vec2 {
    let sum = atoms.iter().fold(Vec2::default(), |c, a| c + s.pos(*a));
    sum * (1.0 / atoms.len().max(1) as f64)
}

// ---- writing ----

/// Write a molfile, or an RG file when there are R-groups.
pub fn write(s: &Struct) -> Result<String> {
    if !s.haptics.is_empty() || !s.attachment_groups.is_empty() {
        return write(&s.with_plain_haptics());
    }
    if s.rgroups.is_empty() {
        return Ok(format!("{}{}", header(&s.name), write_ctab(s, false)?));
    }
    let part = |group: Option<u32>| -> Vec<BTreeSet<Id>> {
        let is = |a: &Id| s.atoms.get(*a).is_some_and(|a| a.rgroup == group);
        s.components().into_iter().filter(|c| c.iter().all(is)).collect()
    };
    let core: BTreeSet<Id> = part(None).into_iter().flatten().collect();
    let mut core = s.subset(&core).0;
    core.rgroups = s.rgroups.clone();
    let mut out = format!("$MDL  REV  1\n$MOL\n$HDR\n{}\n\n\n$END HDR\n", s.name);
    write!(out, "$CTAB\n{}$END CTAB\n", write_ctab(&core, true)?).unwrap();
    for number in s.rgroups.keys() {
        write!(out, "$RGP\n{number:3}\n").unwrap();
        for fragment in part(Some(*number)) {
            let ctab = write_ctab(&s.subset(&fragment).0, false)?;
            write!(out, "$CTAB\n{ctab}$END CTAB\n").unwrap();
        }
        out.push_str("$END RGP\n");
    }
    out.push_str("$END MOL\n");
    Ok(out)
}

fn header(name: &str) -> String {
    format!("{}\n  Ketcher                 2D 1   1.00000     0.00000     0\n\n", name.trim())
}

/// The most atoms or bonds that fit the three columns of a counts line.
const MOST: usize = 999;

fn write_ctab(s: &Struct, with_logic: bool) -> Result<String> {
    let mut s = s.clone();
    let mut parents: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
    let multiples: Vec<Id> = s
        .sgroups
        .iter()
        .filter(|(_, g)| g.kind == SGroupKind::Multiple)
        .map(|(id, _)| id)
        .collect();
    for id in multiples {
        let Some(g) = s.sgroups.get(id) else { continue };
        let original = g.atoms.clone();
        // Looked at before the repeats are written out, as a file may ask for billions.
        let repeats = g.mul.unwrap_or(1).saturating_sub(1) as usize;
        if s.atoms.len().saturating_add(original.len().saturating_mul(repeats)) > MOST {
            return Err(MolError::TooLarge);
        }
        expand_multiple(&mut s, id);
        parents.insert(id, original);
    }
    let s = &s;
    if s.atoms.len() > MOST || s.bonds.len() > MOST {
        return Err(MolError::TooLarge);
    }
    let atom: BTreeMap<Id, usize> = s.atoms.ids().zip(1..).collect();
    let bond: BTreeMap<Id, usize> = s.bonds.ids().zip(1..).collect();
    let labels: BTreeSet<&str> =
        s.atoms.values().filter_map(|a| a.stereo_label.as_deref()).collect();
    let chiral = labels.iter().any(|l| *l == "abs");
    let mut out = format!(
        "{:3}{:3}  0  0{:3}  0  0  0  0  0999 V2000\n",
        atom.len(),
        bond.len(),
        u8::from(chiral)
    );
    let mut names = Vec::new();
    for (id, a) in s.atoms.iter() {
        let mut label = a.label.as_str();
        if a.atom_list.is_some() {
            label = "L";
        } else if a.pseudo().is_some() {
            if a.label.chars().count() > 3 {
                label = "A";
                names.push((atom[&id], format!("'{}'", a.label)));
            }
        } else if let Some(alias) = &a.alias {
            names.push((atom[&id], alias.clone()));
        }
        let coordinate = |v: f64| {
            let t = format!("{:10.4}", v + 0.0);
            if t.len() > 10 { Err(MolError::TooLarge) } else { Ok(t) }
        };
        let valence = match a.explicit_valence {
            0 => 15,
            v => v.max(0),
        };
        writeln!(
            out,
            "{}{}{} {label:3} 0  0  0{:3}  0{valence:3}  0  0  0{:3}{:3}{:3}",
            coordinate(a.pos.x)?,
            coordinate(0.0 - a.pos.y)?,
            coordinate(a.z)?,
            a.h_count,
            a.aam,
            a.inv_ret.number(),
            u8::from(a.exact_change),
        )
        .unwrap();
    }
    for b in s.bonds.values() {
        writeln!(
            out,
            "{:3}{:3}{:3}{:3}   {:3}{:3}",
            atom[&b.begin],
            atom[&b.end],
            b.kind.number(),
            b.stereo.number(),
            b.topology.number(),
            b.reacting_center
        )
        .unwrap();
    }
    for (n, name) in names {
        write!(out, "A  {n:3}\n{name}\n").unwrap();
    }

    let list = |f: &dyn Fn(&Atom) -> Vec<i32>| -> Vec<(usize, i32)> {
        s.atoms
            .iter()
            .flat_map(|(id, a)| f(a).into_iter().map(move |v| (id, v)))
            .map(|(id, v)| (atom[&id], v))
            .collect()
    };
    let nonzero = |v: i32| if v == 0 { vec![] } else { vec![v] };
    let mut property = |tag: &str, values: Vec<(usize, i32)>| {
        for chunk in values.chunks(8) {
            write!(out, "M  {tag}{:3}", chunk.len()).unwrap();
            for (a, v) in chunk {
                write!(out, " {a:3} {v:3}").unwrap();
            }
            out.push('\n');
        }
    };
    property("CHG", list(&|a| nonzero(a.charge)));
    property("ISO", list(&|a| nonzero(a.isotope.unwrap_or(0))));
    property("RAD", list(&|a| nonzero(a.radical.number().into())));
    property(
        "RGP",
        list(&|a| match a.rglabel {
            Some(m) if a.label == "R#" => rgroup_numbers(m).into_iter().map(|n| n as i32).collect(),
            _ => vec![],
        }),
    );
    if with_logic {
        for (n, g) in &s.rgroups {
            if g.resth || g.if_then > 0 || !g.range.is_empty() {
                let (then, h) = (g.if_then, u8::from(g.resth));
                writeln!(out, "M  LOG  1 {n:3} {then:3} {h:3}   {}", g.range).unwrap();
            }
        }
    }
    let mut property = |tag: &str, values: Vec<(usize, i32)>| {
        for chunk in values.chunks(8) {
            write!(out, "M  {tag}{:3}", chunk.len()).unwrap();
            for (a, v) in chunk {
                write!(out, " {a:3} {v:3}").unwrap();
            }
            out.push('\n');
        }
    };
    property("APO", list(&|a| nonzero(a.attachment_points.into())));
    property("RBC", list(&|a| nonzero(a.ring_bond_count)));
    property("SUB", list(&|a| nonzero(a.substitution_count)));
    property("UNS", list(&|a| nonzero(a.unsaturated.into())));
    for (id, a) in s.atoms.iter() {
        let Some(l) = &a.atom_list else { continue };
        let not = if l.not_list { 'T' } else { 'F' };
        write!(out, "M  ALS{:4}{:3} {not}", atom[&id], l.ids.len()).unwrap();
        for e in l.labels() {
            write!(out, " {e:3}").unwrap();
        }
        out.push_str(" \n");
    }
    write_groups(s, &atom, &bond, &parents, &mut out);
    out.push_str("M  END\n");
    Ok(out)
}

fn write_groups(
    s: &Struct,
    atom: &BTreeMap<Id, usize>,
    bond: &BTreeMap<Id, usize>,
    parents: &BTreeMap<Id, Vec<Id>>,
    out: &mut String,
) {
    let mut expanded = Vec::new();
    // Query components have no molfile form; every real S-group type has three letters.
    let known = |g: &SGroup| g.kind.as_str().len() == 3;
    for ((_, (id, g)), n) in s.sgroups.iter().filter(|(_, g)| known(g)).enumerate().zip(1..) {
        let mut line = |text: String| {
            out.push_str("M  ");
            out.push_str(&text);
            out.push('\n');
        };
        line(format!("STY  1 {n:3} {:3}", g.kind.as_str()));
        if let (Some(t), SGroupKind::Copolymer) = (&g.subtype, &g.kind) {
            line(format!("SST  1 {n:3} {:3}", t.to_uppercase()));
        }
        line(format!("SLB  1 {n:3} {n:3}"));
        if matches!(g.kind, SGroupKind::Sru | SGroupKind::Copolymer) && !g.connectivity.is_empty() {
            line(format!("SCN  1 {n:3} {:3}", g.connectivity.to_uppercase()));
        }
        if g.kind == SGroupKind::Sru {
            line(format!("SMT {n:3} {}", if g.subscript.is_empty() { "n" } else { &g.subscript }));
        }
        for p in &g.attachment_points {
            let leaving = p.leaving.and_then(|l| atom.get(&l)).copied().unwrap_or(0);
            let id: String = p.id.as_deref().unwrap_or("").chars().take(2).collect();
            line(format!("SAP {n:3}  1 {:3} {leaving:3} {id:2}", atom[&p.atom]));
        }
        let mut numbers = |tag: &str, ids: Vec<usize>| {
            for chunk in ids.chunks(15) {
                let ids: String = chunk.iter().map(|i| format!(" {i:3}")).collect();
                line(format!("{tag} {n:3} {:2}{ids}", chunk.len()));
            }
        };
        numbers("SAL", g.atoms.iter().map(|a| atom[a]).collect());
        if let Some(p) = parents.get(&id) {
            numbers("SPA", p.iter().map(|a| atom[a]).collect());
        }
        if g.kind != SGroupKind::Data {
            let crossing = s
                .bonds
                .iter()
                .filter(|(_, b)| g.atoms.contains(&b.begin) != g.atoms.contains(&b.end));
            numbers("SBL", crossing.map(|(id, _)| bond[&id]).collect());
        }
        match g.kind {
            SGroupKind::Multiple => line(format!("SMT {n:3} {}", g.mul.unwrap_or(1))),
            SGroupKind::Superatom => {
                if !g.name.is_empty() {
                    line(format!("SMT {n:3} {}", g.name));
                }
                if let Some(c) = &g.class {
                    line(format!("SCL {n:3} {c}"));
                }
            }
            SGroupKind::Data => {
                line(format!("SDT {n:3} {:30}  {:20}  ", g.field_name, ""));
                let absolute = g.absolute == Some(true);
                let mut p = g.label_pos.unwrap_or_else(|| s.default_label_pos(g, None));
                if !absolute {
                    p = p - mass_center(s, &g.atoms);
                }
                let attached = if g.attached == Some(true) { 'A' } else { 'D' };
                let place = if absolute { 'A' } else { 'R' };
                line(format!(
                    "SDD {n:3} {:10.4}{:10.4}    {attached}{place}    ALL  1       1  ",
                    p.x,
                    0.0 - p.y
                ));
                for text in g.field_value.trim_end_matches('\n').split('\n') {
                    let chars: Vec<char> = text.chars().collect();
                    let chunks: Vec<String> =
                        chars.chunks(69).map(|c| c.iter().collect()).collect();
                    let last = chunks.len().saturating_sub(1);
                    for (i, c) in chunks.iter().enumerate() {
                        line(format!("{} {n:3} {c}", if i == last { "SED" } else { "SCD" }));
                    }
                }
            }
            _ => {}
        }
        if let Some(pair) = s.brackets_of(g) {
            for b in pair {
                let [low, high] = b.ends().map(|p| format!("{:10.4}{:10.4}", p.x, 0.0 - p.y));
                line(format!("SDI {n:3}  4{low}{high}"));
            }
            // Molfiles have no curly ones, those become square.
            let round = i32::from(g.brackets == Some(Brackets::Round));
            line(format!("SBT  1 {n:3} {round:3}"));
        } else if let Some(b) = s.atom_bounds(g.atoms.iter().copied()).filter(|_| g.has_brackets())
        {
            let b = b.expand(0.35, 0.55);
            for x in [b.min.x, b.max.x] {
                let (top, bottom) = (0.0 - b.min.y, 0.0 - b.max.y);
                line(format!("SDI {n:3}  4{x:10.4}{bottom:10.4}{x:10.4}{top:10.4}"));
            }
        }
        if g.kind == SGroupKind::Superatom && !g.is_contracted() {
            expanded.push(n);
        }
    }
    for chunk in expanded.chunks(15) {
        let ids: String = chunk.iter().map(|n: &usize| format!(" {n:3}")).collect();
        writeln!(out, "M  SDS EXP{:3}{ids}", chunk.len()).unwrap();
    }
}

/// Write out every repeat of a multiple group, bonding each to the one before.
fn expand_multiple(s: &mut Struct, id: Id) {
    let Some(g) = s.sgroups.get(id).cloned() else {
        return;
    };
    let inside: BTreeSet<Id> = g.atoms.iter().copied().collect();
    let crossing: Vec<Id> = s
        .bonds
        .iter()
        .filter(|(_, b)| inside.contains(&b.begin) != inside.contains(&b.end))
        .map(|(id, _)| id)
        .collect();
    let end_in = |s: &Struct, bond: Id| {
        let b = s.bonds.get(bond).expect("listed above");
        if inside.contains(&b.begin) { b.begin } else { b.end }
    };
    // Repeats chain from the atom of the second crossing bond to that of the first.
    let link = match crossing[..] {
        [a, b] => Some((end_in(s, a), end_in(s, b), b)),
        _ => None,
    };
    let (unit, to_unit) = s.subset(&inside);
    let mut all = g.atoms.clone();
    let mut tail = link.map(|(_, out, _)| out);
    for _ in 1..g.mul.unwrap_or(1) {
        let bare =
            Struct { atoms: unit.atoms.clone(), bonds: unit.bonds.clone(), ..Struct::default() };
        let to_copy = s.merge(&bare);
        let copy = |a: Id| to_copy[&to_unit[&a]];
        all.extend(g.atoms.iter().map(|a| copy(*a)));
        if let (Some((first, out, _)), Some(from)) = (link, tail) {
            s.bonds.add(Bond::new(from, copy(first), BondKind::Single, BondStereo::None));
            tail = Some(copy(out));
        }
    }
    if let (Some((_, out, bond)), Some(tail)) = (link, tail)
        && let Some(b) = s.bonds.get_mut(bond)
    {
        if b.begin == out { b.begin = tail } else { b.end = tail }
    }
    if let Some(g) = s.sgroups.get_mut(id) {
        g.atoms = all;
    }
}

/// Write an RXN file: molecules are sorted to either side of the arrow by position.
pub fn write_rxn(s: &Struct) -> Result<String> {
    if !s.haptics.is_empty() || !s.attachment_groups.is_empty() {
        return write_rxn(&s.with_plain_haptics());
    }
    let arrow = s
        .arrows
        .values()
        .map(|a| (a.pos[0], a.pos[1]))
        .chain(s.multitail_arrows.values().map(|m| (m.spine[0].lerp(m.spine[1], 0.5), m.head)))
        .next();
    let Some((from, to)) = arrow else {
        return bad("a reaction needs an arrow");
    };
    let dir = (to - from).normalized();
    let length = to.dist(from);
    // Molecules joined by an S-group or closer to one plus than another stay one component each.
    let mut sides: [Vec<BTreeSet<Id>>; 3] = Default::default();
    for part in s.components() {
        let Some(b) = s.atom_bounds(part.iter().copied()) else {
            continue;
        };
        let along = (b.center() - from).dot(dir);
        let side = if along <= 0.0 {
            0
        } else if along >= length {
            1
        } else {
            2
        };
        sides[side].push(part);
    }
    let count = |i: usize| sides[i].len();
    let mut out = format!("$RXN\n{}\n  Ketcher\n\n{:3}{:3}", s.name, count(0), count(1));
    if count(2) > 0 {
        write!(out, "{:3}", count(2)).unwrap();
    }
    out.push('\n');
    for part in sides.iter().flatten() {
        let m = s.subset(part).0;
        write!(out, "$MOL\n{}{}", header(""), write_ctab(&m, false)?).unwrap();
    }
    Ok(out)
}

// ---- SDF ----

#[derive(Debug, Clone, Default)]
pub struct SdfRecord {
    pub molfile: String,
    pub props: Vec<(String, String)>,
}

impl SdfRecord {
    pub fn prop(&self, name: &str) -> Option<&str> {
        self.props.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

pub fn read_sdf(text: &str) -> Vec<SdfRecord> {
    let mut out = Vec::new();
    let mut record = SdfRecord::default();
    let mut in_mol = true;
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if line.starts_with("$$$$") {
            if !record.molfile.trim().is_empty() {
                out.push(std::mem::take(&mut record));
            }
            record = SdfRecord::default();
            in_mol = true;
        } else if in_mol {
            record.molfile.push_str(line);
            record.molfile.push('\n');
            in_mol = !line.starts_with("M  END");
        } else if let Some(rest) = line.strip_prefix('>') {
            let name = rest.split_once('<').and_then(|(_, r)| r.rsplit_once('>'));
            let Some((name, _)) = name else { continue };
            // Some files leave out the empty line after the last value.
            let more = |l: &&str| !l.trim().is_empty() && !l.starts_with("$$$$");
            let value: Vec<&str> = std::iter::from_fn(|| lines.next_if(more)).collect();
            record.props.push((name.trim().into(), value.join("\n")));
        }
    }
    if record.molfile.contains("M  END") {
        out.push(record);
    }
    out
}

pub fn write_sdf(records: &[SdfRecord]) -> String {
    let mut out = String::new();
    for r in records {
        out.push_str(r.molfile.trim_end_matches('\n'));
        out.push('\n');
        for (k, v) in &r.props {
            write!(out, ">  <{k}>\n{v}\n\n").unwrap();
        }
        out.push_str("$$$$\n");
    }
    out
}
