//! What Indigo works out about macromolecules, chain by chain.

use serde_json::Value;

/// The natural amino acids, in the order Ketcher counts them.
pub const PEPTIDES: [&str; 22] = [
    "A", "C", "D", "E", "F", "G", "H", "I", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "V",
    "U", "W", "Y",
];

/// The natural bases, in the order Ketcher counts them.
pub const BASES: [&str; 5] = ["A", "T", "G", "C", "U"];

/// Everything counted that is none of those.
pub const OTHER: &str = "Other";

/// What Indigo says about one chain.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Chain {
    pub formula: String,
    pub mass: Option<f64>,
    /// The isoelectric point of a peptide chain.
    pub pka: Option<f64>,
    /// How strongly it takes up light at 280 nm, in 1/Mcm.
    pub extinction: Option<f64>,
    /// The melting temperature of a nucleic acid, in degrees Celsius.
    pub melting: Option<f64>,
    /// A score for each amino acid along the chain.
    pub hydrophobicity: Vec<f64>,
    pub peptides: Vec<(String, u64)>,
    pub nucleotides: Vec<(String, u64)>,
}

impl Chain {
    pub fn has_peptides(&self) -> bool {
        !self.peptides.is_empty()
    }

    pub fn has_nucleotides(&self) -> bool {
        !self.nucleotides.is_empty()
    }
}

/// Read what Indigo answered: one entry per chain, in its order.
pub fn read(json: &str) -> Vec<Chain> {
    let Ok(Value::Array(chains)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    chains.iter().map(one).collect()
}

fn one(v: &Value) -> Chain {
    let number = |key: &str| v[key].as_f64();
    Chain {
        formula: v["grossFormula"].as_str().unwrap_or_default().to_string(),
        mass: number("mass"),
        pka: number("pKa"),
        extinction: number("extinctionCoefficient"),
        melting: number("Tm"),
        hydrophobicity: match &v["hydrophobicity"] {
            Value::Array(all) => all.iter().filter_map(Value::as_f64).collect(),
            _ => Vec::new(),
        },
        peptides: count(&v["monomerCount"]["peptides"], &PEPTIDES),
        nucleotides: count(&v["monomerCount"]["nucleotides"], &BASES),
    }
}

/// The counts, the natural ones first in Ketcher's order and the rest added
/// up under one name at the end.
fn count(v: &Value, natural: &[&str]) -> Vec<(String, u64)> {
    let Some(all) = v.as_object() else { return Vec::new() };
    let number = |k: &str| all.get(k).and_then(Value::as_u64);
    let mut counts: Vec<(String, u64)> =
        natural.iter().filter_map(|k| Some(((*k).to_string(), number(k)?))).collect();
    let rest: u64 = all
        .iter()
        .filter(|(k, _)| !natural.contains(&k.as_str()))
        .filter_map(|(_, n)| n.as_u64())
        .sum();
    if rest > 0 {
        counts.push((OTHER.to_string(), rest));
    }
    counts
}
