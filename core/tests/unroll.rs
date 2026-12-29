//! Writing out repeating units, and turning molecules by one of their bonds.

use std::collections::BTreeSet;

use ketcher_core::geom::{Vec2, v2};
use ketcher_core::model::*;
use ketcher_core::unroll::{MOST, RING, UNKNOWN, UNLIKE, WEDGES};
use ketcher_core::{ket, repeat::NO_UNIT};

/// A zigzag with these labels.
fn chain(labels: &[&str]) -> Struct {
    let mut s = Struct::default();
    for (i, label) in labels.iter().enumerate() {
        let i = i as u32;
        s.atoms.add(Atom::new(label, v2(f64::from(i) * 0.866, f64::from(i % 2) * 0.5)));
        if i > 0 {
            s.bonds.add(Bond::new(i - 1, i, BondKind::Single, BondStereo::None));
        }
    }
    s
}
fn unit(s: &mut Struct, atoms: &[Id]) -> Id {
    s.add_unit(&BTreeSet::from_iter(atoms.iter().copied()), Brackets::Round);
    s.sgroups.ids().last().unwrap()
}
/// The labels from the first atom on, along a chain without branches.
fn read(s: &Struct) -> String {
    let (mut at, mut from, mut out) = (0, None, String::new());
    loop {
        out += &s.atoms.get(at).unwrap().label;
        let mut near = s.bonds_of(at).into_iter().map(|b| s.bonds.get(b).unwrap().other(at));
        let Some(next) = near.find(|n| Some(*n) != from) else { return out };
        (from, at) = (Some(at), next);
    }
}
/// Every bond as long as it was, no two atoms on each other, and in a line.
fn is_neat(s: &Struct) {
    for b in s.bonds.values() {
        let d = s.pos(b.begin).dist(s.pos(b.end));
        assert!((d - 1.0).abs() < 1e-3, "a bond of {d}");
    }
    let all: Vec<Vec2> = s.atoms.values().map(|a| a.pos).collect();
    for (i, a) in all.iter().enumerate() {
        assert!(all[..i].iter().all(|b| a.dist(*b) > 0.9));
    }
    let r = s.bounds().unwrap();
    assert!(r.height() < 0.51, "it goes straight on, and is {} high", r.height());
}

#[test]
fn units_follow_each_other_head_to_tail() {
    let mut s = chain(&["F", "C", "O", "Cl"]);
    let g = unit(&mut s, &[1, 2]);
    s.unroll(g, 4).unwrap();
    assert_eq!(read(&s), "FCOCOCOCOCl");
    assert!(s.sgroups.is_empty());
    is_neat(&s);
}

#[test]
fn an_odd_unit_keeps_the_zigzag() {
    for (labels, inside, n, wanted) in [
        (&["F", "C", "Cl"][..], &[1][..], 5, "FCCCCCCl"),
        (&["F", "C", "C", "O", "Cl"], &[1, 2, 3], 3, "FCCOCCOCCOCl"),
        (&["F", "C", "C", "O", "Cl"], &[1, 2, 3], 2, "FCCOCCOCl"),
    ] {
        let mut s = chain(labels);
        let g = unit(&mut s, inside);
        s.unroll(g, n).unwrap();
        assert_eq!(read(&s), wanted);
        is_neat(&s);
    }
}

#[test]
fn units_can_meet_head_to_head() {
    for (n, wanted) in [(2, "FCOOCCl"), (3, "FCOOCCOCl"), (4, "FCOOCCOOCCl")] {
        let mut s = chain(&["F", "C", "O", "Cl"]);
        let g = unit(&mut s, &[1, 2]);
        s.sgroups.get_mut(g).unwrap().connectivity = "hh".into();
        s.unroll(g, n).unwrap();
        assert_eq!(read(&s), wanted);
        is_neat(&s);
    }
}

#[test]
fn a_mirrored_unit_stays_the_same_molecule() {
    // One chiral carbon with a wedge; the unit has one atom in the chain.
    let mut s = chain(&["N", "C", "O"]);
    let side = s.atoms.add(Atom::new("F", v2(0.866, 1.5)));
    s.bonds.add(Bond::new(1, side, BondKind::Single, BondStereo::Up));
    let g = unit(&mut s, &[1, side]);
    s.unroll(g, 2).unwrap();
    let wedges: Vec<(BondStereo, bool)> = s
        .bonds
        .values()
        .filter(|b| b.stereo != BondStereo::None)
        .map(|b| (b.stereo, s.pos(b.end).y > s.pos(b.begin).y))
        .collect();
    // It points the other way up, and to the other side.
    assert_eq!(wedges, [(BondStereo::Up, true), (BondStereo::Down, false)]);
}

