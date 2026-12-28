//! The closed lists of the model: kinds of bonds, groups, arrows and so on.
//!
//! Files hold them as numbers or names. One that is not in the list is kept as
//! `Other`, so that saving a file never changes what it said. Always make values
//! with `from`: `Other` is only for what has no name of its own.

/// An enum of numbers as KET and molfiles have them.
macro_rules! numbered {
    ($(#[$about:meta])* $name:ident { $($(#[$doc:meta])* $item:ident = $number:literal,)+ }) => {
        $(#[$about])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
        pub enum $name {
            $($(#[$doc])* $item,)+
            Other(u8),
        }

        impl $name {
            pub fn number(self) -> u8 {
                match self {
                    $($name::$item => $number,)+
                    $name::Other(n) => n,
                }
            }
        }

        impl From<u8> for $name {
            fn from(n: u8) -> $name {
                match n {
                    $($number => $name::$item,)+
                    n => $name::Other(n),
                }
            }
        }
    };
}

/// An enum of names as KET and molfiles have them.
macro_rules! named {
    ($(#[$about:meta])* $name:ident { $($(#[$doc:meta])* $item:ident = $text:literal,)+ }) => {
        $(#[$about])*
        #[derive(Debug, Clone, PartialEq, Eq, Default)]
        pub enum $name {
            $($(#[$doc])* $item,)+
            Other(String),
        }

        impl $name {
            pub fn as_str(&self) -> &str {
                match self {
                    $($name::$item => $text,)+
                    $name::Other(text) => text,
                }
            }
        }

        impl From<&str> for $name {
            fn from(text: &str) -> $name {
                match text {
                    $($text => $name::$item,)+
                    text => $name::Other(text.into()),
                }
            }
        }
    };
}

numbered! {
    BondKind {
        #[default]
        Single = 1,
        Double = 2,
        Triple = 3,
        Aromatic = 4,
        SingleOrDouble = 5,
        SingleOrAromatic = 6,
        DoubleOrAromatic = 7,
        Any = 8,
        Dative = 9,
        Hydrogen = 10,
    }
}

numbered! {
    /// How a bond leaves the plane, seen from its first atom.
    BondStereo {
        #[default]
        None = 0,
        Up = 1,
        CisTrans = 3,
        Either = 4,
        Down = 6,
    }
}

numbered! {
    /// Where a query wants a bond to be.
    BondTopology {
        #[default]
        Either = 0,
        Ring = 1,
        Chain = 2,
    }
}

numbered! {
    Radical {
        #[default]
        None = 0,
        Singlet = 1,
        Doublet = 2,
        Triplet = 3,
    }
}

impl Radical {
    pub fn electrons(self) -> i32 {
        match self {
            Radical::Doublet => 1,
            Radical::Singlet | Radical::Triplet => 2,
            Radical::None | Radical::Other(_) => 0,
        }
    }
}

numbered! {
    /// What a reaction does to a stereocenter.
    Inversion {
        #[default]
        None = 0,
        Inverts = 1,
        Retains = 2,
    }
}

named! {
    SGroupKind {
        #[default]
        Generic = "GEN",
        Data = "DAT",
        Multiple = "MUL",
        /// A repeating unit of a polymer.
        Sru = "SRU",
        Copolymer = "COP",
        Superatom = "SUP",
        QueryComponent = "queryComponent",
        NucleotideComponent = "nucleotideComponent",
    }
}

named! {
    ArrowMode {
        #[default]
        OpenAngle = "open-angle",
        FilledTriangle = "filled-triangle",
        FilledBow = "filled-bow",
        DashedOpenAngle = "dashed-open-angle",
        Failed = "failed",
        Retrosynthetic = "retrosynthetic",
        BothEndsFilledTriangle = "both-ends-filled-triangle",
        EquilibriumFilledTriangle = "equilibrium-filled-triangle",
        EquilibriumFilledHalfBow = "equilibrium-filled-half-bow",
        EquilibriumOpenAngle = "equilibrium-open-angle",
        UnbalancedFilledHalfBow = "unbalanced-equilibrium-filled-half-bow",
        UnbalancedOpenHalfAngle = "unbalanced-equilibrium-open-half-angle",
        UnbalancedLargeFilledHalfBow = "unbalanced-equilibrium-large-filled-half-bow",
        UnbalancedFilledHalfTriangle = "unbalanced-equilibrium-filled-half-triangle",
        ArcFilledBow = "elliptical-arc-arrow-filled-bow",
        ArcFilledTriangle = "elliptical-arc-arrow-filled-triangle",
        ArcOpenAngle = "elliptical-arc-arrow-open-angle",
        ArcOpenHalfAngle = "elliptical-arc-arrow-open-half-angle",
    }
}

impl ArrowMode {
    /// Whether the arrow is bent, and so has a height.
    pub fn is_arc(&self) -> bool {
        use ArrowMode::{ArcFilledBow, ArcFilledTriangle, ArcOpenAngle, ArcOpenHalfAngle};
        matches!(self, ArcFilledBow | ArcFilledTriangle | ArcOpenAngle | ArcOpenHalfAngle)
    }
}

/// There is no `Other` here: a shape of any other kind is left out when reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeMode {
    Ellipse,
    Rectangle,
    Line,
}

impl ShapeMode {
    pub fn named(name: &str) -> Option<ShapeMode> {
        Some(match name {
            "ellipse" => ShapeMode::Ellipse,
            "rectangle" => ShapeMode::Rectangle,
            "line" => ShapeMode::Line,
            _ => return None,
        })
    }
    pub fn as_str(self) -> &'static str {
        match self {
            ShapeMode::Ellipse => "ellipse",
            ShapeMode::Rectangle => "rectangle",
            ShapeMode::Line => "line",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_and_name_comes_back_as_it_was() {
        for n in 0..=u8::MAX {
            assert_eq!(BondKind::from(n).number(), n);
            assert_eq!(BondStereo::from(n).number(), n);
            assert_eq!(BondTopology::from(n).number(), n);
            assert_eq!(Radical::from(n).number(), n);
            assert_eq!(Inversion::from(n).number(), n);
        }
        for name in ["GEN", "SUP", "queryComponent", "MIX", "sup", ""] {
            assert_eq!(SGroupKind::from(name).as_str(), name);
        }
        for name in ["open-angle", "elliptical-arc-arrow-filled-bow", "new-in-ketcher-4"] {
            assert_eq!(ArrowMode::from(name).as_str(), name);
        }
    }
}
