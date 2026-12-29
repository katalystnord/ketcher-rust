//! Monomers: the building blocks of peptides, RNA and DNA, the bonds between
//! them, and the library they come from.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::OnceLock;

use serde_json::{Map, Value, json};

use crate::edit::Selection;
use crate::geom::{Vec2, v2};
use crate::model::{Id, Struct};
use crate::scene::Item;

/// Ketcher's library, in KET.
pub const LIBRARY: &str = include_str!("../data/monomers.ket");
/// How far apart the monomers of a chain are.
pub const STEP: f64 = 1.5;
/// Half the size of a monomer on the canvas, about.
pub const REACH: f64 = 0.42;

#[derive(Debug, Clone, PartialEq)]
pub struct Monomer {
    /// Id of its template, which is among the definitions of the document.
    pub template: String,
    pub alias: String,
    pub pos: Vec2,
    /// Everything else in the file.
    pub value: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LinkEnd {
    /// A monomer, and which of its attachment points; hydrogen bonds have none.
    Monomer(Id, String),
    /// Atoms of a molecule: one, or a group.
    Atoms(Vec<Id>),
}

impl LinkEnd {
    pub fn monomer(&self) -> Option<Id> {
        if let LinkEnd::Monomer(id, _) = self { Some(*id) } else { None }
    }
}

/// A bond with a monomer at one end at least.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub ends: [LinkEnd; 2],
    /// The connection as it was read; the ends are filled in on writing.
    pub value: Value,
}

impl Link {
    pub fn new(ends: [LinkEnd; 2], hydrogen: bool) -> Link {
        let kind = if hydrogen { "hydrogen" } else { "single" };
        let value = json!({"connectionType": kind, "endpoint1": {}, "endpoint2": {}});
        Link { ends, value }
    }

    pub fn is_hydrogen(&self) -> bool {
        self.value["connectionType"] == "hydrogen"
    }

    pub fn joins(&self, a: Id, b: Id) -> bool {
        let ends = [self.ends[0].monomer(), self.ends[1].monomer()];
        ends == [Some(a), Some(b)] || ends == [Some(b), Some(a)]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    Peptide,
    Sugar,
    Base,
    Phosphate,
    Chem,
    /// Sugar, base and phosphate in one.
    Nucleotide,
}

/// What a template says about its monomers.
#[derive(Debug, Clone, PartialEq)]
pub struct Kind {
    pub class: Class,
    pub name: String,
    /// `R1`, `R2` and so on.
    pub points: Vec<String>,
    /// One-letter code of the natural monomer it is made from, if any.
    pub analog: String,
    pub is_modified: bool,
    pub is_unresolved: bool,
    /// How many monomers it may stand for, if more than one.
    pub choices: usize,
    /// Drawn on the monomer instead of its alias.
    pub label: Option<String>,
}

impl Kind {
    /// A choice of several has whatever is asked for.
    pub fn has_point(&self, point: &str) -> bool {
        self.choices > 0 || self.points.iter().any(|p| p == point)
    }

