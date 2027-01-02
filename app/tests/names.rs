//! Names against Ketcher's own library, and against Indigo.

use std::path::Path;

use ketcher::names::{EVERYDAY, KNOWN, Mixture, hints, of, open, to_smiles};
use ketcher_core::{ket, mol};
use ketcher_indigo::{Engine, Format, Input};

fn engine() -> Option<Engine> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../engine");
    let found = Engine::load(&folder).or_else(|_| Engine::find());
    assert!(found.is_ok() || std::env::var_os("CI").is_none(), "Indigo must be there in CI");
    found.ok()
}

/// Everything in the library: its name, read by Indigo, is the same molecule.
#[test]
fn names_of_the_library_read_back() {
    let Some(e) = engine() else { return };
    let text = include_str!("../../core/data/library.sdf");
    let key = |data: &str| e.convert(data, Input::Auto, Format::InChIKey, &[]).ok();
    let (mut named, mut nameless) = (0, 0);
    for record in mol::read_sdf(text) {
        let smiles = e.convert(&record.molfile, Input::Auto, Format::Smiles, &[]).unwrap();
        assert!(to_smiles(&smiles).is_err(), "{smiles} is taken for a name");
        match of(&smiles, Mixture::No) {
            Some(name) => {
                named += 1;
                assert_eq!(key(&to_smiles(&name.text).unwrap()), key(&smiles), "{}", name.text);
            }
            None => nameless += 1,
        }
    }
    println!("{named} with a name, {nameless} without");
    assert!(named > 200 && nameless < 30);
}

#[test]
fn everyday_names_are_drawn() {
    let Some(e) = engine() else { return };
    for line in EVERYDAY.lines() {
        let (name, smiles) = line.split_once('\t').unwrap();
        assert_eq!(to_smiles(&name.to_uppercase()).unwrap(), smiles);
        let drawn = open(&e, name, &[]).unwrap_or_else(|why| panic!("{name}: {why}"));
        assert!(!ket::read(&drawn).unwrap().atoms.is_empty());
    }
}

#[test]
fn names_of_polymers_get_brackets() {
    let Some(e) = engine() else { return };
    let s = ket::read(&open(&e, "poly(ethylene)", &[]).unwrap()).unwrap();
    assert_eq!(s.sgroups.values().map(|g| g.subscript.as_str()).collect::<Vec<_>>(), ["n"]);
}

#[test]
fn what_is_not_understood_is_told() {
    let why = |name| to_smiles(name).unwrap_err().to_string();
    assert_eq!(why("ethanoll"), "This part of the name is not known: l");
    assert_eq!(why("asprin"), "This name is not known, or could mean several things.");
}

#[test]
fn hints_are_names_and_the_known_ones_come_first() {
    let unread: Vec<_> = KNOWN.lines().filter(|n| to_smiles(n).is_err()).collect();
    assert!(unread.is_empty(), "{unread:?}");
    for (typed, name) in
        [("caf", "caffeine"), ("Asp", "aspirin"), ("th", "THF"), ("testo", "testosterone")]
    {
        assert_eq!(hints(typed, 8)[0], name);
    }
    assert!(hints("crown", 8).contains(&"18-crown-6"));
    assert!(hints("  ", 8).is_empty() && hints("xqz", 8).is_empty());
    assert_eq!(hints("a", 8).len(), 8);
}