#[test]
fn other_groups_come_along() {
    let mut s = chain(&["F", "C", "O", "C", "Cl"]);
    let inner = SGroup { name: "x".into(), ..SGroup::new(SGroupKind::Superatom, vec![2]) };
    s.sgroups.add(inner);
    s.sgroups.add(SGroup::new(SGroupKind::Generic, vec![1, 2, 3]));
    s.atoms.get_mut(1).unwrap().aam = 7;
    let g = unit(&mut s, &[1, 2]);
    s.unroll(g, 3).unwrap();
    let sizes: Vec<(&str, usize)> =
        s.sgroups.values().map(|g| (g.kind.as_str(), g.atoms.len())).collect();
    assert_eq!(sizes, [("SUP", 1), ("GEN", 7), ("SUP", 1), ("SUP", 1)]);
    assert_eq!(s.atoms.values().filter(|a| a.aam == 7).count(), 1);
    ket::read(&ket::write(&s)).unwrap();
}

#[test]
fn some_cannot_be_written_out() {
    let mut ring = chain(&["C", "C", "C", "C"]);
    ring.bonds.add(Bond::new(0, 3, BondKind::Single, BondStereo::None));
    let g = unit(&mut ring, &[1, 2]);
    let before = ring.clone();
    assert_eq!(ring.unroll(g, 3), Err(RING));
    assert_eq!(ring, before);

    let mut s = chain(&["C", "C", "C", "C"]);
    let g = unit(&mut s, &[1, 2]);
    s.bonds.get_mut(0).unwrap().kind = BondKind::Double;
    assert_eq!(s.unroll(g, 3), Err(UNLIKE));
    s.bonds.get_mut(0).unwrap().kind = BondKind::Single;
    s.sgroups.get_mut(g).unwrap().connectivity = "eu".into();
    assert_eq!(s.unroll(g, 3), Err(UNKNOWN));
    s.sgroups.get_mut(g).unwrap().connectivity = "ht".into();
    let mut end = s.clone();
    end.sgroups.get_mut(g).unwrap().atoms = vec![0, 1];
    assert_eq!(end.unroll(g, 3), Err(NO_UNIT));
    assert!(s.can_unroll(g) && !end.can_unroll(g));
    s.unroll(g, 1).unwrap();
    assert_eq!((s.atoms.len(), s.sgroups.len()), (4, 0));

    let mut s = chain(&["C", "C", "C", "C"]);
    let g = unit(&mut s, &[1, 2]);
    s.unroll(g, MOST).unwrap();
    assert_eq!(s.atoms.len(), 2 + 2 * MOST as usize);
}

#[test]
fn a_bond_is_set_level_or_upright() {
    let mut s = chain(&["C", "N", "O"]);
    let other = s.atoms.add(Atom::new("C", v2(9.0, 9.0)));
    let middle = s.pos(0).lerp(s.pos(1), 0.5);
    s.straighten(0, false);
    assert!((s.pos(0).y - s.pos(1).y).abs() < 1e-9 && s.pos(0).x < s.pos(1).x);
    assert!(s.pos(0).lerp(s.pos(1), 0.5).dist(middle) < 1e-9);
    assert!((s.pos(1).dist(s.pos(2)) - 1.0).abs() < 1e-3);
    s.straighten(0, true);
    assert!((s.pos(0).x - s.pos(1).x).abs() < 1e-9);
    assert_eq!(s.pos(other), v2(9.0, 9.0));
}