    fn unknown() -> Kind {
        Kind {
            class: Class::Chem,
            name: String::new(),
            points: Vec::new(),
            analog: String::new(),
            is_modified: false,
            is_unresolved: true,
            choices: 0,
            label: None,
        }
    }
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

pub fn class_of(template: &Value) -> Class {
    match text(template, "class") {
        "AminoAcid" | "D-AminoAcid" => Class::Peptide,
        "Sugar" => Class::Sugar,
        "Base" => Class::Base,
        "Phosphate" => Class::Phosphate,
        "RNA" | "DNA" => Class::Nucleotide,
        _ => Class::Chem,
    }
}

fn points(template: &Value) -> Vec<String> {
    let mut out = point_names(template);
    out.sort_by_key(|p| (p.len(), p.clone()));
    out.dedup();
    out
}

/// What each attachment point of a template is called, in the order they are
/// written there.
pub fn point_names(template: &Value) -> Vec<String> {
    let mut side = 2;
    let list = template["attachmentPoints"].as_array().into_iter().flatten().enumerate();
    list.map(|(i, p)| match (p["label"].as_str(), text(p, "type")) {
        (Some(label), _) => label.into(),
        (_, "left") => "R1".into(),
        (_, "right") => "R2".into(),
        (_, "side") => {
            side += 1;
            format!("R{side}")
        }
        _ => format!("R{}", i + 1),
    })
    .collect()
}

/// Ids of the templates a mixture or a choice is made of, sorted.
fn options(template: &Value) -> Vec<&str> {
    let list = template["options"].as_array().into_iter().flatten();
    let mut out: Vec<&str> = list.map(|o| text(o, "templateId")).collect();
    out.sort_unstable();
    out
}

fn kind(template: &Value, find: &dyn Fn(&str) -> Option<Kind>) -> Kind {
    let alias = text(template, "alias");
    if template["type"] == "ambiguousMonomerTemplate" {
        let chosen = options(template);
        let kinds: Vec<Kind> = chosen.iter().filter_map(|id| find(id)).collect();
        let Some(first) = kinds.first() else { return Kind::unknown() };
        let same = kinds.iter().all(|k| k.class == first.class);
        let shared = |p: &String| kinds.iter().all(|k| k.points.contains(p));
        let mixture = text(template, "subtype") == "mixture";
        let known = Library::get()
            .choices
            .contains(&(mixture, chosen.iter().map(|id| id.to_string()).collect::<Vec<_>>()));
        return Kind {
            class: if same { first.class } else { Class::Chem },
            name: alias.into(),
            points: first.points.iter().filter(|p| shared(p)).cloned().collect(),
            analog: String::new(),
            is_modified: !known,
            is_unresolved: false,
            choices: chosen.len(),
            label: (mixture || alias.chars().count() > 1).then(|| "%".into()),
        };
    }
    let (analog, long) = (text(template, "naturalAnalogShort"), text(template, "naturalAnalog"));
    let plain = alias.strip_suffix('*').unwrap_or(alias);
    Kind {
        class: class_of(template),
        name: Some(text(template, "fullName")).filter(|n| !n.is_empty()).unwrap_or(alias).into(),
        points: points(template),
        analog: analog.into(),
        is_modified: plain != analog && (long.is_empty() || plain != long),
        is_unresolved: template["unresolved"] == true,
        choices: 0,
        label: None,
    }
}

const PREFIXES: [&str; 2] = ["monomerTemplate-", "ambiguousMonomerTemplate-"];

/// The kinds of all templates a document defines.
pub struct Kinds(HashMap<String, Kind>);

impl Kinds {
    pub fn of(s: &Struct) -> Kinds {
        if s.monomers.is_empty() {
            return Kinds(HashMap::new());
        }
        let mut out: HashMap<String, Kind> = HashMap::new();
        // Choices are made of the others, so they come second.
        for ambiguous in [false, true] {
            for (key, v) in &s.unknown.defs {
                let is = match text(v, "type") {
                    "monomerTemplate" => false,
                    "ambiguousMonomerTemplate" => true,
                    _ => continue,
                };
                if is != ambiguous {
                    continue;
                }
                let find = |id: &str| out.get(id).cloned();
                let new = kind(v, &find);
                let bare = PREFIXES.iter().find_map(|p| key.strip_prefix(p)).unwrap_or(key);
                for id in [text(v, "id"), bare, key] {
                    if !id.is_empty() {
                        out.entry(id.into()).or_insert_with(|| new.clone());
                    }
                }
            }
        }
        Kinds(out)
    }

    pub fn get(&self, m: &Monomer) -> Kind {
        self.0.get(&m.template).cloned().unwrap_or_else(Kind::unknown)
    }
}

/// Which attachment points a bond from the first to the second monomer takes,
/// where that follows from what they are. These are Ketcher's rules.
pub fn points_for(first: (&Kind, &[String]), second: (&Kind, &[String])) -> [Option<String>; 2] {
    [point_for(first, second, true), point_for(second, first, false)]
}

fn point_for(
    (me, free): (&Kind, &[String]),
    (other, others): (&Kind, &[String]),
    is_first: bool,
) -> Option<String> {
    let has = |p: &str| free.iter().any(|f| f == p);
    let their = |p: &str| others.iter().any(|f| f == p);
    let [one] = free else {
        let pick = match me.class {
            Class::Base => return free.first().cloned(),
            Class::Sugar => match other.class {
                Class::Base => has("R3").then_some("R3"),
                Class::Phosphate if their("R1") && has("R2") => Some("R2"),
                Class::Phosphate if has("R1") => Some("R1"),
                _ => None,
            },
            Class::Phosphate => match other.class {
                Class::Sugar if their("R2") && has("R1") => Some("R1"),
                Class::Sugar if !their("R2") && has("R2") => Some("R2"),
                _ => None,
            },
            _ => {
                let forward = has("R2") && their("R1");
                let back = has("R1") && their("R2");
                match (is_first, forward, back) {
                    (true, true, _) | (false, true, false) => Some("R2"),
                    (_, _, true) => Some("R1"),
                    _ => None,
                }
            }
        };
        return pick.map(Into::into);
    };
    Some(one.clone())
}

/// How a bond between two monomers could be made.
#[derive(Debug, Clone, PartialEq)]
pub enum Joint {
    Points(String, String),
    /// Someone has to choose.
    Unclear,
    /// It cannot be made, and why.
    Impossible(&'static str),
}

/// One monomer's place in its chain.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Place {
    /// Counts the amino acids or nucleotides from the start.
    pub number: Option<usize>,
    /// `N`, `C`, `5'` or `3'` at the ends.
    pub end: Option<&'static str>,
}

impl Struct {
    /// Attachment points of a monomer that have no bond yet.
    pub fn free_points(&self, id: Id, kinds: &Kinds) -> Vec<String> {
        let Some(m) = self.monomers.get(id) else { return Vec::new() };
        let taken = |p: &String| {
            let ends = self.links.values().flat_map(|l| &l.ends);
            ends.into_iter().any(|e| matches!(e, LinkEnd::Monomer(m, q) if *m == id && q == p))
        };
        kinds.get(m).points.into_iter().filter(|p| !taken(p)).collect()
    }

