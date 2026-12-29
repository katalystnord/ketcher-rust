//! KET, the native file format of Ketcher.
//!
//! Molecules, reactions, text, shapes, images and monomers become part of the
//! [`Struct`]. Everything else in a file (templates of monomers, connections of
//! molecules) is kept as it was read and written back, so opening and saving a
//! file loses nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde_json::{Map, Value, json};

use crate::elements::element;
use crate::geom::{Rect, Vec2, v2};
use crate::haptic::{AttachmentGroup, Haptic, HapticEnd, is_center};
use crate::model::*;
use crate::monomers::{Link, LinkEnd, Monomer};

#[derive(Debug)]
pub struct KetError(String);

impl fmt::Display for KetError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "not a valid KET file: {}", self.0)
    }
}
impl std::error::Error for KetError {}

fn err<T>(what: impl Into<String>) -> Result<T, KetError> {
    Err(KetError(what.into()))
}

/// The shape of a group's brackets, when both have the same. For one evening
/// this program wrote it as a single word.
fn brackets(v: &Value) -> Option<Brackets> {
    let one = |key: &str| v.get(key)?.get("type")?.as_str();
    match v.as_str().or_else(|| one("opening").filter(|a| one("closing") == Some(*a)))? {
        "round" => Some(Brackets::Round),
        name => {
            Some(Brackets::ALL.into_iter().find(|b| b.name() == name).unwrap_or(Brackets::Square))
        }
    }
}

pub fn read(text: &str) -> Result<Struct, KetError> {
    let ket: Value = serde_json::from_str(text).map_err(|e| KetError(e.to_string()))?;
    let Some(root) = ket.get("root").and_then(Value::as_object) else {
        return err("there is no root");
    };
    let nodes: Vec<&Value> = match root.get("nodes") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(Value::Object(o)) => o.values().collect(),
        _ => return err("root has no nodes"),
    };
    let mut s = Struct {
        name: ket.pointer("/header/moleculeName").and_then(Value::as_str).unwrap_or("").into(),
        ..Struct::default()
    };
    // Atom ids by molecule key and position, for connections.
    let mut places: BTreeMap<String, Vec<Option<Id>>> = BTreeMap::new();
    // Attachment groups of haptic bonds, by molecule key and group.
    let mut groups: Groups = BTreeMap::new();
    // Monomer ids by their keys.
    let mut monomers: BTreeMap<String, Id> = BTreeMap::new();
    let mut used = BTreeSet::from(["root", "header", "ket_version"]);
    for node in nodes {
        let key = node.get("$ref").and_then(Value::as_str);
        let def = match key {
            Some(k) => ket.get(k),
            None => Some(node),
        };
        let Some(def) = def else { continue };
        let known = match def.get("type").and_then(Value::as_str) {
            Some("molecule") => read_molecule(def, None).map(|(m, ids)| {
                let map = s.merge(&m);
                let ids: Vec<Option<Id>> =
                    ids.into_iter().map(|i| i.and_then(|i| map.get(&i).copied())).collect();
                let key = key.unwrap_or_default();
                for g in def.get("attachmentGroups").and_then(Value::as_array).into_iter().flatten()
                {
                    let atoms = g["atoms"].as_array().into_iter().flatten();
                    let atoms: Option<Vec<Id>> =
                        atoms.map(|a| *ids.get(index(a)?).unwrap_or(&None)).collect();
                    let atoms = atoms.filter(|a| a.len() >= 2);
                    if let (Some(id), Some(atoms)) = (name(&g["id"]), atoms) {
                        let known = groups.entry((key.into(), id));
                        known.or_insert_with(|| s.attachment_groups.add(AttachmentGroup { atoms }));
                    }
                }
                places.insert(key.into(), ids);
            }),
            Some("rgroup") => read_rgroup(def).map(|m| {
                s.merge(&m);
            }),
            Some("arrow") => read_arrow(def).map(|a| {
                s.arrows.add(a);
            }),
            Some("plus") => point_array(def.get("location")).map(|(p, _)| {
                s.pluses.add(p);
            }),
            Some("simpleObject") => read_shape(def).map(|a| {
                s.shapes.add(a);
            }),
            Some("text") => read_text(def).map(|a| {
                s.texts.add(a);
            }),
            Some("image") => read_image(def).map(|a| {
                s.images.add(a);
            }),
            Some("multi-tailed-arrow") => read_multitail(def).map(|a| {
                s.multitail_arrows.add(a);
            }),
            Some("monomer" | "ambiguousMonomer") => read_monomer(def).map(|m| {
                monomers.insert(key.unwrap_or_default().into(), s.monomers.add(m));
            }),
            _ => None,
        };
        if known.is_some() {
            used.extend(key);
        } else {
            s.unknown_mut().nodes.push(node.clone());
        }
    }
    for (k, v) in root {
        match (k.as_str(), v) {
            ("nodes", _) => {}
            ("templates", Value::Array(a)) => s.unknown_mut().templates = a.clone(),
            ("connections", Value::Array(a)) => {
                for c in a {
                    let ends = ["endpoint1", "endpoint2"].map(|e| c.get(e));
                    let kind = c.get("type").or_else(|| c.get("connectionType"));
                    if kind.and_then(Value::as_str) == Some("haptic") {
                        if let [Some(a), Some(b)] = ends.map(|e| haptic_end(e?, &places, &groups)) {
                            s.haptics.add(Haptic { ends: [a, b] });
                        }
                        continue;
                    }
                    let atoms = ends.map(|e| endpoint_atom(e, &places));
                    let monomer = ends.map(|e| {
                        let e = e?;
                        let id = *monomers.get(e.get("monomerId")?.as_str()?)?;
                        Some(LinkEnd::Monomer(
                            id,
                            string(e.get("attachmentPointId")).unwrap_or_default(),
                        ))
                    });
                    let value = c.clone();
                    if monomer.iter().all(Option::is_none) {
                        s.unknown_mut().connections.push(Connection { value, ends: atoms });
                        continue;
                    }
                    let [a, b] = atoms.map(|a| (!a.is_empty()).then_some(LinkEnd::Atoms(a)));
                    let [m, n] = monomer;
                    if let (Some(a), Some(b)) = (m.or(a), n.or(b)) {
                        s.links.add(Link { ends: [a, b], value });
                    }
                }
            }
            _ => s.unknown_mut().root.push((k.clone(), v.clone())),
        }
    }
    if let Some(all) = ket.as_object() {
        s.unknown_mut().defs = all
            .iter()
            .filter(|(k, _)| !used.contains(k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
    }
    Ok(s)
}

fn read_monomer(v: &Value) -> Option<Monomer> {
    let mut value = v.as_object()?.clone();
    let text = |key: &str| string(v.get(key)).unwrap_or_default();
    let (template, alias, pos) = (text("templateId"), text("alias"), point(v.get("position"))?);
    ["id", "templateId", "alias", "position"].iter().for_each(|k| drop(value.remove(*k)));
    Some(Monomer { template, alias, pos, value })
}

type Groups = BTreeMap<(String, String), Id>;

fn endpoint_atom(end: Option<&Value>, places: &BTreeMap<String, Vec<Option<Id>>>) -> Vec<Id> {
    let find = || {
        let end = end?;
        *places.get(end.get("moleculeId")?.as_str()?)?.get(index(end.get("atomId")?)?)?
    };
    find().into_iter().collect()
}

fn haptic_end(
    end: &Value,
    places: &BTreeMap<String, Vec<Option<Id>>>,
    groups: &Groups,
) -> Option<HapticEnd> {
    if end.get("atomId").is_some() {
        return endpoint_atom(Some(end), places).first().copied().map(HapticEnd::Atom);
    }
    let molecule = end.get("moleculeId")?.as_str()?.to_string();
    groups.get(&(molecule, name(end.get("attachmentGroupId")?)?)).copied().map(HapticEnd::Group)
}

/// A position in a list, which files give as a number or as text.
fn index(v: &Value) -> Option<usize> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok()).map(|i| i as usize)
}

