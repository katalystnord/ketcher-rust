//! The editing rules, on small drawings.

use std::collections::BTreeSet;

use ketcher_core::edit::{End, History, Template};
use ketcher_core::geom::{Vec2, v2};
use ketcher_core::model::*;
use ketcher_core::scene::Item;
use ketcher_core::topology::{Topology, ValenceMode};

fn carbon(x: f64, y: f64) -> Atom {
    Atom::new("C", v2(x, y))
}
fn single() -> Bond {
    Bond::new(0, 0, BondKind::Single, BondStereo::None)
}
fn ring(name: &str) -> Template {
    let text = include_str!("../data/rings.sdf");
    let records = ketcher_core::mol::read_sdf(text);
    let at = records.iter().position(|r| r.molfile.starts_with(name)).expect("in the file");
    let mol = ketcher_core::mol::read(&records[at].molfile).expect("readable");
    let (atom, bond) = (mol.atoms.ids().next(), mol.bonds.ids().next());
    Template { name: name.into(), mol, atom, bond, ..Default::default() }
}
fn doubles(s: &Struct) -> usize {
    s.bonds.values().filter(|b| b.kind == BondKind::Double).count()
}
fn overfull(s: &Struct) -> usize {
    let t = Topology::new(s, ValenceMode::Default);
    s.atoms.ids().filter(|a| t.info(*a).bad_valence).count()
}

#[test]
fn chain_is_a_zigzag() {
    let mut s = Struct::default();
    let atoms = s.add_chain(End::New(carbon(0.0, 0.0)), Vec2::default(), 0.0, 5);
    assert_eq!((atoms.len(), s.bonds.len()), (6, 5));
    for b in s.bonds.values() {
        assert!((s.pos(b.begin).dist(s.pos(b.end)) - 1.0).abs() < 1e-9);
    }
}

#[test]
fn new_bond_continues_the_zigzag_and_triple_is_linear() {
    let mut s = Struct::default();
    let atoms = s.add_chain(End::New(carbon(0.0, 0.0)), Vec2::default(), 0.0, 3);
    let (last, before) = (atoms[3], atoms[1]);
    let (_, end) = s.new_bond_end(last, BondKind::Single);
    let next = v2(4.0 * (std::f64::consts::PI / 6.0).cos(), 0.0);
    assert!(end.dist(next) < 1e-6, "{end:?} is not {next:?}");
    let (_, end) = s.new_bond_end(last, BondKind::Triple);
    let along = s.pos(last) - s.pos(atoms[2]);
    assert!((end - s.pos(last)).angle_to(along).abs() < 1e-6);
    // Between two bonds, the new one goes into the wide gap.
    let (_, end) = s.new_bond_end(before, BondKind::Single);
    assert!(s.atoms.values().all(|a| a.pos.dist(end) > 0.9));
}

#[test]
fn bond_tool_cycles_and_wedges_turn() {
    let mut s = Struct::default();
    let (a, b, id) = s.add_bond(End::New(carbon(0.0, 0.0)), End::New(carbon(1.0, 0.0)), &single());
    for want in [BondKind::Double, BondKind::Triple, BondKind::Single] {
        s.change_bond(id, &single());
        assert_eq!(s.bonds.get(id).unwrap().kind, want);
    }
    let wedge = Bond::new(0, 0, BondKind::Single, BondStereo::Up);
    s.change_bond(id, &wedge);
    assert_eq!(s.bonds.get(id).unwrap().begin, a);
    s.change_bond(id, &wedge);
    assert_eq!(s.bonds.get(id).unwrap().begin, b);
}

#[test]
fn wedge_makes_and_unmakes_a_stereo_center() {
    let mut s = Struct::default();
    let c = s.add_atom(carbon(0.0, 0.0));
    for (label, x, y) in [("F", 1.0, 0.0), ("Cl", -0.5, 0.87), ("Br", -0.5, -0.87)] {
        s.add_bond(End::Atom(c), End::New(Atom::new(label, v2(x, y))), &single());
    }
    let first = s.bonds.ids().next().unwrap();
    s.change_bond(first, &Bond::new(0, 0, BondKind::Single, BondStereo::Up));
    assert_eq!(s.atoms.get(c).unwrap().stereo_label.as_deref(), Some("abs"));
    s.change_bond(first, &single());
    assert_eq!(s.atoms.get(c).unwrap().stereo_label, None);
}

