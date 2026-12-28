//! Making monomers out of structures.

use ketcher_core::create::{About, BASE, Draft, Nucleotide, PHOSPHATE, SUGAR};
use ketcher_core::edit::Selection;
use ketcher_core::geom::v2;
use ketcher_core::ket;
use ketcher_core::model::{Atom, Bond, BondStereo, Id, Struct};
use ketcher_core::monomers::{Class, Kinds, Library, LinkEnd};
use ketcher_core::scene::Item;

/// N, C, C, O, =O of an amino acid, then a CH3 on the alpha carbon.
fn alanine() -> (Struct, Vec<Id>) {
    let mut s = Struct::default();
    let atoms =
        [("N", 0., 0.), ("C", 1., 0.), ("C", 2., 0.), ("O", 3., 0.), ("O", 2., 1.), ("C", 1., 1.)];
    let ids: Vec<Id> =
        atoms.iter().map(|(l, x, y)| s.atoms.add(Atom::new(l, v2(*x, *y)))).collect();
    for (a, b, kind) in [(0, 1, 1), (1, 2, 1), (2, 3, 1), (2, 4, 2), (1, 5, 1)] {
        s.bonds.add(Bond::new(ids[a], ids[b], kind.into(), BondStereo::None));
    }
    (s, ids)
}
fn about(code: &str) -> About {
    let (class, analog) = (Some(Class::Peptide), "A".into());
    About { class, analog, code: code.into(), name: "Test one".into(), ..About::default() }
}

#[test]
fn an_amino_acid_becomes_a_monomer() {
    let (mut s, _) = alanine();
    let mut library = Library::get().clone();
    let mut d = Draft::new(&s, &Selection::new()).unwrap();
    let ids: Vec<Id> = d.part.atoms.ids().collect();
    assert!(d.problems(&about("Mine"), &library).iter().any(|p| p.contains("at least one")));
    d.toggle(ids[0]);
    assert_eq!((d.points.len(), d.part.atoms.len()), (1, 7), "a hydrogen leaves the nitrogen");
    d.toggle(ids[3]);
    assert_eq!((d.points[1].number, d.points[1].leaving), (2, ids[3]));
    assert_eq!(d.warning(Class::Peptide), None);
    d.renumber(0, 2);
    assert!(d.warning(Class::Peptide).is_some());
    d.renumber(0, 1);
    assert_eq!(d.problems(&about("Mine"), &library), Vec::<&str>::new());
    assert!(!d.problems(&about("A"), &library).is_empty(), "taken");
    assert!(!d.problems(&about("a b"), &library).is_empty(), "no spaces");

    let (key, template) = d.template(&about("Mine")).unwrap();
    assert_eq!(key, "monomerTemplate-Mine___Test one");
    let point = &template["attachmentPoints"][1];
    let atom =
        |i: &serde_json::Value| template["atoms"][i.as_u64().unwrap() as usize]["label"].clone();
    assert_eq!(atom(&point["attachmentAtom"]), "C");
    assert_eq!(atom(&point["leavingGroup"]["atoms"][0]), "O");
    library.add_own(&key, template.clone());
    assert!(library.entries.iter().any(|e| e.alias == "Mine"));
    let mut again = Library::get().clone();
    again.restore(&library.own());
    assert!(again.has("alias", "Mine", Class::Peptide));

    let id = d.replace(&mut s, &key, &template);
    assert_eq!((s.atoms.len(), s.monomers.len()), (0, 1));
    let back = ket::read(&ket::write(&s)).unwrap();
    let kind = Kinds::of(&back).get(back.monomers.values().next().unwrap());
    assert_eq!((kind.class, kind.points), (Class::Peptide, vec!["R1".into(), "R2".into()]));
    assert!(s.monomers.contains(id));
}

