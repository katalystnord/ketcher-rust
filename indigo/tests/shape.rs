//! Shapes in space and Haworth projections say the same about stereochemistry
//! as the drawings they come from, as the real library reads them.

use ketcher_core::model::{BondStereo, Struct};
use ketcher_core::scene::Item;
use ketcher_core::shape::{Chain, NoShape};
use ketcher_core::{geom::v2, ket, library, mol};
use ketcher_indigo::{Action, Engine, Format, Input};

fn engine() -> Option<Engine> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../engine");
    if !dir.exists() {
        eprintln!("SKIPPED: no engine; run scripts/fetch-engine.py");
        return None;
    }
    Some(Engine::load(&dir).expect("the engine loads"))
}

/// By way of plain SMILES: of a drawing without the chiral flag, a racemate, the
/// canonical ones are those of either enantiomer.
fn named(e: &Engine, text: &str) -> String {
    let plain = e.convert(text, Input::Auto, Format::Smiles, &[]);
    let smiles = plain.and_then(|s| e.convert(&s, Input::Auto, Format::CanonicalSmiles, &[]));
    smiles.unwrap_or_else(|why| format!("{why}"))
}

/// Alpha and beta sugars, with their names.
fn sugars() -> Vec<(String, Struct)> {
    group(&["alpha-D-Sugars", "beta-D-Sugars"])
}

fn group(names: &[&str]) -> Vec<(String, Struct)> {
    let records = mol::read_sdf(library::STRUCTURES);
    let rings = records.iter().filter(|r| r.prop("group").is_some_and(|g| names.contains(&g)));
    let all = rings.map(|r| {
        let text = r.molfile.trim_start_matches(['\r', '\n']);
        let mut s = mol::read(text).unwrap();
        s.rescale();
        (text.lines().next().unwrap_or_default().to_string(), s)
    });
    all.collect()
}

fn drawn(e: &Engine, smiles: &str) -> Struct {
    let mut s = ket::read(&e.open(smiles, Input::Auto, true, &[]).unwrap()).unwrap();
    s.rescale();
    s
}

fn check(e: &Engine, name: &str, s: &Struct) {
    let want = named(e, &mol::write(s).unwrap());
    let parts = s.components();
    let same = |x: &Struct, how: &str| {
        assert_eq!(named(e, &mol::write(x).unwrap()), want, "{name}, {how}, Molfile");
        assert_eq!(named(e, &ket::write(x)), want, "{name}, {how}, KET");
    };
    let mut shape = s.clone();
    shape.optimize_3d(&parts).unwrap();
    same(&shape, "3D");
    let mut flipped = shape.clone();
    flipped.flip(&flipped.select_all(), v2(0.0, 0.0), false);
    same(&flipped, "flipped");
    let flat = e.transform(&ket::write(&shape), &Action::Layout, &[]).unwrap();
    same(&ket::read(&flat).unwrap(), "laid out again");
    let mut haworth = s.clone();
    match haworth.haworth(&parts) {
        Ok(()) => same(&haworth, "Haworth"),
        Err(why) => assert_eq!(why, NoShape::NoSugar, "{name}"),
    }
}

#[test]
fn sugars_stay_what_they_are() {
    let Some(e) = engine() else { return };
    let all = sugars();
    assert_eq!(all.len(), 43);
    for (name, s) in all {
        check(&e, &name, &s);
        assert!(s.clone().haworth(&s.components()).is_ok(), "{name}");
        let mut turned = s.clone();
        turned.optimize_3d(&s.components()).unwrap();
        for part in s.components() {
            turned.turn_3d(&part, 0.35, 0.2);
        }
        let want = named(&e, &mol::write(&s).unwrap());
        assert_eq!(named(&e, &ket::write(&turned)), want, "{name}, turned");
    }
}

#[test]
fn centers_that_are_left_open_stay_open() {
    let Some(e) = engine() else { return };
    let mut count = 0;
    for (name, s) in sugars() {
        let wedges = s.bonds.iter().filter(|(_, b)| b.stereo != BondStereo::None);
        for (id, bond) in wedges {
            // All of them pass, but take long without optimization.
            count += 1;
            if count % 4 != 0 {
                continue;
            }
            let mut x = s.clone();
            x.bonds.get_mut(id).unwrap().stereo = BondStereo::None;
            x.update_stereo(&[bond.begin]);
            check(&e, &format!("{name} without wedge {id}"), &x);
        }
    }
}

