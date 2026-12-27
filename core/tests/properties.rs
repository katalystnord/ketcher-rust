//! Reading what Indigo says about macromolecules.

use ketcher_core::properties::{OTHER, read};

const ANSWER: &str = r#"[
  {"grossFormula":"C38 H48 N15 O26 P3","mass":1223.80298,
   "monomerCount":{"peptides":{},"nucleotides":{"A":1,"C":1,"G":1,"U":1,"5meC":2}}},
  {"grossFormula":"C10 H17 N3 O6 S","mass":307.320995,"pKa":5.93,
   "extinctionCoefficient":125,"hydrophobicity":[0.616,0.68,0.028],
   "monomerCount":{"peptides":{"A":1,"C":1,"D":1},"nucleotides":{}}}
]"#;

#[test]
fn indigos_answer_is_read_chain_by_chain() {
    let chains = read(ANSWER);
    assert_eq!(chains.len(), 2);

    let nucleic = &chains[0];
    assert_eq!(nucleic.formula, "C38 H48 N15 O26 P3");
    assert_eq!(nucleic.mass.map(|m| (m * 100.0).round() / 100.0), Some(1223.80));
    assert!(nucleic.has_nucleotides() && !nucleic.has_peptides());
    // Ketcher's order, with everything else counted together at the end.
    let counts: Vec<(&str, u64)> =
        nucleic.nucleotides.iter().map(|(k, n)| (k.as_str(), *n)).collect();
    assert_eq!(counts, [("A", 1), ("G", 1), ("C", 1), ("U", 1), (OTHER, 2)]);
    assert_eq!(nucleic.melting, None);

    let peptide = &chains[1];
    assert_eq!(peptide.pka, Some(5.93));
    assert_eq!(peptide.extinction, Some(125.0));
    assert_eq!(peptide.hydrophobicity.len(), 3);
    assert!(peptide.has_peptides() && !peptide.has_nucleotides());

    assert!(read("not json at all").is_empty());
}
