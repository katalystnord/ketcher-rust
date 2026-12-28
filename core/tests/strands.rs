//! Sequences, two strands side by side, and antisense.

use std::collections::BTreeSet;

use ketcher_core::model::{Id, Struct};
use ketcher_core::monomers::{Class, Kinds, Library};
use ketcher_core::strands::{Cell, Sort};

fn piece(alias: &str, class: Class) -> Struct {
    let l = Library::get();
    let find = |e: &&ketcher_core::monomers::Entry| {
        e.alias == alias && e.kind.class == class && !e.is_preset && e.kind.choices == 0
    };
    l.piece(l.entries.iter().find(find).unwrap())
}

fn preset(name: &str) -> Struct {
    let l = Library::get();
    l.piece(l.entries.iter().find(|e| e.is_preset && e.alias == name).unwrap())
}

/// A chain of nucleotides, from presets.
fn rna(letters: &str) -> Struct {
    let mut s = Struct::default();
    for c in letters.chars() {
        s.append(&preset(&c.to_string()), None);
    }
    s
}

fn peptide(letters: &str) -> Struct {
    let mut s = Struct::default();
    for c in letters.chars() {
        s.append(&piece(&c.to_string(), Class::Peptide), None);
    }
    s
}

/// The letters of each row of each block; a row of nothing comes out empty.
fn rows(s: &Struct) -> Vec<[String; 2]> {
    s.blocks(&Kinds::of(s))
        .iter()
        .map(|b| {
            [0, 1]
                .map(|r| {
                    b.columns
                        .iter()
                        .map(|c| match &c[r] {
                            Cell::Node(n) => n.letter.clone(),
                            Cell::Dash => "-".into(),
                            Cell::Blank => " ".into(),
                        })
                        .collect::<String>()
                })
                .map(|r: String| if r.trim().is_empty() { String::new() } else { r })
        })
        .collect()
}

fn all(s: &Struct) -> BTreeSet<Id> {
    s.monomers.ids().collect()
}

#[test]
fn a_chain_reads_as_letters() {
    let s = peptide("ACDE");
    let nodes = s.sequences(&Kinds::of(&s));
    assert_eq!(nodes.len(), 1);
    let letters: String = nodes[0].iter().map(|n| n.letter.as_str()).collect();
    assert_eq!(letters, "ACDE");
    assert!(nodes[0].iter().all(|n| n.sort == Sort::Peptide));

    let s = rna("ACG");
    let nodes = s.sequences(&Kinds::of(&s));
    let letters: String = nodes[0].iter().map(|n| n.letter.as_str()).collect();
    // Each is a sugar, a base and the phosphate leading on. The last sugar has
    // nothing after it, so its phosphate is a letter of its own.
    assert_eq!(letters, "ACGp");
    let sorts: Vec<Sort> = nodes[0].iter().map(|n| n.sort).collect();
    assert_eq!(sorts, [Sort::Nucleotide, Sort::Nucleotide, Sort::Nucleoside, Sort::Phosphate]);
    assert_eq!(nodes[0][0].monomers.len(), 3);
}

#[test]
fn a_lone_chem_is_one_letter() {
    let mut s = peptide("AC");
    s.append(&piece("A6OH", Class::Chem), None);
    s.append(&piece("D", Class::Peptide), None);
    let nodes = s.sequences(&Kinds::of(&s));
    let letters: String = nodes[0].iter().map(|n| n.letter.as_str()).collect();
    assert_eq!(letters, "AC@D");
}

#[test]
fn an_antisense_strand_pairs_with_the_sense_one() {
    let mut s = rna("ACGU");
    let library = Library::get();
    let (new, trouble) = s.add_antisense(&all(&s), false, library);
    assert_eq!(trouble, None);
    // Four nucleosides, with four phosphates: one between each pair, and one
    // for the phosphate at the end of the sense strand.
    assert_eq!(new.len(), 12);
    assert_eq!(s.links.values().filter(|l| l.is_hydrogen()).count(), 4);
    // The second strand is read backwards, so it pairs letter by letter.
    assert_eq!(rows(&s), [["ACGUp".to_string(), "UGCAp".to_string()]]);

    // For DNA, A pairs with T.
    let mut s = rna("A");
    let (_, trouble) = s.add_antisense(&all(&s), true, library);
    assert_eq!(trouble, None);
    assert_eq!(rows(&s), [["Ap".to_string(), "Tp".to_string()]]);
}