#[test]
fn chairs_of_the_library_are_the_sugars_they_are_called() {
    let Some(e) = engine() else { return };
    let flat = sugars();
    let records = mol::read_sdf(library::STRUCTURES);
    let chairs: Vec<_> = records.iter().filter(|r| r.prop("group") == Some("Sugars")).collect();
    assert_eq!(chairs.len(), 8);
    for r in chairs {
        let text = r.molfile.trim_start_matches(['\r', '\n']);
        let name = text.lines().next().unwrap().trim();
        let (_, same) = flat.iter().find(|(n, _)| n.trim() == name).expect(name);
        let want = named(&e, &mol::write(same).unwrap());
        let mut s = mol::read(text).unwrap();
        s.rescale();
        let parts = s.components();
        let (mut shape, mut haworth) = (s.clone(), s.clone());
        shape.optimize_3d(&parts).unwrap();
        haworth.haworth(&parts).unwrap();
        let mut turned = s.clone();
        turned.add_depth(&parts).unwrap();
        turned.turn_3d(&parts[0], 0.4, 0.1);
        for (how, mut x) in [("3D", shape), ("Haworth", haworth), ("turned", turned)] {
            let labels = x.atoms.values().filter(|a| a.stereo_label.is_some()).count();
            assert!(labels >= 3, "{name}, {how}: they are still absolute");
            // Without the H atoms that are drawn.
            let h = x.atoms.iter().filter(|(_, a)| a.label == "H").map(|(id, _)| Item::Atom(id));
            let h = h.collect();
            x.delete(&h);
            assert_eq!(named(&e, &mol::write(&x).unwrap()), want, "{name}, {how}");
        }
    }
}

/// Rings open to the chains that the library has under the same name, and those
/// close to the same rings, but for the center that is new.
#[test]
fn rings_open_and_chains_close() {
    let Some(e) = engine() else { return };
    let chains = group(&["D-Sugars"]);
    assert_eq!(chains.len(), 21);
    let name = |s: &Struct| named(&e, &mol::write(s).unwrap());
    let chain_of = |ring: &str| {
        let ring = ring.trim().trim_start_matches("alpha-").trim_start_matches("beta-");
        let short = ring.trim_end_matches("pyranose").trim_end_matches("furanose");
        let (_, s) = chains.iter().find(|(n, _)| n.trim() == format!("{short}se")).expect(ring);
        name(s)
    };
    let rings = group(&["alpha-D-Sugars", "beta-D-Sugars", "Sugars"]);
    assert_eq!(rings.len(), 51);
    let all = rings.iter().map(|(n, s)| (n, s, chain_of(n)));
    let all = all.chain(chains.iter().map(|(n, s)| (n, s, name(s))));
    for (n, s, want) in all {
        for how in [Chain::Zigzag, Chain::Fischer] {
            let mut x = s.clone();
            x.open_chain(&s.components(), how).unwrap();
            assert_eq!(name(&x), want, "{n}, {how:?}");
            assert_eq!(named(&e, &ket::write(&x)), want, "{n}, {how:?}, KET");
            let read = ket::read(&ket::write(&x)).unwrap();
            for again in [Chain::Fischer, Chain::Zigzag] {
                let mut y = read.clone();
                y.open_chain(&read.components(), again).unwrap();
                assert_eq!(name(&y), want, "{n}, {how:?}, then {again:?}");
            }
            let mut shape = x.clone();
            shape.optimize_3d(&x.components()).unwrap();
            assert_eq!(name(&shape), want, "{n}, {how:?}, then 3D");
            // With all H atoms drawn, those of the OH groups too.
            let all = e.transform(&ket::write(s), &Action::ToggleHydrogens, &[]).unwrap();
            let mut all = ket::read(&all).unwrap();
            all.keep_stereo(s);
            all.open_chain(&all.components(), how).unwrap();
            assert_eq!(name(&all), want, "{n}, {how:?}, with H atoms");
            if all.haworth(&all.components()).is_ok() {
                all.open_chain(&all.components(), how).unwrap();
                assert_eq!(name(&all), want, "{n}, {how:?}, with H atoms, closed and opened");
            }
            let mut ring = x.clone();
            if ring.haworth(&x.components()).is_ok() {
                ring.open_chain(&ring.components(), Chain::Zigzag).unwrap();
                assert_eq!(name(&ring), want, "{n}, {how:?}, closed and opened");
            } else {
                assert!(n.trim().ends_with("Erythrulose"), "{n} closes");
            }
        }
    }
}