/// A name, which files give as text or as a number.
fn name(v: &Value) -> Option<String> {
    v.as_str().map(String::from).or_else(|| v.as_u64().map(|n| n.to_string()))
}

// ---- reading ----

fn num(v: Option<&Value>) -> Option<f64> {
    v?.as_f64().filter(|x| x.is_finite())
}
fn int(v: Option<&Value>) -> Option<i32> {
    num(v).map(|x| x as i32)
}
fn small(v: Option<&Value>) -> Option<u8> {
    int(v).map(|n| n as u8)
}
fn string(v: Option<&Value>) -> Option<String> {
    v?.as_str().map(Into::into)
}
fn flag(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        _ => false,
    }
}
/// `{x, y}` with y turned to point down.
fn point(v: Option<&Value>) -> Option<Vec2> {
    Some(v2(num(v?.get("x"))?, 0.0 - num(v?.get("y"))?))
}
fn point_array(v: Option<&Value>) -> Option<(Vec2, f64)> {
    let v = v?;
    Some((v2(num(v.get(0))?, 0.0 - num(v.get(1))?), num(v.get(2)).unwrap_or(0.0)))
}
fn point_pair(v: Option<&Value>) -> Option<[Vec2; 2]> {
    let v = v?;
    Some([point(v.get(0))?, point(v.get(1))?])
}