#[test]
fn benzene_fuses_to_naphthalene_on_every_bond() {
    let t = ring("Benzene");
    let mut one = Struct::default();
    one.stamp(&t, Vec2::default(), 0.0);
    for bond in one.bonds.ids().collect::<Vec<_>>() {
        let mut s = one.clone();
        let flip = s.flips_on(&t, bond, &Topology::new(&s, ValenceMode::Default));
        s.stamp_on_bond(&t, bond, flip);
        assert_eq!((s.atoms.len(), s.bonds.len(), doubles(&s)), (10, 11, 5), "bond {bond}");
        assert_eq!(overfull(&s), 0, "bond {bond}");
    }
}

#[test]
fn ring_on_atom_shares_it_or_adds_a_bond() {
    let t = ring("Cyclohexane");
    let mut s = Struct::default();
    let chain = s.add_chain(End::New(carbon(0.0, 0.0)), Vec2::default(), 0.0, 1);
    let mut far = s.clone();
    s.stamp_on_atom(&t, chain[1], None, false);
    assert_eq!((s.atoms.len(), s.bonds.len()), (7, 7));
    far.stamp_on_atom(&t, chain[1], None, true);
    assert_eq!((far.atoms.len(), far.bonds.len()), (8, 8));
}

#[test]
fn dropping_a_ring_on_a_ring_joins_them() {
    let t = ring("Cyclohexane");
    let mut s = Struct::default();
    let first = s.stamp(&t, Vec2::default(), 0.0);
    let second: BTreeSet<Id> =
        s.stamp(&t, v2(3.0_f64.sqrt() + 0.1, 0.05), 0.0).into_iter().collect();
    let m = s.find_merge(&second);
    assert_eq!((m.bonds.len(), m.atoms.len()), (1, 0));
    s.apply_merge(&m);
    assert_eq!((s.atoms.len(), s.bonds.len()), (10, 11));
    assert!(first.iter().all(|a| s.atoms.contains(*a)));
}

#[test]
fn deleting_an_atom_takes_its_bonds_and_empty_groups() {
    let mut s = Struct::default();
    let atoms = s.add_chain(End::New(carbon(0.0, 0.0)), Vec2::default(), 0.0, 2);
    s.set_sgroup(None, SGroup { kind: "GEN".into(), atoms: vec![atoms[1]], ..Default::default() });
    s.delete(&[Item::Atom(atoms[1])].into());
    assert_eq!((s.atoms.len(), s.bonds.len(), s.sgroups.len()), (2, 0, 0));
}

#[test]
fn turns_flips_and_copies() {
    let mut s = Struct::default();
    s.stamp(&ring("Benzene"), v2(3.0, 2.0), 0.0);
    let (all, before) = (s.select_all(), s.clone());
    let c = v2(1.0, 1.0);
    s.flip(&all, c, true);
    assert_ne!(s, before);
    s.flip(&all, c, true);
    s.rotate(&all, c, 1.0);
    s.rotate(&all, c, -1.0);
    for (id, a) in before.atoms.iter() {
        assert!(a.pos.dist(s.pos(id)) < 1e-9);
    }
    let copy = s.copy(&all);
    let pasted = s.paste(&copy);
    assert_eq!((s.atoms.len(), pasted.len()), (12, 12));
}

#[test]
fn undo_and_redo() {
    let (mut s, mut h) = (Struct::default(), History::default());
    let before = s.clone();
    s.add_atom(carbon(0.0, 0.0));
    assert!(h.record(before, &mut s));
    assert!(!h.record(s.clone(), &mut s), "nothing changed");
    assert!(h.undo(&mut s) && s.atoms.is_empty());
    assert!(h.redo(&mut s) && s.atoms.len() == 1);
    assert!(!h.redo(&mut s));
}

