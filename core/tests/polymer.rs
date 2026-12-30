//! Weights of polymer chains, against sums done by hand.

use std::collections::BTreeSet;

use ketcher_core::geom::v2;
use ketcher_core::model::*;
use ketcher_core::polymer::{Chain, chains, ions_left_out};
use ketcher_core::topology::{Topology, ValenceMode};

/// A chain of these atoms, with a unit around some of them.
fn drawn(atoms: &[&str], units: &[(&[Id], &str)]) -> Struct {
    let mut s = Struct::default();
    for (i, label) in (0u32..).zip(atoms) {
        s.atoms.add(Atom::new(label, v2(f64::from(i), f64::from(i % 2) * 0.5)));
        if i > 0 {
            s.bonds.add(Bond::new(i - 1, i, BondKind::Single, BondStereo::None));
        }
    }
    for (unit, n) in units {
        s.add_unit(&unit.iter().copied().collect::<BTreeSet<_>>(), Brackets::Round);
        s.sgroups.values_mut().last().unwrap().subscript = (*n).into();
    }
    s
}
fn all(s: &Struct) -> Vec<Chain> {
    of(s, s.atoms.ids().collect())
}
fn of(s: &Struct, chosen: BTreeSet<Id>) -> Vec<Chain> {
    chains(s, &Topology::new(s, ValenceMode::Default), &chosen)
}

const C: f64 = 12.011;
const H: f64 = 1.00794;
const O: f64 = 15.999;

#[test]
fn a_polyether_with_its_end_groups() {
    let mut s = drawn(&["C", "O", "C", "C", "O"], &[(&[2, 3, 4], "n")]);
    // CH3-O-[CH2-CH2-O]n-H would have no second bond; end it with ethyl.
    let last = s.atoms.add(Atom::new("C", v2(5.0, 0.5)));
    s.bonds.add(Bond::new(4, last, BondKind::Single, BondStereo::None));
    let [chain] = &all(&s)[..] else { panic!() };
    assert_eq!(
        (chain.ends.formula(), chain.units[0].part.formula()),
        ("C2 H6 O".into(), "C2 H4 O".into())
    );
    assert!(!chain.is_open && !chain.is_unknown);
    let (ends, unit) = (2.0 * C + 6.0 * H + O, 2.0 * C + 4.0 * H + O);
    assert!((chain.weight(&[45.0]) - (ends + 45.0 * unit)).abs() < 1e-9);
    assert!((chain.n_for(ends + 45.0 * unit).unwrap() - 45.0).abs() < 1e-9);
    assert_eq!(chain.n_for(1.0), None);
}

#[test]
fn blocks_units_in_units_and_open_ends() {
    // *-[C C]n-[O C]m-*
    let s = drawn(&["*", "C", "C", "O", "C", "*"], &[(&[1, 2], "n"), (&[3, 4], "m")]);
    let [chain] = &all(&s)[..] else { panic!() };
    assert!(chain.is_open && chain.ends.weight == 0.0);
    let labels: Vec<&str> = chain.units.iter().map(|u| u.label.as_str()).collect();
    assert_eq!(labels, ["n", "m"]);
    let (n, m) = (2.0 * C + 4.0 * H, C + 2.0 * H + O);
    assert!((chain.weight(&[3.0, 5.0]) - (3.0 * n + 5.0 * m)).abs() < 1e-9);
    assert_eq!(chain.n_for(100.0), None);

    // C-[C-[O-C]m]n-C
    let s = drawn(&["C", "C", "O", "C", "C"], &[(&[2, 3], "m"), (&[1, 2, 3], "n")]);
    let [chain] = &all(&s)[..] else { panic!() };
    assert_eq!(chain.units[0].label, "n");
    let (ends, own) = (2.0 * C + 6.0 * H, C + 2.0 * H);
    let expected = ends + 4.0 * (own + 7.0 * m);
    assert!((chain.weight(&[4.0, 7.0]) - expected).abs() < 1e-9);
}

#[test]
fn only_polymers_and_only_known_atoms() {
    let mut s = drawn(&["C", "C", "C"], &[]);
    assert!(all(&s).is_empty());
    s.merge(&drawn(&["C", "A", "C", "C"], &[(&[1, 2], "n")]));
    let [chain] = &all(&s)[..] else { panic!() };
    assert!(chain.is_unknown);
    let mut s = drawn(&["C", "C", "C", "C"], &[(&[1, 2], "n")]);
    s.atoms.values_mut().next().unwrap().isotope = Some(13);
    assert!((all(&s)[0].ends.weight - (13.003_355 + C + 6.0 * H)).abs() < 1e-9);
}

#[test]
fn ions_in_the_brackets_and_a_part_that_is_chosen() {
    // C-[C-O(-) Na(+)]n: the sodium has no bond.
    let mut s = drawn(&["C", "C", "O"], &[(&[1, 2], "n")]);
    s.atoms.get_mut(2).unwrap().charge = -1;
    let sodium = s.atoms.add(Atom { charge: 1, ..Atom::new("Na", v2(3.0, 0.0)) });
    s.sgroups.values_mut().next().unwrap().atoms.push(sodium);
    let other = s.atoms.add(Atom::new("C", v2(9.0, 0.0)));
    let found = all(&s);
    let [chain] = &found[..] else { panic!() };
    assert_eq!(chain.units[0].part.formula(), "C H2 Na O");
    assert_eq!(of(&s, [1].into()), found);
    assert!(of(&s, [other].into()).is_empty());
}

#[test]
fn ions_that_are_not_counted_are_named() {
    let mut s = drawn(&["C", "C", "O"], &[(&[1, 2], "n")]);
    let named = |s: &Struct, chosen: BTreeSet<Id>| {
        ions_left_out(s, &Topology::new(s, ValenceMode::Default), &chosen)
    };
    let mut add =
        |label: &str, charge, x| s.atoms.add(Atom { charge, ..Atom::new(label, v2(x, 9.0)) });
    let sodium = add("Na", 1, 0.0);
    let calcium = add("Ca", 2, 3.0);
    let ammonium = add("N", 1, 6.0);
    add("Na", 1, 9.0);
    add("O", 0, 12.0);
    assert_eq!(named(&s, s.atoms.ids().collect()), ["Na+", "Ca 2+", "H4N+"]);
    assert_eq!(named(&s, [ammonium].into()), ["H4N+"]);
    assert!(named(&s, [0].into()).is_empty());
    s.sgroups.values_mut().next().unwrap().atoms.extend([sodium, calcium]);
    s.atoms.remove(ammonium);
    assert_eq!(named(&s, s.atoms.ids().collect()), ["Na+"]);
}