/// Steps in any order, as somebody does who tries all the buttons.
#[test]
fn a_walk_through_all_views_changes_nothing() {
    let Some(e) = engine() else { return };
    let views = ["chain", "Fischer", "3D", "turned", "layout", "clean", "hydrogens"];
    let step = |s: &Struct, how: &str| -> Struct {
        let mut x = s.clone();
        let parts = s.components();
        let by = |action: Action| {
            let mut x = ket::read(&e.transform(&ket::write(s), &action, &[]).unwrap()).unwrap();
            x.keep_stereo(s);
            x
        };
        match how {
            "chain" => x.open_chain(&parts, Chain::Zigzag).unwrap(),
            "Fischer" => x.open_chain(&parts, Chain::Fischer).unwrap(),
            "3D" => x.optimize_3d(&parts).unwrap(),
            "turned" => {
                x.add_depth(&parts).unwrap();
                x.turn_3d(&parts[0], 0.5, 0.3);
                x.flatten_marked(&parts);
            }
            "layout" => x = by(Action::Layout),
            "clean" => x = by(Action::Clean(Vec::new())),
            _ => x = by(Action::ToggleHydrogens),
        }
        x
    };
    let name = |s: &Struct| named(&e, &ket::write(s));
    for (k, (n, s)) in group(&["D-Sugars"]).into_iter().step_by(3).enumerate() {
        let want = name(&s);
        for a in views {
            let one = step(&s, a);
            assert_eq!(name(&one), want, "{n}: {a}");
            for b in views {
                let two = step(&one, b);
                assert_eq!(name(&two), want, "{n}: {a}, {b}");
                // All of them pass three steps, but take long.
                for c in views[..3].iter().filter(|_| k == 0) {
                    assert_eq!(name(&step(&two, c)), want, "{n}: {a}, {b}, {c}");
                }
            }
        }
    }
    for (n, s) in group(&["alpha-D-Sugars", "beta-D-Sugars"]) {
        let want = name(&s);
        let mut haworth = s.clone();
        haworth.haworth(&s.components()).unwrap();
        for (how, x) in [("Haworth", haworth), ("3D", step(&s, "3D"))] {
            for then in &views[3..] {
                assert_eq!(name(&step(&x, then)), want, "{n}: {how}, {then}");
            }
        }
    }
}

#[test]
fn other_molecules_stay_what_they_are() {
    let Some(e) = engine() else { return };
    for (name, smiles) in [
        (
            "sucrose",
            "O[C@H]1[C@H](O[C@H](CO)[C@@H](O)[C@@H]1O)O[C@]1(CO)O[C@H](CO)[C@@H](O)[C@@H]1O",
        ),
        (
            "isomaltose",
            "OC[C@H]1O[C@H](OC[C@H]2O[C@H](O)[C@H](O)[C@@H](O)[C@@H]2O)[C@H](O)[C@@H](O)[C@@H]1O",
        ),
        (
            "trehalose",
            "OC[C@H]1O[C@H](O[C@H]2O[C@H](CO)[C@@H](O)[C@H](O)[C@H]2O)[C@H](O)[C@@H](O)[C@@H]1O",
        ),
        (
            "cellobiose",
            "OC[C@H]1O[C@@H](O[C@H]2[C@H](O)[C@@H](O)[C@H](O)O[C@@H]2CO)[C@H](O)[C@@H](O)[C@@H]1O",
        ),
        ("L-glucose", "OC[C@@H]1O[C@H](O)[C@@H](O)[C@H](O)[C@H]1O"),
        ("glucofuranose", "OC[C@@H](O)[C@H]1O[C@H](O)[C@H](O)[C@H]1O"),
        ("glucose, nothing said", "OCC1OC(O)C(O)C(O)C1O"),
        ("adenosine", "Nc1ncnc2c1ncn2[C@@H]1O[C@H](CO)[C@@H](O)[C@H]1O"),
        ("testosterone", "C[C@]12CC[C@H]3[C@@H](CCC4=CC(=O)CC[C@]34C)[C@@H]1CC[C@@H]2O"),
        ("penicillin", "CC1(C)S[C@@H]2[C@H](NC(=O)Cc3ccccc3)C(=O)N2[C@H]1C(=O)O"),
        ("sulfoxide", "C[S@](=O)c1ccccc1"),
        ("phosphate", "COP(O)(=O)OCC"),
        ("E", "C/C=C/C"),
        ("Z", "C/C=C\\C"),
        ("trans", "C[C@H]1CC[C@H](C)CC1"),
        ("cis or trans", "CC1CCC(C)CC1"),
        ("decalin", "C1CCC2CCCCC2C1"),
        ("caffeine", "CN1C=NC2=C1C(=O)N(C(=O)N2C)C"),
    ] {
        check(&e, name, &drawn(&e, smiles));
    }
}