/// The molecule and, for each entry of `atoms`, the id it got.
pub(crate) fn read_molecule(v: &Value, rgroup: Option<u32>) -> Option<(Struct, Vec<Option<Id>>)> {
    let mut s = Struct::default();
    let mut ids = Vec::new();
    let list = |key: &str| v.get(key).and_then(Value::as_array).into_iter().flatten();
    for a in list("atoms") {
        let atom = match a.get("type").and_then(Value::as_str) {
            None | Some("atom-list" | "rg-label") => read_atom(a),
            _ => None,
        };
        ids.push(atom.map(|atom| s.atoms.add(Atom { rgroup, ..atom })));
    }
    let id = |v: Option<&Value>| *ids.get(v?.as_u64()? as usize)?;
    for b in list("bonds") {
        let ends = b.get("atoms");
        let (Some(begin), Some(end)) =
            (id(ends.and_then(|e| e.get(0))), id(ends.and_then(|e| e.get(1))))
        else {
            continue;
        };
        s.bonds.add(Bond {
            begin,
            end,
            kind: small(b.get("type")).map_or(BondKind::Single, Into::into),
            stereo: small(b.get("stereo")).unwrap_or(0).into(),
            topology: small(b.get("topology")).unwrap_or(0).into(),
            reacting_center: int(b.get("center")).unwrap_or(0),
            cip: string(b.get("cip")),
            custom_query: string(b.get("customQuery")),
        });
    }
    for g in list("sgroups") {
        let listed = g.get("atoms").and_then(Value::as_array);
        let atoms: Vec<Id> = listed.into_iter().flatten().filter_map(|a| id(Some(a))).collect();
        if atoms.is_empty() && listed.is_some_and(|l| !l.is_empty()) {
            continue;
        }
        let text = |key: &str| string(g.get(key));
        let points = g.get("attachmentPoints").and_then(Value::as_array);
        s.sgroups.add(SGroup {
            kind: text("type").map_or(SGroupKind::Generic, |t| t.as_str().into()),
            atoms,
            mul: int(g.get("mul")).map(|m| m.max(1) as u32),
            subscript: text("subscript").unwrap_or_default(),
            connectivity: text("connectivity").unwrap_or_default().to_lowercase(),
            subtype: text("subtype"),
            name: text("name").unwrap_or_default(),
            expanded: g.get("expanded").and_then(Value::as_bool),
            class: text("class"),
            attachment_points: points
                .into_iter()
                .flatten()
                .filter_map(|p| {
                    Some(AttachmentPoint {
                        atom: id(p.get("attachmentAtom"))?,
                        leaving: id(p.get("leavingAtom")),
                        id: string(p.get("attachmentId")),
                    })
                })
                .collect(),
            absolute: g.get("placement").and_then(Value::as_bool),
            attached: g.get("display").and_then(Value::as_bool),
            context: text("context"),
            field_name: text("fieldName").unwrap_or_default(),
            field_value: text("fieldData").unwrap_or_default(),
            label_pos: None,
            brackets: g.get("brackets").and_then(brackets),
        });
    }
    let note = |key: &str| v.get(key).filter(|v| !v.is_null()).cloned();
    if let Some(atom) = s.atoms.ids().next() {
        let note = MoleculeNote {
            atom,
            stereo_flag_position: note("stereoFlagPosition"),
            properties: note("properties"),
        };
        if note.stereo_flag_position.is_some() || note.properties.is_some() {
            s.notes.push(note);
        }
    }
    Some((s, ids))
}

fn read_atom(v: &Value) -> Option<Atom> {
    let (pos, z) = point_array(v.get("location"))?;
    let mut a = Atom { pos, z, ..Atom::default() };
    a.attachment_points = int(v.get("attachmentPoints")).unwrap_or(0) as u8;
    match v.get("type").and_then(Value::as_str) {
        Some("rg-label") => {
            a.label = "R#".into();
            let refs = v.get("$refs").and_then(Value::as_array).into_iter().flatten();
            a.rglabel = Some(rgroup_mask(
                refs.filter_map(|r| r.as_str()?.strip_prefix("rg-")?.parse().ok()),
            ));
            return Some(a);
        }
        Some("atom-list") => {
            a.label = "L#".into();
            let elements = v.get("elements").and_then(Value::as_array).into_iter().flatten();
            a.atom_list = Some(AtomList {
                not_list: flag(v.get("notList")),
                ids: elements
                    .filter_map(|e| element(e.as_str()?))
                    .map(|e| u32::from(e.number))
                    .collect(),
            });
        }
        _ => {
            a.label = string(v.get("label"))?;
            a.aam = int(v.get("mapping")).unwrap_or(0);
        }
    }
    a.alias = string(v.get("alias"));
    a.charge = int(v.get("charge")).unwrap_or(0);
    a.explicit_valence = int(v.get("explicitValence")).unwrap_or(-1);
    a.isotope = int(v.get("isotope"));
    a.radical = small(v.get("radical")).unwrap_or(0).into();
    a.cip = string(v.get("cip"));
    a.stereo_label = string(v.get("stereoLabel"));
    a.stereo_parity = int(v.get("stereoParity")).unwrap_or(0);
    a.ring_bond_count = int(v.get("ringBondCount")).unwrap_or(0);
    a.substitution_count = int(v.get("substitutionCount")).unwrap_or(0);
    a.unsaturated = flag(v.get("unsaturatedAtom"));
    a.h_count = int(v.get("hCount")).unwrap_or(0);
    a.inv_ret = small(v.get("invRet")).unwrap_or(0).into();
    a.exact_change = flag(v.get("exactChangeFlag"));
    a.implicit_h_count = int(v.get("implicitHCount"));
    if let Some(q) = v.get("queryProperties") {
        a.query = QueryProps {
            aromaticity: string(q.get("aromaticity")),
            ring_membership: int(q.get("ringMembership")),
            ring_size: int(q.get("ringSize")),
            connectivity: int(q.get("connectivity")),
            chirality: string(q.get("chirality")),
            custom_query: string(q.get("customQuery")),
        };
        if a.query.custom_query.is_some() {
            a.label = "A".into();
        }
    }
    Some(a)
}

