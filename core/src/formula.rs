//! Names of groups that are formulas, such as NO2 or CO2Et: which digits are
//! counts, and how they read from the other end (O2N, EtO2C).

use crate::elements::element;

/// A part of a label, with counts to be drawn lower.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub low: bool,
}

/// One element, short name or pair of parentheses, and how many there are of it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Part {
    runs: Vec<Run>,
    /// The element, unless it is a short name or in parentheses.
    element: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formula(Vec<Part>);

/// Short names found inside longer ones. The longest that fits is taken, and
/// they go before elements: Ac is acetyl here, and Pr propyl.
const SHORT: [&str; 26] = [
    "TBDMS", "TBDPS", "Fmoc", "Boc", "Cbz", "Mes", "Piv", "TMS", "Tos", "iBu", "iPr", "nBu", "nPr",
    "sBu", "tBu", "Ac", "Bn", "Bu", "Bz", "Cy", "Et", "Me", "Ms", "Ph", "Pr", "Ts",
];

fn run(text: &str, low: bool) -> Run {
    Run { text: text.into(), low }
}

/// The element at the start of a text.
fn symbol(text: &str) -> Option<&str> {
    let known = |n: &usize| {
        text.get(..*n).is_some_and(|t| {
            t.starts_with(|c: char| c.is_ascii_uppercase())
                && t[1..].chars().all(|c| c.is_ascii_lowercase())
                && (t == "D" || element(t).is_some())
        })
    };
    [2, 1].into_iter().find(known).map(|n| &text[..n])
}

impl Formula {
    /// None for names that are not formulas. `has` tells whether an element is
    /// in the group, which is how BOC is known not to be boron, oxygen and carbon.
    pub fn read(name: &str, has: &dyn Fn(&str) -> bool) -> Option<Formula> {
        let mut parts = Vec::new();
        let mut rest = name;
        while !rest.is_empty() {
            let (mut runs, element, len) = if rest.starts_with('(') {
                let end = rest.find(')')?;
                let inner = Formula::read(rest.get(1..end)?, has)?;
                let mut runs = vec![run("(", false)];
                runs.extend(inner.runs(false));
                runs.push(run(")", false));
                (runs, None, end + 1)
            } else if let Some(s) = SHORT.iter().find(|s| rest.starts_with(**s)) {
                (vec![run(s, false)], None, s.len())
            } else {
                let s = symbol(rest)?;
                // Files leave most hydrogens out.
                if !matches!(s, "H" | "D") && !has(s) {
                    return None;
                }
                (vec![run(s, false)], Some(s.to_string()), s.len())
            };
            rest = &rest[len..];
            let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if digits > 0 {
                runs.push(run(&rest[..digits], true));
                rest = &rest[digits..];
            }
            parts.push(Part { runs, element });
        }
        (!parts.is_empty()).then_some(Formula(parts))
    }

    /// Whether it starts with the atom that the group is bonded by. Names that
    /// start with a short one, as PhCOOH, are taken to.
    pub fn starts_with(&self, label: &str) -> bool {
        self.0.first().is_some_and(|p| p.element.as_deref().is_none_or(|e| e == label))
    }

    /// What to draw from left to right.
    pub fn runs(&self, from_the_end: bool) -> Vec<Run> {
        let mut parts: Vec<&Part> = self.0.iter().collect();
        if from_the_end {
            parts.reverse();
        }
        parts.into_iter().flat_map(|p| p.runs.clone()).collect()
    }

    /// Which of the runs is the first part, without its count.
    pub fn anchor(&self, from_the_end: bool) -> usize {
        let after = self.0.iter().skip(1).map(|p| p.runs.len()).sum();
        if from_the_end { after } else { 0 }
    }
}