    pub fn joint(&self, a: Id, b: Id, hydrogen: bool) -> Joint {
        let (Some(first), Some(second)) = (self.monomers.get(a), self.monomers.get(b)) else {
            return Joint::Impossible("There is no monomer.");
        };
        if a == b {
            return Joint::Impossible("A monomer cannot be bonded to itself.");
        }
        let same = |l: &Link| l.joins(a, b) && l.is_hydrogen() == hydrogen;
        if self.links.values().any(same) {
            let text = "There can't be more than 1 bond between the first and the second monomer";
            return Joint::Impossible(text);
        }
        if hydrogen {
            return Joint::Points(String::new(), String::new());
        }
        let kinds = Kinds::of(self);
        let free = [self.free_points(a, &kinds), self.free_points(b, &kinds)];
        if free.iter().any(Vec::is_empty) {
            return Joint::Impossible("Monomers don't have any connection point available");
        }
        let (first, second) = (kinds.get(first), kinds.get(second));
        match points_for((&first, &free[0]), (&second, &free[1])) {
            [Some(p), Some(q)] => Joint::Points(p, q),
            _ => Joint::Unclear,
        }
    }

    pub fn add_link(&mut self, a: (Id, &str), b: (Id, &str), hydrogen: bool) -> Id {
        let end = |(id, point): (Id, &str)| LinkEnd::Monomer(id, point.into());
        self.links.add(Link::new([end(a), end(b)], hydrogen))
    }

    /// The monomers joined to this one, over any number of bonds.
    pub fn polymer_of(&self, id: Id) -> BTreeSet<Id> {
        let (mut out, mut stack) = (BTreeSet::from([id]), vec![id]);
        while let Some(a) = stack.pop() {
            for l in self.links.values().filter(|l| !l.is_hydrogen()) {
                if let [Some(x), Some(y)] = [l.ends[0].monomer(), l.ends[1].monomer()]
                    && (x == a || y == a)
                {
                    let next = if x == a { y } else { x };
                    if out.insert(next) {
                        stack.push(next);
                    }
                }
            }
        }
        out
    }

    /// Select these monomers with every bond among them.
    pub fn select_monomers(&self, ids: &BTreeSet<Id>) -> Selection {
        let mut out: Selection = ids.iter().copied().map(Item::Monomer).collect();
        let inside =
            |l: &Link| l.ends.iter().all(|e| e.monomer().is_some_and(|m| ids.contains(&m)));
        out.extend(self.links.iter().filter(|(_, l)| inside(l)).map(|(id, _)| Item::Link(id)));
        out
    }

    /// Make a monomer one of another kind, where it is and with its bonds.
    pub(crate) fn put_template(&mut self, id: Id, key: &str, library: &Library) {
        let Some(v) = library.template(key) else { return };
        library.define(self, key, v);
        if let Some(m) = self.monomers.get_mut(id) {
            m.value.insert("type".into(), monomer_type(v).into());
            m.template = text(v, "id").into();
            m.alias = text(v, "alias").into();
        }
    }

    /// Whether these monomers are bonded in a ring.
    pub fn has_ring(&self, ids: &BTreeSet<Id>) -> bool {
        let mut group: BTreeMap<Id, Id> = ids.iter().map(|id| (*id, *id)).collect();
        let mut seen = BTreeSet::new();
        self.links.values().any(|l| {
            let [Some(a), Some(b)] = [l.ends[0].monomer(), l.ends[1].monomer()] else {
                return false;
            };
            let (Some(&x), Some(&y)) = (group.get(&a), group.get(&b)) else { return false };
            if a == b || !seen.insert((a.min(b), a.max(b))) {
                return false;
            }
            group.values_mut().filter(|g| **g == y).for_each(|g| *g = x);
            x == y
        })
    }

    /// What sits at the other end of the bond at one of a monomer's points.
    pub(crate) fn at_points(&self) -> HashMap<(Id, &str), (Id, &str)> {
        let mut out = HashMap::new();
        for l in self.links.values().filter(|l| !l.is_hydrogen()) {
            if let [LinkEnd::Monomer(a, p), LinkEnd::Monomer(b, q)] = &l.ends {
                out.insert((*a, p.as_str()), (*b, q.as_str()));
                out.insert((*b, q.as_str()), (*a, p.as_str()));
            }
        }
        out
    }

    /// Chains from R2 to R1, each from its start. Rings start anywhere.
    pub fn chains(&self) -> Vec<Vec<Id>> {
        let at = self.at_points();
        let step = |id: Id, from: &'static str, to: &str| {
            at.get(&(id, from)).filter(|n| n.1 == to).map(|n| n.0)
        };
        let (mut out, mut seen) = (Vec::new(), BTreeSet::new());
        let starts = self.monomers.ids().filter(|m| step(*m, "R1", "R2").is_none());
        for start in starts.chain(self.monomers.ids()) {
            let mut chain = Vec::new();
            let mut next = Some(start);
            while let Some(id) = next.filter(|id| seen.insert(*id)) {
                chain.push(id);
                next = step(id, "R2", "R1");
            }
            if !chain.is_empty() {
                out.push(chain);
            }
        }
        out
    }