#[test]
fn a_part_keeps_its_bond_to_the_rest() {
    let (mut s, ids) = alanine();
    // Without the methyl group, whose bond is cut.
    let sel: Selection = ids[..5].iter().map(|a| Item::Atom(*a)).collect();
    let d = Draft::new(&s, &sel).unwrap();
    assert_eq!(d.points.iter().map(|p| p.number).collect::<Vec<_>>(), [3]);
    let (key, template) = d.template(&about("Mine")).unwrap();
    let id = d.replace(&mut s, &key, &template);
    assert_eq!(s.atoms.len(), 1);
    let link = s.links.values().next().unwrap();
    assert_eq!(link.ends, [LinkEnd::Monomer(id, "R3".into()), LinkEnd::Atoms(vec![ids[5]])]);
}

#[test]
fn some_parts_cannot_become_monomers() {
    let (mut s, ids) = alanine();
    assert!(!Draft::is_possible(&Struct::default(), &Selection::new()));
    // A double bond may not be cut.
    let sel: Selection = ids[..4].iter().map(|a| Item::Atom(*a)).collect();
    assert!(!Draft::is_possible(&s, &sel));
    // An R-group at the end gives the number of its point.
    let a = s.atoms.get_mut(ids[5]).unwrap();
    (a.label, a.rglabel) = ("R#".into(), Some(1 << 3));
    let d = Draft::new(&s, &Selection::new()).unwrap();
    assert_eq!((d.points[0].number, d.points[0].leaving == ids[5]), (4, true));
    assert_eq!(d.part.atoms.get(d.points[0].leaving).unwrap().label, "H");
}

#[test]
fn clicks_go_through_the_ways_to_attach() {
    let (s, _) = alanine();
    let mut d = Draft::new(&s, &Selection::new()).unwrap();
    let ids: Vec<Id> = d.part.atoms.ids().collect();
    let mut state = |id: Id| {
        d.toggle(id);
        d.points.first().map(|p| p.leaving == id)
    };
    // The nitrogen loses a hydrogen, leaves, does nothing. An oxygen leaves first.
    assert_eq!([state(ids[0]), state(ids[0]), state(ids[0])], [Some(false), Some(true), None]);
    assert_eq!([state(ids[3]), state(ids[3]), state(ids[3])], [Some(true), Some(false), None]);
    // The alpha carbon only has a hydrogen, the double-bonded oxygen nothing.
    assert_eq!([state(ids[1]), state(ids[1]), state(ids[4])], [Some(false), None, None]);
    assert_eq!(d.part.atoms.len(), 6);
}

/// What was changed from the natural monomer is kept with it.
#[test]
fn a_monomer_says_how_it_was_modified() {
    let (s, _) = alanine();
    let library = Library::get().clone();
    let mut d = Draft::new(&s, &Selection::new()).unwrap();
    let ids: Vec<Id> = d.part.atoms.ids().collect();
    d.toggle(ids[0]);
    d.toggle(ids[3]);
    assert_eq!(d.problems(&about("Mine"), &library), Vec::<&str>::new());

    // The library's own types are offered, Ketcher's eight.
    let known = library.modification_types();
    assert!(known.contains(&"N-methylation".to_string()), "{known:?}");
    assert!(known.contains(&"Natural amino acid".to_string()), "{known:?}");

    let with = |kinds: &[&str]| {
        let mut a = about("Mine");
        a.modifications = kinds.iter().map(|k| k.to_string()).collect();
        a
    };
    let two = with(&["N-methylation", "Inversion"]);
    assert_eq!(d.problems(&two, &library), Vec::<&str>::new());
    let (_, template) = d.template(&two).unwrap();
    assert_eq!(template["modificationTypes"], serde_json::json!(["N-methylation", "Inversion"]));

    // An empty one, or the same one twice, is a mistake worth saying.
    let blank = d.problems(&with(&["N-methylation", " "]), &library);
    assert!(blank.iter().any(|p| p.contains("must be filled in")), "{blank:?}");
    let twice = d.problems(&with(&["Inversion", "Inversion"]), &library);
    assert!(twice.iter().any(|p| p.contains("cannot be given twice")), "{twice:?}");

    // With none, the monomer says nothing about it.
    let (_, plain) = d.template(&about("Mine")).unwrap();
    assert!(plain.get("modificationTypes").is_none());
}