#[test]
fn a_shorter_strand_leaves_blanks() {
    let mut s = rna("ACGU");
    let library = Library::get();
    let first: BTreeSet<Id> =
        s.sequences(&Kinds::of(&s))[0][1..3].iter().flat_map(|n| n.monomers.clone()).collect();
    let (_, trouble) = s.add_antisense(&first, false, library);
    assert_eq!(trouble, None);
    // The antisense keeps the phosphate of its own 5' end, on the right.
    assert_eq!(rows(&s), [["ACGUp".to_string(), " GCp ".to_string()]]);
}

#[test]
fn two_strands_lie_above_each_other() {
    let mut s = rna("ACGU");
    s.add_antisense(&all(&s), false, Library::get());
    s.arrange_in_rows(10);
    let kinds = Kinds::of(&s);
    let of = |c: Class| {
        let mut at: Vec<_> = s
            .monomers
            .values()
            .filter(|m| kinds.get(m).class == c)
            .map(|m| (m.pos.x, m.pos.y))
            .collect();
        at.sort_by(|a, b| a.partial_cmp(b).unwrap());
        at
    };
    let sugars = of(Class::Sugar);
    // The upper strand runs left to right, the lower one right to left,
    // three steps below.
    assert_eq!(sugars.first(), Some(&(1.25, 1.25)));
    assert!(sugars.iter().all(|p| p.1 == 1.25 || p.1 == 5.75), "{sugars:?}");
    // The bases face each other, between the strands.
    let bases = of(Class::Base);
    assert!(bases.iter().all(|p| p.1 == 2.75 || p.1 == 4.25), "{bases:?}");
}

#[test]
fn deleting_letters_closes_the_gap() {
    let library = Library::get();
    let mut s = peptide("ACDE");
    let nodes = s.sequences(&Kinds::of(&s));
    let middle: BTreeSet<Id> = nodes[0][1..3].iter().map(|n| n.first).collect();
    s.cut_out(&middle, library);
    assert_eq!(s.monomers.len(), 2);
    assert_eq!(rows(&s), [["AE".to_string(), String::new()]]);

    // Taking a nucleotide out leaves one phosphate between its neighbors.
    let mut s = rna("ACG");
    let nodes = s.sequences(&Kinds::of(&s));
    let one: BTreeSet<Id> = nodes[0][1].monomers.iter().copied().collect();
    s.cut_out(&one, library);
    assert_eq!(rows(&s), [["AGp".to_string(), String::new()]]);
    assert_eq!(s.monomers.len(), 6);
}

#[test]
fn nodes_are_joined_through_a_phosphate_when_one_is_missing() {
    let library = Library::get();
    let mut s = rna("A");
    let other = rna("C");
    s.merge(&other);
    let nodes = s.sequences(&Kinds::of(&s));
    assert_eq!(nodes.len(), 2);
    let (a, b) = (nodes[0].last().unwrap().clone(), nodes[1][0].clone());
    s.join_nodes((a.last, a.sort == Sort::Nucleoside), (b.first, b.is_nucleic()), library).unwrap();
    assert_eq!(rows(&s), [["ACp".to_string(), String::new()]]);
    assert_eq!(s.monomers.len(), 6);
}