fn read_rgroup(v: &Value) -> Option<Struct> {
    let logic = v.get("rlogic")?;
    let number = int(logic.get("number")).filter(|n| (1..=32).contains(n))? as u32;
    let (mut s, _) = read_molecule(v, Some(number))?;
    s.rgroups.insert(
        number,
        RGroup {
            range: string(logic.get("range")).unwrap_or_default(),
            resth: flag(logic.get("resth")),
            if_then: int(logic.get("ifthen")).unwrap_or(0) as u32,
        },
    );
    Some(s)
}

fn read_arrow(v: &Value) -> Option<Arrow> {
    let d = v.get("data")?;
    Some(Arrow {
        mode: d.get("mode")?.as_str()?.into(),
        pos: point_pair(d.get("pos"))?,
        height: num(d.get("height")),
    })
}

fn read_shape(v: &Value) -> Option<Shape> {
    let d = v.get("data")?;
    Some(Shape {
        mode: ShapeMode::named(d.get("mode")?.as_str()?)?,
        pos: point_pair(d.get("pos"))?,
    })
}

fn read_image(v: &Value) -> Option<Image> {
    let b = v.get("boundingBox")?;
    let min = point(Some(b))?;
    let size = v2(num(b.get("width"))?, num(b.get("height"))?);
    Some(Image {
        format: string(v.get("format"))?,
        rect: Rect::new(min, min + size),
        data: string(v.get("data"))?,
    })
}

fn read_multitail(v: &Value) -> Option<MultitailArrow> {
    let d = v.get("data")?;
    let tails = d.pointer("/tails/pos")?.as_array()?;
    Some(MultitailArrow {
        head: point(d.pointer("/head/position"))?,
        spine: point_pair(d.pointer("/spine/pos"))?,
        tails: tails.iter().map(|t| point(Some(t))).collect::<Option<_>>()?,
    })
}

fn read_text(v: &Value) -> Option<Text> {
    if let (Some(b), Some(list)) =
        (v.get("boundingBox"), v.get("paragraphs").and_then(Value::as_array))
    {
        let run = |p: &Value| TextRun {
            text: string(p.get("text")).unwrap_or_default(),
            bold: flag(p.get("bold")),
            italic: flag(p.get("italic")),
            subscript: flag(p.get("subscript")),
            superscript: flag(p.get("superscript")),
            size: num(p.pointer("/font/size")),
            family: string(p.pointer("/font/family")),
            color: string(p.get("color")),
        };
        return Some(Text {
            pos: point(Some(b))?,
            size: v2(num(b.get("width")).unwrap_or(0.0), num(b.get("height")).unwrap_or(0.0)),
            paragraphs: list
                .iter()
                .map(|p| Paragraph {
                    runs: p
                        .get("parts")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .map(run)
                        .collect(),
                    alignment: string(p.get("alignment")),
                    indent: p.get("indent").cloned(),
                })
                .collect(),
        });
    }
    // Before KET 2.0: rich text serialized as a string by the web text editor.
    let d = v.get("data")?;
    let pos = point(d.get("position")).or_else(|| point(d.pointer("/pos/0")))?;
    let far = point(d.pointer("/pos/2")).unwrap_or(pos) - pos;
    let raw = d.get("content")?.as_str()?;
    let paragraphs = match serde_json::from_str::<Value>(raw) {
        Ok(c) if c.get("blocks").is_some_and(Value::is_array) => read_draft(&c),
        Ok(c) if c.pointer("/root/children").is_some_and(Value::is_array) => read_lexical(&c),
        _ => vec![Paragraph {
            runs: vec![TextRun { text: raw.into(), ..TextRun::default() }],
            ..Paragraph::default()
        }],
    };
    Some(Text { pos, size: v2(far.x.abs(), far.y.abs()), paragraphs })
}

fn read_lexical(c: &Value) -> Vec<Paragraph> {
    let children =
        |v: &Value| v.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
    let run = |t: &Value| {
        let format = int(t.get("format")).unwrap_or(0);
        let style = string(t.get("style")).unwrap_or_default();
        let css = |name: &str| {
            style.split(';').find_map(|kv| {
                let (k, v) = kv.split_once(':')?;
                (k.trim() == name).then(|| v.trim().to_owned())
            })
        };
        TextRun {
            text: string(t.get("text")).unwrap_or_default(),
            bold: format & 1 != 0,
            italic: format & 2 != 0,
            subscript: format & 32 != 0,
            superscript: format & 64 != 0,
            size: css("font-size").and_then(|v| v.trim_end_matches("px").parse().ok()),
            family: string(t.get("font")),
            color: css("color"),
        }
    };
    children(&c["root"])
        .iter()
        .map(|p| Paragraph {
            runs: children(p)
                .iter()
                .filter(|t| t.get("type").and_then(Value::as_str) == Some("text"))
                .map(run)
                .collect(),
            alignment: string(p.get("alignment")),
            indent: None,
        })
        .collect()
}