#[test]
fn kinds_this_program_does_not_know_are_saved_as_they_were() {
    let pos = |x: f64| serde_json::json!({"x": x, "y": 0.0, "z": 0.0});
    let file = serde_json::json!({
        "root": {"nodes": [
            {"$ref": "mol0"},
            {"type": "arrow", "data": {"mode": "zigzag", "pos": [pos(3.0), pos(4.0)]}},
        ]},
        "mol0": {
            "type": "molecule",
            "atoms": [
                {"label": "C", "location": [0.0, 0.0, 0.0], "radical": 7, "invRet": 5},
                {"label": "C", "location": [1.0, 0.0, 0.0]},
            ],
            "bonds": [{"type": 14, "atoms": [0, 1], "stereo": 9, "topology": 8}],
            "sgroups": [{"type": "MIX", "atoms": [0, 1]}],
        },
    });
    let s = ketcher_core::ket::read(&file.to_string()).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&ketcher_core::ket::write(&s)).unwrap();
    assert_eq!(saved["root"]["nodes"][1]["data"]["mode"], "zigzag");
    let (before, after) = (&file["mol0"], &saved["mol0"]);
    assert_eq!(after["bonds"], before["bonds"]);
    assert_eq!(after["sgroups"], before["sgroups"]);
    for key in ["radical", "invRet"] {
        assert_eq!(after["atoms"][0][key], before["atoms"][0][key], "{key}");
    }
}

#[test]
fn highlights_are_for_looking_only_and_bonds_turn() {
    let mut s = Struct::default();
    let (_, a, b) = {
        let like = Bond::new(0, 0, BondKind::Single, BondStereo::Up);
        s.add_bond(End::New(carbon(0.0, 0.0)), End::New(carbon(1.0, 0.0)), &like)
    };
    let bond = s.bonds.ids().next().unwrap();
    let plain = ketcher_core::ket::write(&s);
    let all = s.select_all();
    s.highlight(&all, Some([1, 2, 3]));
    assert_eq!(s.highlights.len(), 3);
    assert_eq!(ketcher_core::ket::write(&s), plain);
    assert!(s.copy(&all).highlights.is_empty());
    s.highlight(&[Item::Atom(a)].into(), None);
    assert_eq!(s.highlights.len(), 2);

    let begin = s.bonds.get(bond).unwrap().begin;
    s.turn_bond(bond);
    assert_ne!(s.bonds.get(bond).unwrap().begin, begin);
    s.bonds.get_mut(bond).unwrap().stereo = BondStereo::None;
    let before = s.clone();
    s.turn_bond(bond);
    assert!(s == before && (a, b) != (b, a));
}

#[test]
fn only_a_tail_between_the_others_can_be_removed() {
    let arrow = MultitailArrow {
        head: v2(3.0, 1.0),
        spine: [v2(1.0, 0.0), v2(1.0, 2.0)],
        tails: vec![v2(0.0, 0.0), v2(0.0, 2.0), v2(0.0, 1.2)],
    };
    assert_eq!(arrow.tail_at(v2(0.5, 1.25)), Some(2));
    assert_eq!(arrow.tail_at(v2(0.5, 0.0)), None);
    assert_eq!(arrow.tail_at(v2(2.0, 1.2)), None);
}

#[test]
fn undo_shares_what_did_not_change() {
    let mut s = Struct::default();
    let a = s.atoms.add(Atom::new("C", v2(0.0, 0.0)));
    let b = s.atoms.add(Atom::new("C", v2(1.0, 0.0)));
    let mut h = History::default();
    let before = s.clone();
    // Touches every atom, and in the end changes only one.
    s.atoms.values_mut().for_each(|atom| atom.charge = 0);
    s.atoms.get_mut(b).unwrap().charge = 1;
    let now = s.clone();
    assert!(h.record(before, &mut s));
    assert_eq!(s, now, "sharing changes nothing");
    let mut old = s.clone();
    assert!(h.undo(&mut old));
    assert_eq!(old.atoms.get(b).unwrap().charge, 0);
    let is_one = |id| std::ptr::eq(s.atoms.get(id).unwrap(), old.atoms.get(id).unwrap());
    assert!(is_one(a) && !is_one(b));
}