    /// The points a bond is drawn through. In the snake layout the bonds of a
    /// chain leave to the right and come in from the left.
    pub fn link_way(&self, l: &Link, kinds: &Kinds, snake: bool) -> Vec<Vec2> {
        let end = |e: &LinkEnd| match e {
            LinkEnd::Monomer(m, _) => self.monomers.get(*m).map(|m| m.pos),
            LinkEnd::Atoms(a) => a.first().map(|a| match self.contracted_group_of(*a) {
                Some(g) => self.sgroups.get(g).map_or(self.pos(*a), |g| self.contracted_pos(g)),
                None => self.pos(*a),
            }),
        };
        let (Some(a), Some(b)) = (end(&l.ends[0]), end(&l.ends[1])) else { return Vec::new() };
        let point = |i: usize| match &l.ends[i] {
            LinkEnd::Monomer(m, p) => self
                .monomers
                .get(*m)
                .filter(|m| kinds.get(m).class != Class::Base)
                .map_or("", |_| p.as_str()),
            LinkEnd::Atoms(_) => "",
        };
        let (a, b) = match (point(0), point(1)) {
            ("R2", "R1") => (a, b),
            ("R1", "R2") => (b, a),
            _ => return vec![a, b],
        };
        let d = b - a;
        if !snake || d.y.abs() < 0.05 && d.x > 0.0 {
            return vec![a, b];
        }
        // Clear of the monomer, on both sides.
        let out = 0.9;
        let right = a.x + out;
        if d.x > 2.0 * out && d.y >= 0.0 {
            return vec![a, v2(right, a.y), v2(right, b.y), b];
        }
        // The lower of two strands runs to the left, and up to the next row.
        if d.y.abs() < 0.05 && d.x > -1.2 * STEP {
            return vec![a, b];
        }
        if d.y < -0.05 && d.x > 0.0 {
            let (left, right) = (a.x - out, b.x + out);
            let turn = b.y + 0.9;
            return vec![a, v2(left, a.y), v2(left, turn), v2(right, turn), v2(right, b.y), b];
        }
        let left = b.x - out;
        // Below the first row's bases, and between the rows.
        let turn = if d.y > 1.2 { b.y - 0.675 } else { a.y.max(b.y) + 0.9 };
        vec![a, v2(right, a.y), v2(right, turn), v2(left, turn), v2(left, b.y), b]
    }

    /// Numbers and end marks of the monomers in their chains.
    pub fn places(&self, kinds: &Kinds) -> BTreeMap<Id, Place> {
        let at = self.at_points();
        let class = |id: Id| self.monomers.get(id).map(|m| kinds.get(m).class);
        let mut out: BTreeMap<Id, Place> = BTreeMap::new();
        for chain in self.chains() {
            // Parts of one sort: amino acids, or nucleotides.
            let mut parts: Vec<(bool, Vec<(Id, Id)>)> = Vec::new();
            let mut open = false;
            for id in chain {
                let base =
                    || at.get(&(id, "R3")).map(|n| n.0).filter(|b| class(*b) == Some(Class::Base));
                // Which monomer has the number, and which the mark.
                let (peptide, unit) = match class(id) {
                    Some(Class::Peptide) => (true, Some((id, id))),
                    Some(Class::Nucleotide) => (false, Some((id, id))),
                    Some(Class::Sugar) => (false, base().map(|b| (b, id))),
                    Some(Class::Phosphate) => continue,
                    _ => (false, None),
                };
                match (unit, parts.last_mut()) {
                    (Some(u), Some((kind, list))) if open && *kind == peptide => list.push(u),
                    (Some(u), _) => parts.push((peptide, vec![u])),
                    (None, _) => {}
                }
                open = unit.is_some();
            }
            for (peptide, list) in parts {
                let marks = if peptide { ["N", "C"] } else { ["5'", "3'"] };
                for (i, (numbered, marked)) in list.iter().enumerate() {
                    out.entry(*numbered).or_default().number = Some(i + 1);
                    if i == 0 {
                        out.entry(*marked).or_default().end = Some(marks[0]);
                    } else if i + 1 == list.len() {
                        out.entry(*marked).or_default().end = Some(marks[1]);
                    }
                }
            }
        }
        out
    }

    /// Take over the templates of these monomers from another document.
    pub(crate) fn adopt_templates(&mut self, from: &Struct, ids: &BTreeSet<&str>) {
        let mut wanted: BTreeSet<String> = ids.iter().map(|i| i.to_string()).collect();
        for (_, v) in &from.unknown.defs {
            if v["type"] == "ambiguousMonomerTemplate" && wanted.contains(text(v, "id")) {
                wanted.extend(options(v).into_iter().map(Into::into));
            }
        }
        for (key, v) in &from.unknown.defs {
            let is = text(v, "type").ends_with("onomerTemplate");
            if is && wanted.contains(text(v, "id")) {
                self.add_template(key, v);
            }
        }
    }