#[test]
fn typing_letters_builds_a_chain() {
    let library = Library::get();
    let mut s = Struct::default();
    let mut before = None;
    for c in "ACG".chars() {
        let (_, node) = s
            .insert_letter(c, before.as_ref(), None, ketcher_core::strands::Typing::Rna, library)
            .unwrap();
        before = Some(node);
    }
    assert_eq!(rows(&s), [["ACG".to_string(), String::new()]]);
    // Two phosphates were put in, between the three sugars.
    assert_eq!(s.monomers.len(), 8);

    // One typed in the middle takes a phosphate of its own.
    let nodes = s.sequences(&Kinds::of(&s));
    let (a, b) = (nodes[0][0].clone(), nodes[0][1].clone());
    s.insert_letter('U', Some(&a), Some(&b), ketcher_core::strands::Typing::Rna, library).unwrap();
    assert_eq!(rows(&s), [["AUCG".to_string(), String::new()]]);

    let mut s = Struct::default();
    let (_, node) =
        s.insert_letter('a', None, None, ketcher_core::strands::Typing::Peptide, library).unwrap();
    assert_eq!(node.letter, "A");
    assert_eq!(s.monomers.len(), 1);
}

#[test]
fn a_chain_is_read_after_the_one_a_side_connection_leaves() {
    // Three chains, drawn in an order of their own.
    let mut s = peptide("ACDEFG");
    let all = s.chains()[0].clone();
    s.part(all[1], all[2]);
    s.part(all[3], all[4]);
    let chains = [&all[0..2], &all[2..4], &all[4..6]];
    for (at, y) in [(0, 0.0), (1, 30.0), (2, 10.0)] {
        for m in chains[at] {
            let pos = s.monomers.get(*m).unwrap().pos;
            s.monomers.get_mut(*m).unwrap().pos = ketcher_core::geom::v2(pos.x, y);
        }
    }
    // The chain at the foot hangs off the first one.
    s.add_link((all[0], "R3"), (all[2], "R3"), false);

    s.arrange_in_rows(10);
    let row = |m: Id| s.monomers.get(m).unwrap().pos.y;
    assert_eq!(row(all[0]), row(all[1]), "a chain stays on its row");
    // The chain the side connection leads to is read right after the one it
    // leaves, ahead of a chain that was drawn between them.
    assert!(row(all[0]) < row(all[2]), "the chain it leads to follows it");
    assert!(row(all[2]) < row(all[4]), "ahead of the one drawn in between");
}

fn aliases(s: &Struct) -> Vec<&str> {
    s.monomers.values().map(|m| m.alias.as_str()).collect()
}

#[test]
fn amino_acids_are_replaced_by_modified_ones() {
    let library = Library::get();
    let mut s = peptide("AAC");
    let ids = all(&s);
    let types = s.modifications(&ids, library);
    assert!(types.contains(&"N-methylation".to_string()), "{types:?}");
    // They are natural already.
    assert!(!types.contains(&"Natural amino acid".to_string()));
    let links = s.links.values().count();
    assert!(!s.modifying_cuts(&ids, "N-methylation", library));
    s.modify_amino_acids(&ids, "N-methylation", library);
    assert_eq!(aliases(&s), ["meA", "meA", "meC"]);
    assert_eq!(s.links.values().count(), links);
    let kinds = Kinds::of(&s);
    assert!(s.monomers.values().all(|m| kinds.get(m).is_modified));
    assert_eq!(s.modifications(&ids, library)[0], "Natural amino acid");
    s.modify_amino_acids(&ids, "Natural amino acid", library);
    assert_eq!(aliases(&s), ["A", "A", "C"]);
    assert!(rna("A").modifications(&ids, library).is_empty());
}

#[test]
fn a_ring_is_found_only_when_it_is_closed() {
    let mut s = peptide("ACDE");
    let ids: Vec<Id> = s.monomers.ids().collect();
    assert!(!s.has_ring(&all(&s)));
    s.add_link((ids[3], "R2"), (ids[0], "R1"), false);
    assert!(s.has_ring(&all(&s)));
    assert!(!s.has_ring(&ids[..3].iter().copied().collect()));
    // Two bonds between the same two are no ring.
    let mut s = peptide("CC");
    let ids: Vec<Id> = s.monomers.ids().collect();
    s.add_link((ids[0], "R3"), (ids[1], "R3"), false);
    assert!(!s.has_ring(&all(&s)));
}