/// A monomer of your own can be opened again and changed.
#[test]
fn a_monomer_of_your_own_can_be_changed() {
    let (s, _) = alanine();
    let mut library = Library::get().clone();
    let mut d = Draft::new(&s, &Selection::new()).unwrap();
    let ids: Vec<Id> = d.part.atoms.ids().collect();
    d.toggle(ids[0]);
    d.toggle(ids[3]);
    let mut first = about("Mine");
    first.modifications = vec!["Inversion".into()];
    let (key, template) = d.template(&first).unwrap();
    library.add_own(&key, template.clone());
    assert!(library.is_own(&key));

    // Opened again, it says everything it was made with.
    let (again, mine) = Draft::of_template(&key, &template).unwrap();
    assert_eq!(mine.code, "Mine");
    assert_eq!(mine.name, "Test one");
    assert_eq!(mine.class, Some(Class::Peptide));
    assert_eq!(mine.analog, "A");
    assert_eq!(mine.modifications, vec!["Inversion".to_string()]);
    assert_eq!(again.editing.as_deref(), Some(key.as_str()));
    assert_eq!(again.points.len(), d.points.len());
    assert_eq!(again.part.atoms.len(), d.part.atoms.len());
    // Its own code is not held against it, though another's still is.
    assert_eq!(again.problems(&mine, &library), Vec::<&str>::new());
    assert!(!again.problems(&about("A"), &library).is_empty());

    // Changed and saved, it takes the old one's place on the canvas.
    let mut doc = Struct::default();
    let placed = d.replace(&mut doc, &key, &template);
    assert_eq!(doc.monomers.get(placed).unwrap().alias, "Mine");
    let mut next = mine.clone();
    next.code = "Mine2".into();
    let (key2, second) = again.template(&next).unwrap();
    doc.replace_template(&key, &key2, &second);
    assert_eq!(doc.monomers.get(placed).unwrap().alias, "Mine2");
    assert_eq!(doc.monomers.len(), 1, "it was not placed a second time");
}

/// Every monomer the library ships can be opened to be changed, and says the
/// same about itself as the library does.
#[test]
fn the_whole_library_opens_for_changing() {
    let library = Library::get().clone();
    let mut seen = 0;
    for entry in &library.entries {
        if entry.is_preset {
            continue;
        }
        let Some(template) = library.template(&entry.key) else { continue };
        if template["type"] != "monomerTemplate" {
            continue;
        }
        let key = entry.key.clone();
        let Some((draft, about)) = Draft::of_template(&key, &template.clone()) else {
            panic!("{key} cannot be opened");
        };
        seen += 1;
        assert_eq!(about.code, entry.alias, "{key}");
        assert_eq!(about.class, Some(entry.kind.class), "{key}");
        assert_eq!(draft.points.len(), entry.kind.points.len(), "{key} points");
        // The numbers are the library's own names for them.
        let names: Vec<String> = draft.points.iter().map(|p| format!("R{}", p.number)).collect();
        let mut wanted = entry.kind.points.clone();
        wanted.sort();
        let mut found = names.clone();
        found.sort();
        assert_eq!(found, wanted, "{key} point names");
        // Each one hangs off an atom of the structure.
        for p in &draft.points {
            assert!(draft.part.atoms.contains(p.atom), "{key} attachment atom");
            assert!(draft.part.atoms.contains(p.leaving), "{key} leaving atom");
        }
    }
    assert!(seen > 400, "the whole library was walked, not a corner of it: {seen}");
}