fn read_draft(c: &Value) -> Vec<Paragraph> {
    let blocks = c["blocks"].as_array().into_iter().flatten();
    blocks
        .map(|b| {
            // Style ranges count UTF-16 units, as JavaScript does.
            let text: Vec<char> = b["text"].as_str().unwrap_or("").chars().collect();
            let mut runs: Vec<TextRun> = Vec::new();
            let mut at = 0;
            for ch in text {
                let mut style = TextRun::default();
                for r in b["inlineStyleRanges"].as_array().into_iter().flatten() {
                    let from = r["offset"].as_u64().unwrap_or(0) as usize;
                    let len = r["length"].as_u64().unwrap_or(0) as usize;
                    if !(from..from + len).contains(&at) {
                        continue;
                    }
                    match r["style"].as_str().unwrap_or("") {
                        "BOLD" => style.bold = true,
                        "ITALIC" => style.italic = true,
                        "SUBSCRIPT" => style.subscript = true,
                        "SUPERSCRIPT" => style.superscript = true,
                        other => {
                            if let Some(px) = other.strip_prefix("CUSTOM_FONT_SIZE_") {
                                style.size = px.trim_end_matches("px").parse().ok();
                            }
                        }
                    }
                }
                at += ch.len_utf16();
                match runs.last_mut() {
                    Some(last) if TextRun { text: String::new(), ..last.clone() } == style => {
                        last.text.push(ch);
                    }
                    _ => runs.push(TextRun { text: ch.into(), ..style }),
                }
            }
            Paragraph { runs, ..Paragraph::default() }
        })
        .collect()
}

// ---- writing ----

/// An object that leaves out absent values, as upstream does.
#[derive(Default)]
struct Obj(Map<String, Value>);

impl Obj {
    fn set(&mut self, key: &str, value: impl Into<Value>) -> &mut Obj {
        self.0.insert(key.into(), value.into());
        self
    }
    fn opt<T: Into<Value>>(&mut self, key: &str, value: Option<T>) -> &mut Obj {
        if let Some(v) = value {
            self.set(key, v);
        }
        self
    }
    fn unless<T: Into<Value> + PartialEq>(&mut self, key: &str, value: T, default: T) -> &mut Obj {
        if value != default {
            self.set(key, value);
        }
        self
    }
}

fn xy(p: Vec2) -> Value {
    json!({"x": p.x, "y": 0.0 - p.y, "z": 0})
}
fn location(p: Vec2, z: f64) -> Value {
    json!([p.x, 0.0 - p.y, z])
}

/// Atoms in the order [`write`] puts them, which is how Indigo counts them.
pub fn atom_order(s: &Struct) -> Vec<Id> {
    let of = |n: u32| s.atoms.iter().filter(move |(_, a)| a.rgroup == Some(n)).map(|(id, _)| id);
    s.rgroups.keys().flat_map(|n| of(*n)).chain(molecules(s).into_iter().flatten()).collect()
}