    pub(crate) fn add_template(&mut self, key: &str, value: &Value) {
        if !self.unknown.defs.iter().any(|d| d.0 == key) {
            self.unknown_mut().defs.push((key.into(), value.clone()));
        }
        let link = json!({"$ref": key});
        if !self.unknown.templates.contains(&link) {
            self.unknown_mut().templates.push(link);
        }
    }

    /// Put a new version of a template in the place of an old one, and point
    /// every monomer made from it at the new one. Used when a monomer of the
    /// user's own is changed.
    pub fn replace_template(&mut self, old: &str, key: &str, value: &Value) {
        let was = old.strip_prefix("monomerTemplate-").unwrap_or(old);
        let now = key.strip_prefix("monomerTemplate-").unwrap_or(key);
        self.unknown_mut().defs.retain(|d| d.0 != old);
        self.unknown_mut().templates.retain(|t| t["$ref"] != old);
        let used = self.monomers.values().any(|m| m.template == was);
        if !used {
            return;
        }
        self.add_template(key, value);
        let alias = value["alias"].as_str().unwrap_or_default().to_string();
        for m in self.monomers.values_mut().filter(|m| m.template == was) {
            m.template = now.to_string();
            m.alias = alias.clone();
        }
    }

    /// Whether a monomer can be opened to be changed: its atoms are known,
    /// and it is not a choice of several.
    pub fn can_edit_monomer(&self, id: Id) -> bool {
        self.template_of(id).is_some_and(|t| t["unresolved"] != true)
            && self.monomer_atoms(id).is_some()
    }

    /// The monomers of the same class and code as this one, itself included.
    pub fn same_monomers(&self, id: Id) -> BTreeSet<Id> {
        let what = |id: Id| Some((class_of(self.template_of(id)?), &self.monomers.get(id)?.alias));
        let Some(wanted) = what(id) else { return BTreeSet::new() };
        self.monomers.ids().filter(|m| what(*m).as_ref() == Some(&wanted)).collect()
    }

    /// Make these monomers from another template. They stay where they are;
    /// bonds on attachment points it does not have go away.
    pub fn use_template(&mut self, ids: &BTreeSet<Id>, key: &str, value: &Value) {
        self.add_template(key, value);
        let alias = value["alias"].as_str().unwrap_or_default().to_string();
        let mut old = BTreeSet::new();
        for id in ids {
            if let Some(m) = self.monomers.get_mut(*id) {
                let now = key.strip_prefix("monomerTemplate-").unwrap_or(key).to_string();
                old.insert(std::mem::replace(&mut m.template, now));
                m.alias = alias.clone();
            }
        }
        let names = point_names(value);
        self.links.retain(|_, l| {
            l.is_hydrogen()
                || l.ends.iter().all(|e| match e {
                    LinkEnd::Monomer(m, point) => !ids.contains(m) || names.contains(point),
                    LinkEnd::Atoms(_) => true,
                })
        });
        old.retain(|t| !self.monomers.values().any(|m| m.template == *t));
        let is_old = |k: &str| old.contains(k.strip_prefix("monomerTemplate-").unwrap_or(k));
        self.unknown_mut().defs.retain(|d| !is_old(&d.0));
        self.unknown_mut().templates.retain(|t| !t["$ref"].as_str().is_some_and(is_old));
    }

    /// Add a piece from the library to the end of a chain: the chain of the
    /// given monomer, or else the one drawn last. Returns the new monomers.
    pub fn append(&mut self, piece: &Struct, to: Option<Id>) -> BTreeSet<Id> {
        let chains = self.chains();
        let chain = match to {
            Some(id) => chains.iter().find(|c| c.contains(&id)),
            None => chains.iter().max_by_key(|c| c.iter().max().copied()),
        };
        let kinds = Kinds::of(self);
        let free =
            |s: &Struct, k: &Kinds, id: Id, p: &str| s.free_points(id, k).iter().any(|f| f == p);
        let last = chain.and_then(|c| c.last()).copied();
        let end = last.filter(|id| free(self, &kinds, *id, "R2"));
        let theirs = Kinds::of(piece);
        let start = piece.chains().first().and_then(|c| c.first().copied());
        let start = start.filter(|id| free(piece, &theirs, *id, "R1"));
        let mut piece = piece.clone();
        let from = start.and_then(|id| piece.monomers.get(id)).map_or(v2(0.0, 0.0), |m| m.pos);
        let place = match last.and_then(|id| self.monomers.get(id)) {
            Some(m) if end.is_some() && start.is_some() => m.pos + v2(STEP, 0.0),
            // Below everything, when it cannot be joined.
            _ => self.bounds().map_or(v2(0.0, 0.0), |b| v2(b.min.x + REACH, b.max.y + STEP)),
        };
        piece.translate(place - from);
        let before: BTreeSet<Id> = self.monomers.ids().collect();
        let index = start.and_then(|id| piece.monomers.ids().position(|i| i == id));
        self.merge(&piece);
        let new: Vec<Id> = self.monomers.ids().filter(|i| !before.contains(i)).collect();
        if let (Some(end), Some(i)) = (end, index) {
            self.add_link((end, "R2"), (new[i], "R1"), false);
        }
        new.into_iter().collect()
    }
}

// ---- the library ----

/// What a monomer made from a template is called in KET.
fn monomer_type(template: &Value) -> &'static str {
    let is_choice = template["type"] == "ambiguousMonomerTemplate";
    if is_choice { "ambiguousMonomer" } else { "monomer" }
}