/// A small nucleotide: a base of N and C, a sugar of two C and two O, and a
/// phosphate.
fn nucleotide() -> (Struct, [Vec<Id>; 3]) {
    let mut s = Struct::default();
    let atoms = [
        ("N", 0., 2.),
        ("C", 1., 3.),
        ("C", 0., 1.),
        ("C", 1., 0.),
        ("O", -1., 0.),
        ("O", 2., 1.),
        ("P", 3., 1.),
        ("O", 3., 2.),
        ("O", 4., 1.),
    ];
    let ids: Vec<Id> =
        atoms.iter().map(|(l, x, y)| s.atoms.add(Atom::new(l, v2(*x, *y)))).collect();
    let bonds =
        [(0, 1, 1), (0, 2, 1), (2, 3, 1), (2, 4, 1), (3, 5, 1), (5, 6, 1), (6, 7, 2), (6, 8, 1)];
    for (a, b, kind) in bonds {
        s.bonds.add(Bond::new(ids[a], ids[b], kind.into(), BondStereo::None));
    }
    let parts = [ids[..2].to_vec(), ids[2..6].to_vec(), ids[6..].to_vec()];
    (s, parts)
}

#[test]
fn a_nucleotide_becomes_a_preset() {
    let (mut s, _) = nucleotide();
    // Something it is bonded to stays.
    let end = s.atoms.ids().nth(4).unwrap();
    let rest = s.atoms.add(Atom::new("C", v2(-2., 0.)));
    s.bonds.add(Bond::new(end, rest, 1.into(), BondStereo::None));
    let chosen: Selection = s.atoms.ids().filter(|a| *a != rest).map(Item::Atom).collect();
    let mut library = Library::get().clone();
    let mut d = Draft::new(&s, &chosen).unwrap();
    let ids: Vec<Id> = d.part.atoms.ids().collect();
    let mut n = Nucleotide::default();
    n.name("Mine");
    assert_eq!(n.parts[SUGAR].about.code, "MineS");
    let problems = |n: &Nucleotide, d: &Draft| n.problems(d, Library::get()).join(" ");
    assert!(problems(&n, &d).contains("do not belong") && n.lacks(SUGAR));
    assert!(!Nucleotide::can_mark(&d, &[ids[0], ids[8]].into()), "in two pieces");
    n.mark(&d, BASE, ids[..2].iter().copied().collect());
    n.mark(&d, SUGAR, ids[2..7].iter().copied().collect());
    n.mark(&d, PHOSPHATE, ids[6..9].iter().copied().collect());
    assert!(problems(&n, &d).contains("multiple") && n.wrong_atoms(&d) == [ids[6]].into());
    n.mark(&d, SUGAR, ids[2..6].iter().copied().collect());

    // The cut bond is R3, which the sugar needs for the base.
    assert_eq!((d.points.len(), d.points[0].number), (1, 3));
    assert!(problems(&n, &d).contains("R3 of the sugar"));
    d.renumber(0, 1);
    n.follow(&d);
    assert!(!n.is_left && problems(&n, &d).is_empty());
    d.renumber(0, 2);
    n.follow(&d);
    assert!(n.is_left, "the phosphate gets what is left");
    d.renumber(0, 1);
    n.follow(&d);
    // The end of the phosphate leaves itself.
    d.toggle(ids[8]);
    n.follow(&d);
    assert_eq!((d.points[1].number, n.points(&d, PHOSPHATE).len(), n.is_left), (2, 1, false));
    let inner = |i| n.inner_points(&d, i);
    assert_eq!(inner(SUGAR), [(3, "O".to_string()), (2, "H".to_string())]);
    assert_eq!(inner(PHOSPHATE), [(1, "O".to_string())]);

    let before = library.entries.len();
    n.save(&d, &mut library, &mut s).unwrap();
    assert_eq!((s.atoms.len(), s.monomers.len(), s.links.len()), (1, 3, 3));
    // Only the preset is listed.
    assert_eq!(library.entries.len(), before + 1);
    let entry = library.entries.iter().find(|e| e.is_preset && e.alias == "Mine").unwrap();
    let piece = library.piece(entry);
    assert_eq!((piece.monomers.len(), piece.links.len()), (3, 2));
    let base = library.template("monomerTemplate-MineB___MineB___hidden").unwrap();
    assert_eq!((&base["hidden"], &base["naturalAnalogShort"]), (&true.into(), &"X".into()));
    let mut again = Library::get().clone();
    again.restore(&library.own());
    assert!(again.has_preset("Mine") && !n.problems(&d, &again).is_empty(), "taken");

    // Its sugar has to stay fit for it.
    let key = "monomerTemplate-MineS___MineS___hidden";
    assert!(library.points_for_presets(key).iter().eq(["R2", "R3"]));
    let (mut sugar, mut about) = Draft::of_template(key, library.template(key).unwrap()).unwrap();
    assert_eq!(sugar.preset_problem(&about, &library), None);
    about.name = "Other name".into();
    assert_eq!(sugar.changed_template(&about, &library).unwrap().0, key, "it keeps its place");
    about.code = "Other".into();
    assert_ne!(sugar.changed_template(&about, &library).unwrap().0, key);
    let third = sugar.points.iter().position(|p| p.number == 3).unwrap();
    sugar.remove(third);
    let text = sugar.preset_problem(&about, &library).unwrap();
    assert!(text.ends_with("must be a Sugar and contain R2 and R3 attachment points."), "{text}");

    let back = ket::read(&ket::write(&s)).unwrap();
    let kinds = Kinds::of(&back);
    let count = |c: Class| back.monomers.values().filter(|m| kinds.get(m).class == c).count();
    assert_eq!([Class::Base, Class::Sugar, Class::Phosphate].map(count), [1, 1, 1]);
}