pub fn write(s: &Struct) -> String {
    let taken: BTreeSet<&str> = s.unknown.defs.iter().map(|d| d.0.as_str()).collect();
    let mut nodes: Vec<Value> = Vec::new();
    let mut defs: Vec<(String, Value)> = Vec::new();
    let mut places: BTreeMap<Id, (String, usize)> = BTreeMap::new();
    let mut add = |key: String, value: Value, atoms: &BTreeSet<Id>| {
        for (i, a) in atoms.iter().enumerate() {
            places.insert(*a, (key.clone(), i));
        }
        nodes.push(json!({"$ref": key}));
        defs.push((key, value));
    };

    for (number, group) in &s.rgroups {
        let atoms: BTreeSet<Id> =
            s.atoms.iter().filter(|(_, a)| a.rgroup == Some(*number)).map(|(id, _)| id).collect();
        let mut logic = Obj::default();
        logic.set("number", *number).unless("range", group.range.as_str(), "");
        logic.unless("resth", group.resth, false).unless("ifthen", group.if_then, 0);
        let mut body = Obj::default();
        body.set("rlogic", logic.0);
        molecule(s, &atoms, &mut body);
        body.set("type", "rgroup");
        add(format!("rg{number}"), Value::Object(body.0), &atoms);
    }
    let mut number = 0;
    for atoms in molecules(s) {
        let mut key = format!("mol{number}");
        while taken.contains(key.as_str()) {
            number += 1;
            key = format!("mol{number}");
        }
        number += 1;
        let mut body = Obj::default();
        body.set("type", "molecule");
        molecule(s, &atoms, &mut body);
        add(key, Value::Object(body.0), &atoms);
    }
    for a in s.arrows.values() {
        let mut d = Obj::default();
        d.set("mode", a.mode.as_str()).set("pos", a.pos.map(xy).to_vec()).opt("height", a.height);
        nodes.push(json!({"type": "arrow", "data": d.0}));
    }
    for p in s.pluses.values() {
        nodes.push(json!({"type": "plus", "location": location(*p, 0.0), "prop": {}}));
    }
    for o in s.shapes.values() {
        let data = json!({"mode": o.mode.as_str(), "pos": o.pos.map(xy)});
        nodes.push(json!({"type": "simpleObject", "data": data}));
    }
    nodes.extend(s.texts.values().map(text));
    for i in s.images.values() {
        let mut b = xy(i.rect.min);
        b["width"] = i.rect.width().into();
        b["height"] = i.rect.height().into();
        nodes.push(json!({"type": "image", "format": i.format, "boundingBox": b, "data": i.data}));
    }
    for m in s.multitail_arrows.values() {
        let tails: Vec<Value> = m.tails.iter().map(|t| xy(*t)).collect();
        nodes.push(json!({"type": "multi-tailed-arrow", "data": {
            "head": {"position": xy(m.head)},
            "spine": {"pos": m.spine.map(xy)},
            "tails": {"pos": tails},
            "zOrder": 0,
        }}));
    }
    let mut keys: BTreeMap<Id, String> = BTreeMap::new();
    let mut number = 0;
    for (id, m) in s.monomers.iter() {
        while taken.contains(format!("monomer{number}").as_str()) {
            number += 1;
        }
        let key = format!("monomer{number}");
        let mut value = m.value.clone();
        value.insert("id".into(), number.to_string().into());
        value.insert("templateId".into(), m.template.as_str().into());
        value.insert("alias".into(), m.alias.as_str().into());
        value.insert("position".into(), xy(m.pos));
        number += 1;
        nodes.push(json!({"$ref": key}));
        defs.push((key.clone(), Value::Object(value)));
        keys.insert(id, key);
    }
    nodes.extend(s.unknown.nodes.iter().cloned());

    let mut root = Obj::default();
    root.set("nodes", nodes);
    let haptic = haptic_connections(s, &places, &mut defs);
    if !s.unknown.connections.is_empty() || !s.links.is_empty() || !haptic.is_empty() {
        let own = s.unknown.connections.iter();
        let mut list: Vec<Value> = own.filter_map(|c| connection(c, &places)).collect();
        list.extend(haptic);
        for l in s.links.values() {
            let atoms = l.ends.each_ref().map(|e| match e {
                LinkEnd::Monomer(..) => Vec::new(),
                LinkEnd::Atoms(a) => a.clone(),
            });
            let mut value = l.value.clone();
            for (key, end) in ["endpoint1", "endpoint2"].iter().zip(&l.ends) {
                let LinkEnd::Monomer(id, point) = end else { continue };
                value[key]["monomerId"] = keys.get(id).map_or("", String::as_str).into();
                if !point.is_empty() {
                    value[key]["attachmentPointId"] = point.as_str().into();
                }
            }
            list.extend(connection(&Connection { value, ends: atoms }, &places));
        }
        root.set("connections", list);
    }
    if !s.unknown.templates.is_empty() {
        root.set("templates", s.unknown.templates.clone());
    }
    for (k, v) in &s.unknown.root {
        root.set(k, v.clone());
    }

    let mut out = Obj::default();
    out.set("ket_version", "2.0.0");
    if !s.name.is_empty() {
        out.set("header", json!({"moleculeName": s.name}));
    }
    out.set("root", root.0);
    for (k, v) in defs.into_iter().chain(s.unknown.defs.iter().cloned()) {
        out.set(&k, v);
    }
    serde_json::to_string_pretty(&out.0).expect("KET is plain JSON")
}

/// A connection with its atom ends pointing at where those atoms are now, or
/// nothing if one of them was deleted.
fn connection(c: &Connection, places: &BTreeMap<Id, (String, usize)>) -> Option<Value> {
    let mut v = c.value.clone();
    for (key, atoms) in ["endpoint1", "endpoint2"].iter().zip(&c.ends) {
        if v.get(key).is_none_or(|e| e.get("moleculeId").is_none()) {
            continue;
        }
        let (molecule, index) = places.get(atoms.first()?)?;
        v[key]["moleculeId"] = molecule.as_str().into();
        v[key]["atomId"] = index.to_string().into();
    }
    Some(v)
}