/// N-C(F)-O with a unit of C and F, and a wedge on one of its bonds.
fn chiral(bond: Id, ends: [Id; 2]) -> (Struct, Id) {
    let mut s = chain(&["N", "C", "O"]);
    let side = s.atoms.add(Atom::new("F", v2(0.866, 1.5)));
    s.bonds.add(Bond::new(1, side, BondKind::Single, BondStereo::None));
    let b = s.bonds.get_mut(bond).unwrap();
    (b.begin, b.end, b.stereo) = (ends[0], ends[1], BondStereo::Up);
    s.update_stereo(&[1]);
    let g = unit(&mut s, &[1, side]);
    (s, g)
}
/// On which side of the paper N, O and F go around each carbon, seen from the
/// one with the wedge: the same number for the same hand.
fn hands(s: &Struct) -> Vec<bool> {
    let mut out = Vec::new();
    for b in s.bonds.values().filter(|b| b.stereo != BondStereo::None) {
        let c = b.begin;
        // Along the chain: what comes before it, what comes after it, and F.
        let near: Vec<Id> =
            s.bonds_of(c).into_iter().map(|b| s.bonds.get(b).unwrap().other(c)).collect();
        let f = *near.iter().find(|a| s.atoms.get(**a).unwrap().label == "F").unwrap();
        let mut rest: Vec<Id> = near.into_iter().filter(|a| *a != f).collect();
        rest.sort_by(|a, b| s.pos(*a).x.total_cmp(&s.pos(*b).x));
        let [p, q, r] = [rest[0], rest[1], f].map(|a| s.pos(a) - s.pos(c));
        let is_clockwise = (q - p).x * (r - p).y - (q - p).y * (r - p).x > 0.0;
        out.push(is_clockwise == (b.stereo == BondStereo::Up));
    }
    out
}

#[test]
fn stereocenters_keep_their_hand_in_every_unit() {
    // The wedge on the bond after the unit, on the one before it, and on its own.
    for (bond, ends) in [(1, [1, 2]), (0, [1, 0]), (2, [1, 3])] {
        for n in 1..6 {
            let (mut s, g) = chiral(bond, ends);
            let before = hands(&s);
            s.unroll(g, n).unwrap();
            assert_eq!(hands(&s), vec![before[0]; n as usize], "{bond} {n}");
        }
    }
}

#[test]
fn a_wedge_from_outside_is_not_copied() {
    let mut s = chain(&["N", "C", "C", "C", "Br"]);
    let side = s.atoms.add(Atom::new("F", v2(3.0 * 0.866, 1.5)));
    s.bonds.add(Bond::new(3, side, BondKind::Single, BondStereo::None));
    let b = s.bonds.get_mut(2).unwrap();
    (b.begin, b.end, b.stereo) = (3, 2, BondStereo::Up);
    s.update_stereo(&[3]);
    let g = unit(&mut s, &[1, 2]);
    s.unroll(g, 3).unwrap();
    let wedges: Vec<Id> =
        s.bonds.values().filter(|b| b.stereo != BondStereo::None).map(|b| b.begin).collect();
    assert_eq!(wedges, [3]);
    assert_eq!(s.atoms.values().filter(|a| a.stereo_label.is_some()).count(), 1);
}

#[test]
fn two_wedges_do_not_fit_on_one_bond() {
    let (mut s, g) = chiral(1, [1, 2]);
    let b = s.bonds.get_mut(0).unwrap();
    (b.begin, b.end, b.stereo) = (1, 0, BondStereo::Down);
    let before = s.clone();
    assert_eq!(s.unroll(g, 2), Err(WEDGES));
    assert_eq!(s, before);
}

#[test]
fn other_molecules_are_left_alone() {
    let mut s = chain(&["F", "C", "O", "Cl"]);
    let other = s.atoms.add(Atom::new("C", v2(9.0, 9.0)));
    s.atoms.get_mut(other).unwrap().stereo_label = Some("abs".into());
    let g = unit(&mut s, &[1, 2]);
    s.unroll(g, 3).unwrap();
    assert!(s.atoms.get(other).unwrap().stereo_label.is_some());
}

#[test]
fn a_bond_to_a_folded_group_is_set_level_as_it_is_seen() {
    let mut s = chain(&["C", "C", "O", "O"]);
    let folded = SGroup::new(SGroupKind::Superatom, vec![1, 2, 3]);
    let g = s.sgroups.add(SGroup { name: "CO2H".into(), ..folded });
    s.straighten(0, false);
    let seen = s.contracted_pos(s.sgroups.get(g).unwrap());
    assert!((s.pos(0).y - seen.y).abs() < 1e-9);
}