#[test]
fn several_monomers_become_one() {
    let mut library = Library::get().clone();
    let mut s = Struct::default();
    for letter in ["A", "C", "D", "E"] {
        let fits = |e: &&ketcher_core::monomers::Entry| {
            e.alias == letter && e.kind.class == Class::Peptide && e.kind.choices == 0
        };
        let entry = library.entries.iter().find(fits).unwrap();
        s.append(&library.piece(entry), None);
    }
    let ids: Vec<Id> = s.monomers.ids().collect();
    let pick = |i: &[usize]| -> Selection { i.iter().map(|i| Item::Monomer(ids[*i])).collect() };
    assert!(!s.can_merge_monomers(&pick(&[1])), "one is not several");
    assert!(!s.can_merge_monomers(&pick(&[0, 2])), "not bonded");
    let places: Vec<_> = ids.iter().map(|id| s.monomers.get(*id).unwrap().pos).collect();

    let opened = s.open_monomers(&pick(&[1, 2])).unwrap();
    let mut d = Draft::new(&opened.doc, &opened.chosen).unwrap();
    // C and D without water, and a hydrogen at either bond to the rest.
    assert_eq!(d.points.len(), 2);
    let count = |l: &str| d.part.atoms.values().filter(|a| a.label == l).count();
    assert_eq!((count("N"), count("S"), count("C")), (2, 1, 7));
    // The bond to A is on the nitrogen of C.
    for i in 0..2 {
        let is_n = d.part.atoms.get(d.points[i].atom).unwrap().label == "N";
        d.renumber(i, if is_n { 1 } else { 2 });
    }
    assert_eq!(d.problems(&about("CD"), &library), Vec::<&str>::new());
    let (key, template) = d.template(&about("CD")).unwrap();
    library.add_own(&key, template.clone());
    opened.finish(&mut s, |s| {
        d.replace(s, &key, &template);
    });
    assert_eq!((s.atoms.len(), s.monomers.len(), s.links.len()), (0, 3, 2));
    let (new, m) = s.monomers.iter().find(|(_, m)| m.alias == "CD").unwrap();
    assert!(m.pos.dist(places[1].lerp(places[2], 0.5)) < 1e-6);
    for i in [0, 3] {
        assert!(s.monomers.get(ids[i]).unwrap().pos.dist(places[i]) < 1e-6);
    }
    let other = |point: &str| {
        let end = LinkEnd::Monomer(new, point.into());
        let link = s.links.values().find(|l| l.ends.contains(&end)).unwrap();
        link.ends.iter().find(|e| **e != end).unwrap().clone()
    };
    assert_eq!(other("R1"), LinkEnd::Monomer(ids[0], "R2".into()));
    assert_eq!(other("R2"), LinkEnd::Monomer(ids[3], "R1".into()));
}