/// Write the attachment groups into their molecules, and give the haptic bonds.
fn haptic_connections(
    s: &Struct,
    places: &BTreeMap<Id, (String, usize)>,
    defs: &mut [(String, Value)],
) -> Vec<Value> {
    let mut groups: BTreeMap<Id, (String, String)> = BTreeMap::new();
    for (id, g) in s.attachment_groups.iter() {
        let Some((molecule, _)) = g.atoms.first().and_then(|a| places.get(a)) else { continue };
        let part = |a: &Id| places.get(a).filter(|p| p.0 == *molecule).map(|p| p.1);
        let Some(atoms) = g.atoms.iter().map(part).collect::<Option<Vec<usize>>>() else {
            continue;
        };
        let Some((_, body)) = defs.iter_mut().find(|d| d.0 == *molecule) else { continue };
        if let Some(name) = attachment_group(body, &atoms) {
            groups.insert(id, (molecule.clone(), name));
        }
    }
    let end = |e: HapticEnd| {
        Some(match e {
            HapticEnd::Atom(a) => {
                let (molecule, index) = places.get(&a)?;
                json!({"moleculeId": molecule, "atomId": index.to_string()})
            }
            HapticEnd::Group(g) => {
                let (molecule, name) = groups.get(&g)?;
                json!({"moleculeId": molecule, "attachmentGroupId": name})
            }
        })
    };
    let metal = |e: HapticEnd| match e {
        HapticEnd::Atom(a) => s.atoms.get(a).is_some_and(|a| is_center(&a.label)),
        HapticEnd::Group(_) => false,
    };
    let write = |h: &Haptic| {
        // The center comes first: the atom, or the metal of two atoms.
        let turned = match h.ends {
            [HapticEnd::Group(_), HapticEnd::Atom(_)] => true,
            [HapticEnd::Atom(_), HapticEnd::Atom(_)] => !metal(h.ends[0]) && metal(h.ends[1]),
            _ => false,
        };
        let [a, b] = if turned { [h.ends[1], h.ends[0]] } else { h.ends };
        Some(json!({"type": "haptic", "endpoint1": end(a)?, "endpoint2": end(b)?}))
    };
    s.haptics.values().filter_map(write).collect()
}

/// Id of the attachment group of these atoms, which is added if it is new.
fn attachment_group(molecule: &mut Value, atoms: &[usize]) -> Option<String> {
    let all = molecule.as_object_mut()?.entry("attachmentGroups").or_insert_with(|| json!([]));
    let all = all.as_array_mut()?;
    if let Some(g) = all.iter().find(|g| g["atoms"] == json!(atoms)) {
        return Some(g["id"].as_str()?.into());
    }
    let id = all.len().to_string();
    all.push(json!({"id": id, "atoms": atoms}));
    Some(id)
}

/// Atom sets to write as one molecule each: fragments, joined where an S-group
/// spans more than one.
fn molecules(s: &Struct) -> Vec<BTreeSet<Id>> {
    let mut sets: Vec<BTreeSet<Id>> = Vec::new();
    for part in s.components() {
        if part.iter().all(|a| s.atoms.get(*a).is_some_and(|a| a.rgroup.is_none())) {
            sets.push(part);
        }
    }
    for g in s.sgroups.values() {
        let mut touched =
            sets.iter().enumerate().filter(|(_, p)| g.atoms.iter().any(|a| p.contains(a)));
        let Some(first) = touched.next().map(|(i, _)| i) else {
            continue;
        };
        let others: Vec<usize> = touched.map(|(i, _)| i).collect();
        for i in others.into_iter().rev() {
            let part = sets.remove(i);
            sets[first].extend(part);
        }
    }
    sets
}

fn molecule(s: &Struct, atoms: &BTreeSet<Id>, body: &mut Obj) {
    let index: BTreeMap<Id, usize> = atoms.iter().enumerate().map(|(i, a)| (*a, i)).collect();
    body.set(
        "atoms",
        atoms.iter().filter_map(|a| s.atoms.get(*a)).map(write_atom).collect::<Vec<_>>(),
    );
    let mut bond_index: Vec<(&Bond, usize)> = Vec::new();
    let mut bonds: Vec<Value> = Vec::new();
    for b in s.bonds.values() {
        let (Some(begin), Some(end)) = (index.get(&b.begin), index.get(&b.end)) else {
            continue;
        };
        bond_index.push((b, bonds.len()));
        let mut o = Obj::default();
        if let Some(q) = &b.custom_query {
            o.set("atoms", vec![*begin, *end]).set("customQuery", q.as_str());
        } else {
            o.set("type", b.kind.number()).set("atoms", vec![*begin, *end]);
            o.unless("stereo", b.stereo.number(), 0).unless("topology", b.topology.number(), 0);
            o.unless("center", b.reacting_center, 0).opt("cip", b.cip.as_deref());
        }
        bonds.push(o.0.into());
    }
    if !bonds.is_empty() {
        body.set("bonds", bonds);
    }
    let mut groups: Vec<Value> = Vec::new();
    for (id, g) in s.sgroups.iter() {
        let at = |a: &Id| index.get(a).copied();
        let list: Vec<usize> = g.atoms.iter().filter_map(at).collect();
        if list.len() != g.atoms.len() || list.is_empty() {
            continue;
        }
        let mut o = Obj::default();
        o.set("type", g.kind.as_str()).set("atoms", list);
        let connectivity = || match g.connectivity.as_str() {
            "" => "HT".to_owned(),
            c => c.to_uppercase(),
        };
        match g.kind {
            SGroupKind::Multiple => {
                o.set("mul", g.mul.unwrap_or(1));
            }
            SGroupKind::Sru => {
                let subscript = if g.subscript.is_empty() { "n" } else { &g.subscript };
                o.set("subscript", subscript).set("connectivity", connectivity());
            }
            SGroupKind::Copolymer => {
                o.opt("subtype", g.subtype.as_ref().map(|t| t.to_uppercase()));
                o.set("connectivity", connectivity());
            }
            SGroupKind::Superatom => {
                o.set("name", g.name.as_str()).opt("expanded", g.expanded).set("id", id);
                o.opt("class", g.class.as_deref());
                let points: Vec<Value> = g
                    .attachment_points
                    .iter()
                    .filter_map(|p| {
                        let mut o = Obj::default();
                        o.set("attachmentAtom", at(&p.atom)?);
                        o.opt("leavingAtom", p.leaving.as_ref().and_then(at));
                        o.opt("attachmentId", p.id.as_deref());
                        Some(o.0.into())
                    })
                    .collect();
                if !points.is_empty() {
                    o.set("attachmentPoints", points);
                }
            }
            SGroupKind::Data => {
                o.opt("placement", g.absolute.filter(|a| !a))
                    .opt("display", g.attached.filter(|a| *a));
                o.opt("context", g.context.as_deref());
                o.set("fieldName", g.field_name.as_str()).set("fieldData", g.field_value.as_str());
                let inside: Vec<usize> = bond_index
                    .iter()
                    .filter(|(b, _)| g.atoms.contains(&b.begin) && g.atoms.contains(&b.end))
                    .map(|(_, i)| *i)
                    .collect();
                if !inside.is_empty() {
                    o.set("bonds", inside);
                }
            }
            _ => {}
        }
        if let Some(shape) = g.brackets.filter(|_| g.has_brackets()) {
            // As Indigo writes it from 1.52 on, which leaves square ones out.
            let one = json!({ "type": shape.name() });
            o.set("brackets", json!({ "opening": one, "closing": one }));
        }
        groups.push(o.0.into());
    }
    if !groups.is_empty() {
        body.set("sgroups", groups);
    }
    if let Some(n) = s.notes.iter().find(|n| atoms.contains(&n.atom)) {
        body.opt("stereoFlagPosition", n.stereo_flag_position.clone());
        body.opt("properties", n.properties.clone());
    }
}

