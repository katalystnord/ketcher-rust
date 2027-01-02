//! Ketcher's icons, built into the program.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use egui::ImageSource;
use egui::load::Bytes;

macro_rules! icons {
    ($($name:literal)*) => {
        fn svg(name: &str) -> Option<(&'static str, &'static str)> {
            match name {
                $($name => Some((
                    concat!("bytes://ketcher/", $name, ".svg"),
                    include_str!(concat!("../assets/icons/", $name, ".svg")),
                )),)*
                _ => None,
            }
        }
    };
}

thread_local! {
    static WHITE: RefCell<HashMap<&'static str, Arc<[u8]>>> = RefCell::default();
}

/// Width and height of an icon as it was drawn.
pub fn size(name: &str) -> [f32; 2] {
    let view_box = svg(name).and_then(|(_, svg)| svg.split("viewBox=\"").nth(1));
    let numbers = view_box.and_then(|v| v.split('"').next()).unwrap_or_default();
    let numbers: Vec<f32> = numbers.split_whitespace().filter_map(|n| n.parse().ok()).collect();
    match numbers[..] {
        [_, _, w, h] if w > 0.0 && h > 0.0 => [w, h],
        _ => [1.0, 1.0],
    }
}

/// An icon in white, to be tinted.
pub fn icon(name: &str) -> Option<ImageSource<'static>> {
    let (uri, svg) = svg(name)?;
    let bytes = WHITE.with_borrow_mut(|all| {
        let white = || {
            let mut svg = svg.to_string();
            for ink in ["currentColor", "currentcolor", "#333333", "#231F20"] {
                svg = svg.replace(ink, "white");
            }
            svg.into_bytes().into()
        };
        all.entry(uri).or_insert_with(white).clone()
    });
    Some(ImageSource::Bytes { uri: uri.into(), bytes: Bytes::Shared(bytes) })
}

#[rustfmt::skip]
icons! {
    "3d"
    "optimize-3d"
    "haworth"
    "fischer"
    "open-chain"
    "turn-3d"
    "about"
    "add-image"
    "analyse"
    "any-atom"
    "arom"
    "bond-any"
    "bond-aromatic"
    "bond-crossed"
    "bond-dative"
    "bond-double"
    "bond-doublearomatic"
    "bond-down"
    "bond-haptic"
    "bond-hydrogen"
    "bond-single"
    "bond-singlearomatic"
    "bond-singledouble"
    "bond-triple"
    "bond-up"
    "bond-updown"
    "chain"
    "chevron"
    "charge-minus"
    "charge-plus"
    "check"
    "cip"
    "clean"
    "clear"
    "close"
    "copy"
    "copy-image"
    "copy-ket"
    "copy-mol"
    "cut"
    "dearom"
    "delete"
    "edit"
    "enhanced-stereo"
    "erase"
    "explicit-hydrogens"
    "extended-table"
    "fullscreen-enter"
    "help"
    "hand"
    "layout"
    "create-monomer"
    "flex-layout-mode"
    "macromolecules-mode"
    "snake-layout-mode"
    "sequence-layout-mode"
    "calculate-properties"
    "expand-monomers"
    "antisense-strand"
    "arrange-ring"
    "sugar"
    "base"
    "phosphate"
    "molecules-mode"
    "name"
    "open"
    "paste"
    "period-table"
    "reaction-arrow-both-ends-filled-triangle"
    "reaction-arrow-dashed-open-angle"
    "reaction-arrow-elliptical-arc-arrow-filled-bow"
    "reaction-arrow-elliptical-arc-arrow-filled-triangle"
    "reaction-arrow-elliptical-arc-arrow-open-angle"
    "reaction-arrow-elliptical-arc-arrow-open-half-angle"
    "reaction-arrow-equilibrium-filled-half-bow"
    "reaction-arrow-equilibrium-filled-triangle"
    "reaction-arrow-equilibrium-open-angle"
    "reaction-arrow-failed"
    "reaction-arrow-filled-bow"
    "reaction-arrow-filled-triangle"
    "reaction-arrow-multitail"
    "reaction-arrow-open-angle"
    "reaction-arrow-retrosynthetic"
    "reaction-arrow-unbalanced-equilibrium-filled-half-bow"
    "reaction-arrow-unbalanced-equilibrium-filled-half-triangle"
    "reaction-arrow-unbalanced-equilibrium-large-filled-half-bow"
    "reaction-arrow-unbalanced-equilibrium-open-half-angle"
    "reaction-automap"
    "reaction-map"
    "reaction-plus"
    "reaction-unmap"
    "redo"
    "rgroup-attpoints"
    "rgroup-fragment"
    "rgroup-label"
    "save"
    "search"
    "select-lasso"
    "select-rectangle"
    "select-structure"
    "settings"
    "sgroup"
    "sgroup-curly"
    "sgroup-round"
    "shape-ellipse"
    "shape-line"
    "shape-rectangle"
    "template-0"
    "template-1"
    "template-2"
    "template-3"
    "template-4"
    "template-5"
    "template-6"
    "template-7"
    "template-lib"
    "text"
    "text-bold"
    "text-italic"
    "text-subscript"
    "text-superscript"
    "transform-flip-h"
    "transform-flip-v"
    "undo"
    "zoom-in"
    "zoom-out"
}
