//! Generic atoms and groups of Ketcher's Extended Table, taken from its
//! `generics.ts`.

pub struct Generic {
    /// How deep the group is nested.
    pub depth: u8,
    pub title: &'static str,
    /// Labels and what they stand for.
    pub items: &'static [(&'static str, &'static str)],
}

#[rustfmt::skip]
pub static GENERICS: &[Generic] = &[
    Generic { depth: 0, title: "Atom Generics", items: &[
        ("A", "Any atom except hydrogen"),
        ("AH", "Any atom, including hydrogen"),
        ("Q", "Any heteroatom (any atom except C or H)"),
        ("QH", "Any atom except C"),
        ("M", "Any metal"),
        ("MH", "Any metal or hydrogen"),
        ("X", "Any halogen"),
        ("XH", "Any halogen or hydrogen"),
    ] },
    Generic { depth: 0, title: "Special Nodes", items: &[
        ("H+", "Proton"),
        ("D", "Deuterium"),
        ("T", "Tritium"),
        ("R", "Pseudoatom"),
        ("Pol", "Polymer Bead"),
        ("*", "Any atom, including hydrogen"),
    ] },
    Generic { depth: 0, title: "Group Generics", items: &[
        ("G", "Any group"),
        ("GH", "Any group or hydrogen"),
        ("G*", "Any group with a ring closure"),
        ("GH*", "Any group with a ring closure or hydrogen"),
    ] },
    Generic { depth: 1, title: "Acyclic", items: &[
        ("ACY", "Acyclic group"),
        ("ACH", "Acyclic group or hydrogen"),
    ] },
    Generic { depth: 2, title: "Acyclic Carbo", items: &[
        ("ABC", "Carbocyclic"),
        ("ABH", "Carbocyclic of hydrogen"),
        ("AYL", "Alkynyl"),
        ("AYH", "Alkynyl or hydrogen"),
        ("ALK", "Alkyl"),
        ("ALH", "Alkyl or hydrogen"),
        ("AEL", "Alkenyl"),
        ("AEH", "Alkenyl or hydrogen"),
    ] },
    Generic { depth: 2, title: "Acyclic Hetero", items: &[
        ("AHC", "Heteroacyclic"),
        ("AHH", "Heterocyclic or hydrogen"),
        ("AOX", "Alkoxy"),
        ("AOH", "Alkoxy or hydrogen"),
    ] },
    Generic { depth: 1, title: "Cyclic", items: &[
        ("CYC", "Cyclic group"),
        ("CYH", "Cyclic group or hydrogen"),
        ("CXX", "Cyclic group with no Carbon atoms"),
        ("CXH", "Cyclic group with no Carbon atoms or hydrogen"),
    ] },
    Generic { depth: 2, title: "Cyclic Carbo", items: &[
        ("CBC", "Carbocyclic derivatives"),
        ("CBH", "Carbocyclic derivatives or hydrogen"),
        ("ARY", "Any aryl group"),
        ("ARH", "Any aryl group or hydrogen"),
        ("CAL", "Any cycloalkyl group"),
        ("CAH", "Any cycloalkyl group or hydrogen"),
        ("CEL", "Any cyloalkenyl group"),
        ("CEH", "Any cyloalkenyl group or hydrogen"),
    ] },
    Generic { depth: 2, title: "Cyclic Hetero", items: &[
        ("CHC", "Heterocyclic group"),
        ("CHH", "Heterocyclic group or hydrogen"),
        ("HAR", "Heteroaryl group"),
        ("HAH", "Heteroaryl group or hydrogen"),
    ] },
];