fn write_atom(a: &Atom) -> Value {
    let mut o = Obj::default();
    if a.label == "R#" {
        o.set("type", "rg-label").set("location", location(a.pos, a.z));
        o.unless("attachmentPoints", a.attachment_points, 0);
        let refs: Vec<String> =
            rgroup_numbers(a.rglabel.unwrap_or(0)).iter().map(|n| format!("rg-{n}")).collect();
        if !refs.is_empty() {
            o.set("$refs", refs);
        }
        return o.0.into();
    }
    match &a.atom_list {
        Some(l) => {
            o.set("type", "atom-list")
                .set("elements", l.labels())
                .unless("notList", l.not_list, false);
        }
        None => {
            o.set("label", a.label.as_str()).unless("mapping", a.aam, 0);
        }
    }
    o.opt("alias", a.alias.as_deref()).set("location", location(a.pos, a.z));
    o.unless("charge", a.charge, 0).unless("explicitValence", a.explicit_valence, -1);
    o.opt("isotope", a.isotope).unless("radical", a.radical.number(), 0);
    o.unless("attachmentPoints", a.attachment_points, 0).opt("cip", a.cip.as_deref());
    o.opt("stereoLabel", a.stereo_label.as_deref()).unless("stereoParity", a.stereo_parity, 0);
    o.unless("ringBondCount", a.ring_bond_count, 0);
    o.unless("substitutionCount", a.substitution_count, 0);
    o.unless("unsaturatedAtom", a.unsaturated, false).unless("hCount", a.h_count, 0);
    if !a.query.is_empty() {
        let q = &a.query;
        let mut p = Obj::default();
        p.opt("aromaticity", q.aromaticity.as_deref()).opt("ringMembership", q.ring_membership);
        p.opt("ringSize", q.ring_size).opt("connectivity", q.connectivity);
        p.opt("chirality", q.chirality.as_deref()).opt("customQuery", q.custom_query.as_deref());
        o.set("queryProperties", p.0);
    }
    o.unless("invRet", a.inv_ret.number(), 0).unless("exactChangeFlag", a.exact_change, false);
    o.opt("implicitHCount", a.implicit_h_count);
    o.0.into()
}

fn text(t: &Text) -> Value {
    let paragraphs: Vec<Value> = t
        .paragraphs
        .iter()
        .map(|p| {
            let parts: Vec<Value> = p
                .runs
                .iter()
                .map(|r| {
                    let mut o = Obj::default();
                    o.set("text", r.text.as_str()).unless("bold", r.bold, false);
                    o.unless("italic", r.italic, false).unless("superscript", r.superscript, false);
                    o.unless("subscript", r.subscript, false);
                    let mut font = Obj::default();
                    font.opt("family", r.family.as_deref()).opt("size", r.size);
                    if !font.0.is_empty() {
                        o.set("font", font.0);
                    }
                    o.opt("color", r.color.as_deref());
                    o.0.into()
                })
                .collect();
            let mut o = Obj::default();
            o.set("parts", parts)
                .opt("alignment", p.alignment.as_deref())
                .opt("indent", p.indent.clone());
            o.0.into()
        })
        .collect();
    let mut b = xy(t.pos);
    b["width"] = t.size.x.into();
    b["height"] = t.size.y.into();
    json!({"type": "text", "boundingBox": b, "paragraphs": paragraphs})
}
