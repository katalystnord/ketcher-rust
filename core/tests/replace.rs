//! Monomers and presets of the library in the place of letters.

use ketcher_core::model::Struct;
use ketcher_core::monomers::{Class, Entry, Kinds, Library};
use ketcher_core::replace::Swap;
use ketcher_core::strands::{Node, Typing};

fn typed(text: &str, how: Typing) -> Struct {
    let (mut s, library) = (Struct::default(), Library::get());
    let mut last: Option<Node> = None;
    for c in text.chars() {
        last = Some(s.insert_letter(c, last.as_ref(), None, how, library).unwrap().1);
    }
    s
}

fn chain(s: &Struct) -> Vec<Node> {
    let all = s.sequences(&Kinds::of(s));
    assert_eq!(all.len(), 1);
    all[0].clone()
}

fn text(s: &Struct) -> String {
    s.sequences(&Kinds::of(s)).iter().flatten().map(|n| n.letter.as_str()).collect()
}

fn entry(alias: &str, class: Option<Class>) -> &'static Entry {
    let fits = |e: &&Entry| {
        e.alias == alias && class.map_or(e.is_preset, |c| !e.is_preset && e.kind.class == c)
    };
    Library::get().entries.iter().find(fits).unwrap()
}

#[test]
fn a_letter_becomes_another_and_the_chain_holds() {
    let library = Library::get();
    let mut s = typed("ACDEF", Typing::Peptide);
    let letters = chain(&s);
    let to = entry("K", Some(Class::Peptide));
    let some = &letters[1..3];
    assert_eq!(s.can_replace(some, to, true, library), Swap::Fits);
    s.replace_letters(some, to, true, library);
    assert_eq!(text(&s), "AKKEF");
    assert_eq!((s.monomers.len(), s.links.len()), (5, 4));
}

#[test]
fn a_nucleotide_becomes_a_preset() {
    let library = Library::get();
    let mut s = typed("ACGU", Typing::Rna);
    let count = (s.monomers.len(), s.links.len());
    let letters = chain(&s);
    let to = library.entries.iter().find(|e| {
        e.is_preset
            && library.preset(&e.key).is_some_and(|p| p.parts.iter().all(Option::is_some))
            && library.base_of(e).is_some_and(|b| b.alias == "G")
    });
    s.replace_letters(&letters[1..2], to.unwrap(), true, library);
    assert_eq!(text(&s), "AGGU");
    assert_eq!((s.monomers.len(), s.links.len()), count);
}

#[test]
fn a_side_chain_is_kept_or_asked_about() {
    let library = Library::get();
    let mut s = typed("ACDC", Typing::Peptide);
    let letters = chain(&s);
    s.add_link((letters[1].first, "R3"), (letters[3].first, "R3"), false);
    let one = &letters[1..2];
    // Lysine has a third point, and alanine does not.
    let (lys, ala) = (entry("K", Some(Class::Peptide)), entry("A", Some(Class::Peptide)));
    assert_eq!(s.can_replace(one, lys, true, library), Swap::Fits);
    assert!(matches!(s.can_replace(one, ala, true, library), Swap::Ask(_)));
    let mut other = s.clone();
    s.replace_letters(one, lys, true, library);
    other.replace_letters(one, ala, true, library);
    assert_eq!((s.links.len(), other.links.len()), (4, 3));
}

#[test]
fn something_without_the_points_is_refused() {
    let library = Library::get();
    let s = typed("ACD", Typing::Peptide);
    let letters = chain(&s);
    let base = entry("A", Some(Class::Base));
    let Swap::Refuse(why) = s.can_replace(&letters[1..2], base, true, library) else { panic!() };
    assert!(why.contains("lacks R2"), "{why}");
}

#[test]
fn a_library_monomer_goes_between_letters_and_a_strand_breaks() {
    let library = Library::get();
    let mut s = typed("ACD", Typing::Peptide);
    let letters = chain(&s);
    let to = entry("K", Some(Class::Peptide));
    s.insert_entry(to, Some(&letters[0]), Some(&letters[1]), library).unwrap();
    assert_eq!(text(&s), "AKCD");
    s.break_after(&letters[1], false);
    assert_eq!(s.sequences(&Kinds::of(&s)).len(), 2);
    let mut rna = typed("ACG", Typing::Rna);
    let (count, letters) = (rna.monomers.len(), chain(&rna));
    rna.break_after(&letters[0], true);
    assert_eq!((rna.monomers.len(), rna.sequences(&Kinds::of(&rna)).len()), (count - 1, 2));
}