#[test]
fn hydrogen_bonds_of_strands_go_and_come_back() {
    let mut s = rna("ACG");
    let sense = all(&s);
    s.add_antisense(&sense, false, Library::get());
    let bonds = s.hydrogen_bonds(&sense);
    assert_eq!(bonds.len(), 3);
    // Only the phosphates at the end face each other without one; as in
    // Ketcher they could have it.
    assert_eq!(s.unpaired(&sense).len(), 1);
    assert!(s.come_apart(&bonds));

    let middle: BTreeSet<Id> = s.sequences(&Kinds::of(&s))[0][1].monomers.iter().copied().collect();
    let one = s.hydrogen_bonds(&middle);
    assert_eq!(one.len(), 1);
    assert!(!s.come_apart(&one));
    s.links.remove(one[0]);
    let pairs = s.unpaired(&middle);
    assert_eq!(pairs.len(), 1);
    s.add_link((pairs[0][0], ""), (pairs[0][1], ""), true);
    assert_eq!(s.hydrogen_bonds(&sense).len(), 3);
}

fn key(alias: &str, class: Class) -> Option<String> {
    let fits = |e: &&ketcher_core::monomers::Entry| {
        e.alias == alias && e.kind.class == class && !e.is_preset && e.kind.choices == 0
    };
    Library::get().entries.iter().find(fits).map(|e| e.key.clone())
}

#[test]
fn the_builder_changes_letters_and_what_pairs_with_them() {
    let library = Library::get();
    let mut s = rna("ACG");
    let sense = all(&s);
    s.add_antisense(&sense, false, library);
    assert_eq!(rows(&s), [["ACGp".to_string(), "UGCp".to_string()]]);
    let first: BTreeSet<Id> = s.sequences(&Kinds::of(&s))[0][0].monomers.iter().copied().collect();
    let letters = s.letters_of(&first);
    assert!(letters.is_only_nucleic && !letters.has_pairs);
    assert!(s.letters_of(&all(&s)).has_pairs);

    let base = key("G", Class::Base);
    assert_eq!(s.mirrored(&letters.nodes, base.as_deref(), library), 1);
    let mut alone = s.clone();
    alone.rebuild(&letters.nodes, &[None, base.clone(), None], false, library);
    assert_eq!(rows(&alone), [["GCGp".to_string(), "UGCp".to_string()]]);
    s.rebuild(&letters.nodes, &[key("dR", Class::Sugar), base, None], true, library);
    assert_eq!(rows(&s), [["GCGp".to_string(), "CGCp".to_string()]]);
    assert_eq!(s.monomers.get(letters.nodes[0].first).unwrap().alias, "dR");
}

#[test]
fn a_nucleoside_gets_the_phosphate_it_lacks() {
    let library = Library::get();
    let mut s = rna("A");
    let phosphate = s.monomers.iter().find(|(_, m)| m.alias == "P").unwrap().0;
    s.delete(&[ketcher_core::scene::Item::Monomer(phosphate)].into());
    let letters = s.letters_of(&all(&s));
    assert_eq!(letters.nodes[0].sort, Sort::Nucleoside);
    s.rebuild(&letters.nodes, &[None, None, key("P", Class::Phosphate)], true, library);
    assert_eq!((s.monomers.len(), s.links.len()), (3, 2));
}

#[test]
fn a_letter_goes_in_both_strands() {
    let library = Library::get();
    let mut s = rna("AC");
    s.add_antisense(&all(&s), false, library);
    let blocks = s.blocks(&Kinds::of(&s));
    let [left, right] = [0, 1].map(|i| [0, 1].map(|row| blocks[0].columns[i][row].node()));
    let how = ketcher_core::strands::Typing::Rna;
    s.insert_in_sync('G', left, right, how, library).unwrap();
    assert_eq!(rows(&s), [["AGCp".to_string(), "UCGp".to_string()]]);
    assert_eq!(s.links.values().filter(|l| l.is_hydrogen()).count(), 3);
}