/// Something to pick from the library.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Key of its template, or of a group of three.
    pub key: String,
    pub alias: String,
    pub kind: Kind,
    pub is_preset: bool,
}

/// A sugar with a base, a phosphate or both, under a name.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Preset {
    pub name: String,
    /// Keys of the sugar, the base and the phosphate.
    pub parts: [Option<String>; 3],
    /// The phosphate comes before the sugar, not after it.
    pub is_left: bool,
}

#[derive(Clone)]
pub struct Library {
    all: Map<String, Value>,
    /// Keys of what was added to Ketcher's own.
    own: Vec<String>,
    /// In the order they are listed.
    pub entries: Vec<Entry>,
    /// Choices and mixtures it has, by what they are made of.
    choices: BTreeSet<(bool, Vec<String>)>,
}

impl Library {
    pub fn get() -> &'static Library {
        static LIBRARY_READ: OnceLock<Library> = OnceLock::new();
        LIBRARY_READ.get_or_init(|| Library::read(LIBRARY))
    }

    fn read(ket: &str) -> Library {
        let Ok(Value::Object(all)) = serde_json::from_str(ket) else {
            unreachable!("the library is part of the program");
        };
        let choices = all.values().filter(|v| v["type"] == "ambiguousMonomerTemplate");
        let choices = choices.map(|v| {
            let ids = options(v).into_iter().map(Into::into).collect();
            (text(v, "subtype") == "mixture", ids)
        });
        let choices = choices.collect();
        let entries = Library::list(&all);
        Library { all, own: Vec::new(), entries, choices }
    }

    fn list(all: &Map<String, Value>) -> Vec<Entry> {
        let mut entries = Vec::new();
        let plain = |id: &str| {
            let v = all.get(&format!("monomerTemplate-{id}"))?;
            Some(kind(v, &|_| None))
        };
        for (key, v) in all.iter().filter(|(_, v)| v["hidden"] != true) {
            let is_preset = v["type"] == "monomerGroupTemplate";
            let (alias, kind) = match text(v, "type") {
                "monomerTemplate" => (text(v, "alias"), kind(v, &|_| None)),
                "monomerGroupTemplate" => {
                    let kind = Kind { is_unresolved: false, ..Kind::unknown() };
                    (text(v, "name"), Kind { name: text(v, "name").into(), ..kind })
                }
                "ambiguousMonomerTemplate" => {
                    let kinds: Vec<Kind> = options(v).into_iter().filter_map(plain).collect();
                    let Some(first) = kinds.first() else { continue };
                    let class = first.class;
                    let new = Kind {
                        choices: kinds.len(),
                        is_unresolved: false,
                        class,
                        ..Kind::unknown()
                    };
                    (text(v, "alias"), new)
                }
                _ => continue,
            };
            entries.push(Entry { key: key.clone(), alias: alias.into(), kind, is_preset });
        }
        // By natural monomer, that one first, then by name.
        entries.sort_by_cached_key(|e| {
            let analog = &e.kind.analog;
            let sorted = if e.is_preset { String::new() } else { e.alias.to_lowercase() };
            (e.kind.choices > 0, analog.is_empty(), analog.clone(), e.alias != *analog, sorted)
        });
        entries
    }

    /// Put a preset in the library. Returns its key.
    pub fn add_preset(&mut self, p: &Preset) -> String {
        let refs: Vec<Value> = p.parts.iter().flatten().map(|k| json!({"$ref": k})).collect();
        let key = format!("monomerGroupTemplate-{}", p.name);
        let bond = |a: &str, p: &str, b: &str, q: &str| {
            json!({
                "connectionType": "single",
                "endpoint1": {"templateId": a, "attachmentPointId": p},
                "endpoint2": {"templateId": b, "attachmentPointId": q},
            })
        };
        let mut bonds = Vec::new();
        let [sugar, base, phosphate] = p.parts.each_ref().map(Option::as_deref);
        if let (Some(base), Some(sugar)) = (base, sugar) {
            bonds.push(bond(base, "R1", sugar, "R3"));
        }
        if let (Some(sugar), Some(phosphate)) = (sugar, phosphate) {
            let (from, to) = if p.is_left { ("R1", "R2") } else { ("R2", "R1") };
            bonds.push(bond(sugar, from, phosphate, to));
        }
        let value = json!({
            "type": "monomerGroupTemplate",
            "id": p.name,
            "name": p.name,
            "class": "RNA",
            "templates": refs,
            "connections": bonds,
        });
        self.forget_own(&key);
        self.add_own(&key, value);
        key
    }

    /// The parts of a preset, by its key.
    pub fn preset(&self, key: &str) -> Option<Preset> {
        let v = self.all.get(key).filter(|v| v["type"] == "monomerGroupTemplate")?;
        let refs = v["templates"].as_array()?.iter().map(|r| text(r, "$ref"));
        let find = |c: Class| {
            let is = |r: &&str| self.all.get(*r).is_some_and(|t| class_of(t) == c);
            refs.clone().find(is).map(String::from)
        };
        let parts = [Class::Sugar, Class::Base, Class::Phosphate].map(find);
        let is_left = v["connections"].as_array().into_iter().flatten().any(|c| {
            let ends = [&c["endpoint1"], &c["endpoint2"]];
            let at = |part: &Option<String>, point: &str| {
                ends.iter().any(|e| {
                    Some(text(e, "templateId")) == part.as_deref()
                        && text(e, "attachmentPointId") == point
                })
            };
            at(&parts[0], "R1") && at(&parts[2], "R2")
        });
        Some(Preset { name: text(v, "name").into(), parts, is_left })
    }

    /// The attachment points that presets join this monomer by.
    pub fn points_for_presets(&self, key: &str) -> BTreeSet<String> {
        let id = key.strip_prefix("monomerTemplate-").unwrap_or(key);
        let is_it = |v: &Value| v.as_str().is_some_and(|t| t == key || t == id);
        let of = self.all.get(key).map(class_of);
        let mut out = BTreeSet::new();
        for v in self.all.values().filter(|v| v["type"] == "monomerGroupTemplate") {
            let parts = v["templates"].as_array().map_or(&[][..], Vec::as_slice);
            if !parts.iter().any(|p| is_it(&p["$ref"])) {
                continue;
            }
            let bonds = v["connections"].as_array().map_or(&[][..], Vec::as_slice);
            for end in bonds.iter().flat_map(|b| [&b["endpoint1"], &b["endpoint2"]]) {
                if is_it(&end["templateId"]) {
                    out.extend(end["attachmentPointId"].as_str().map(String::from));
                }
            }
            if bonds.is_empty() {
                // What Ketcher takes for granted then.
                let has = |c: Class| {
                    parts.iter().any(|p| self.all.get(text(p, "$ref")).map(class_of) == Some(c))
                };
                let usual = [
                    (Class::Base, Class::Sugar, "R1"),
                    (Class::Sugar, Class::Phosphate, "R1"),
                    (Class::Sugar, Class::Base, "R3"),
                    (Class::Phosphate, Class::Sugar, "R2"),
                ];
                let here = usual.iter().filter(|u| of == Some(u.0) && has(u.1));
                out.extend(here.map(|u| u.2.to_string()));
            }
        }
        out
    }

    /// Whether the phosphate can go to the left and to the right of the sugar.
    pub fn phosphate_sides(&self, parts: &[Option<String>; 3]) -> [bool; 2] {
        let has = |part: &Option<String>, point: &str| {
            let Some(v) = part.as_ref().and_then(|k| self.all.get(k)) else { return true };
            points(v).iter().any(|p| p == point)
        };
        let [sugar, _, phosphate] = parts;
        [has(sugar, "R1") && has(phosphate, "R2"), has(sugar, "R2") && has(phosphate, "R1")]
    }

    /// What a preset of these parts is called: `sugar(base)phosphate`.
    pub fn preset_name(&self, parts: [Option<&str>; 3]) -> String {
        let alias = |k: &Option<&str>| {
            let v = self.all.get((*k)?)?;
            Some(text(v, "alias").to_string())
        };
        let [sugar, base, phosphate] = parts.each_ref().map(alias);
        let (sugar, base, phosphate) =
            (sugar.unwrap_or_default(), base.unwrap_or_default(), phosphate.unwrap_or_default());
        let middle = if base.is_empty() && (sugar.is_empty() || phosphate.is_empty()) {
            String::new()
        } else if !sugar.is_empty() || !phosphate.is_empty() {
            format!("({base})")
        } else {
            base.clone()
        };
        format!("{sugar}{middle}{phosphate}")
    }

    /// Whether the library has a preset of this name.
    pub fn has_preset(&self, name: &str) -> bool {
        self.all.values().any(|v| v["type"] == "monomerGroupTemplate" && v["name"] == name)
    }

    /// Add a template of the user's.
    /// Is this one the user's own, and so theirs to change?
    pub fn is_own(&self, key: &str) -> bool {
        self.own.iter().any(|k| k == key)
    }

    /// The entry of a key.
    pub fn entry(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key == key)
    }

    /// One template, as it is written in the library.
    pub fn template(&self, key: &str) -> Option<&Value> {
        self.all.get(key)
    }

    /// Take one of the user's own away, when it is replaced by another.
    pub fn forget_own(&mut self, key: &str) {
        self.all.remove(key);
        self.own.retain(|k| k != key);
        if let Some(list) = self.all["root"]["templates"].as_array_mut() {
            list.retain(|r| r["$ref"] != key);
        }
        self.entries = Library::list(&self.all);
    }

    pub fn add_own(&mut self, key: &str, template: Value) {
        if self.all.insert(key.into(), template).is_none() {
            self.own.push(key.into());
            if let Some(list) = self.all["root"]["templates"].as_array_mut() {
                list.push(json!({"$ref": key}));
            }
        }
        self.entries = Library::list(&self.all);
    }

    /// The user's templates, to keep them for the next time.
    pub fn own(&self) -> String {
        let own = self.own.iter().filter_map(|k| Some((k.clone(), self.all.get(k)?.clone())));
        Value::Object(own.collect()).to_string()
    }

    pub fn restore(&mut self, own: &str) {
        if let Ok(Value::Object(own)) = serde_json::from_str(own) {
            let kept = |v: &Value| {
                let kind = text(v, "type");
                kind == "monomerTemplate" || kind == "monomerGroupTemplate"
            };
            for (key, v) in own.into_iter().filter(|(_, v)| kept(v)) {
                self.add_own(&key, v);
            }
        }
    }

    /// Key of a monomer that is not modified, by its code.
    pub(crate) fn standard(&self, of: Class, alias: &str, is_dna: bool) -> Option<String> {
        // Some choices of bases come with T and with U.
        let other = if is_dna { "U___Uracil" } else { "T___Thymine" };
        let fits = |e: &&Entry| {
            e.alias == alias
                && e.kind.class == of
                && !e.is_preset
                && (e.kind.choices == 0 || !options(&self.all[&e.key]).contains(&other))
        };
        self.entries.iter().find(fits).map(|e| e.key.clone())
    }

    /// All of it, as KET.
    pub fn text(&self) -> String {
        serde_json::to_string(&self.all).unwrap_or_default()
    }

    /// Whether another monomer of this polymer has this code or alias.
    /// Every modification type the library knows, in order, to offer when a
    /// monomer of your own is made.
    pub fn modification_types(&self) -> Vec<String> {
        let all = self.all.values().filter_map(|v| v["modificationTypes"].as_array());
        let mut out: Vec<String> =
            all.flatten().filter_map(|t| t.as_str()).map(String::from).collect();
        out.sort();
        out.dedup();
        out
    }

    pub fn has(&self, key: &str, wanted: &str, of: Class) -> bool {
        self.has_but(None, key, wanted, of)
    }

    /// The same, but blind to one template: the one being changed.
    pub fn has_but(&self, but: Option<&str>, key: &str, wanted: &str, of: Class) -> bool {
        let polymer = |c: Class| match c {
            Class::Peptide => 0,
            Class::Chem => 1,
            _ => 2,
        };
        let same = |(k, v): &(&String, &Value)| {
            v["type"] == "monomerTemplate"
                && polymer(class_of(v)) == polymer(of)
                && Some(k.as_str()) != but
        };
        self.all.iter().filter(same).any(|(_, v)| v[key] == wanted)
    }

    /// The base that an entry brings along, or that it is.
    pub fn base_of<'a>(&'a self, entry: &'a Entry) -> Option<&'a Entry> {
        if entry.is_preset {
            return self.entry(self.preset(&entry.key)?.parts[1].as_deref()?);
        }
        matches!(entry.kind.class, Class::Base | Class::Nucleotide).then_some(entry)
    }

    /// An entry as something to put on the canvas: a monomer, or a sugar with
    /// its base below and its phosphate to the right.
    pub fn piece(&self, entry: &Entry) -> Struct {
        let mut s = Struct::default();
        if !entry.is_preset {
            self.add(&mut s, &entry.key, v2(0.0, 0.0));
            return s;
        }
        let Some(Preset { parts: [sugar, base, phosphate], is_left, .. }) = self.preset(&entry.key)
        else {
            return s;
        };
        let mut add = |k: Option<String>, x, y| k.and_then(|k| self.add(&mut s, &k, v2(x, y)));
        let Some(sugar) = add(sugar, 0.0, 0.0) else { return s };
        let base = add(base, 0.0, STEP);
        let phosphate = add(phosphate, if is_left { -STEP } else { STEP }, 0.0);
        if let Some(base) = base {
            s.add_link((sugar, "R3"), (base, "R1"), false);
        }
        match phosphate {
            Some(p) if is_left => drop(s.add_link((p, "R2"), (sugar, "R1"), false)),
            Some(p) => drop(s.add_link((sugar, "R2"), (p, "R1"), false)),
            None => {}
        }
        s
    }

    /// Every monomer it has, in its own order.
    pub(crate) fn templates(&self) -> impl Iterator<Item = (&str, &Value, Kind)> {
        let all = self.all.iter().filter(|(_, v)| v["type"] == "monomerTemplate");
        all.map(|(k, v)| (k.as_str(), v, kind(v, &|_| None)))
    }

    /// Add a template to a document, with those it is a choice of.
    fn define(&self, s: &mut Struct, key: &str, v: &Value) {
        s.add_template(key, v);
        for id in options(v) {
            let key = format!("monomerTemplate-{id}");
            if let Some(v) = self.all.get(&key) {
                s.add_template(&key, v);
            }
        }
    }

    pub(crate) fn add(&self, s: &mut Struct, key: &str, pos: Vec2) -> Option<Id> {
        let v = self.all.get(key)?;
        self.define(s, key, v);
        let Value::Object(value) = json!({"type": monomer_type(v)}) else { return None };
        let (template, alias) = (text(v, "id").into(), text(v, "alias").into());
        Some(s.monomers.add(Monomer { template, alias, pos, value }))
    }
}
