//! Calls to the real library. Skipped, loudly, when it is not there: run
//! `scripts/fetch-engine.py` first.

use ketcher_core::{edit, ket, model::*};
use ketcher_indigo::{Action, Engine, Format, Input};

fn engine() -> Option<Engine> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../engine");
    if !dir.exists() {
        eprintln!("SKIPPED: no engine; run scripts/fetch-engine.py");
        return None;
    }
    Some(Engine::load(&dir).expect("the engine loads"))
}

const CAFFEINE: &str = "CN1C=NC2=C1C(=O)N(C(=O)N2C)C";

#[test]
fn caffeine_in_and_out() {
    let Some(e) = engine() else { return };
    let to = |f| e.convert(CAFFEINE, Input::Auto, f, &[]).unwrap();
    assert_eq!(to(Format::InChIKey), "RYYVLZVUVIJVGH-UHFFFAOYSA-N");
    let k = to(Format::Ket);
    let s = ket::read(&k).expect("our reader takes Indigo's KET");
    assert_eq!((s.atoms.len(), s.bonds.len()), (14, 15));
    let back = e.convert(&ket::write(&s), Input::Auto, Format::InChIKey, &[]);
    assert_eq!(back.unwrap(), "RYYVLZVUVIJVGH-UHFFFAOYSA-N");
    use Format::*;
    for f in [
        MolV2000,
        MolV3000,
        Smiles,
        CanonicalSmiles,
        ExtendedSmiles,
        Smarts,
        InChI,
        InChIAux,
        Cml,
        Cdxml,
        CdxBase64,
        SdfV2000,
        SdfV3000,
    ] {
        let text = to(f);
        assert!(!text.trim().is_empty(), "{f:?}");
        if !matches!(f, CdxBase64 | Smarts | InChIAux) {
            let again = e.convert(&text, Input::Auto, InChIKey, &[]);
            assert_eq!(again.unwrap(), "RYYVLZVUVIJVGH-UHFFFAOYSA-N", "{f:?}");
        }
    }
}

#[test]
fn transforms() {
    let Some(e) = engine() else { return };
    let k = e.convert("c1ccccc1", Input::Auto, Format::Ket, &[]).unwrap();
    let kinds =
        |k: &str, kind| ket::read(k).unwrap().bonds.values().filter(|b| b.kind == kind).count();
    assert_eq!(kinds(&k, BondKind::Aromatic), 6);
    let d = e.transform(&k, &Action::Dearomatize, &[]).unwrap();
    assert_eq!(kinds(&d, BondKind::Double), 3);
    let a = e.transform(&d, &Action::Aromatize, &[]).unwrap();
    assert_eq!(kinds(&a, BondKind::Aromatic), 6);
    let h = e.transform(&k, &Action::ToggleHydrogens, &[]).unwrap();
    assert_eq!(ket::read(&h).unwrap().atoms.len(), 12);
    for action in [Action::Layout, Action::Clean(vec![]), Action::Clean(vec![0, 1, 2])] {
        let out = e.transform(&k, &action, &[]).unwrap();
        assert_eq!(ket::read(&out).unwrap().atoms.len(), 6, "{action:?}");
    }
    // SMILES has no coordinates, so it takes a layout to get the wedge.
    let ala = e.open("C[C@H](N)C(O)=O", Input::Auto, true, &[]).unwrap();
    let cip = ket::read(&e.transform(&ala, &Action::CalculateCip, &[]).unwrap()).unwrap();
    assert!(cip.atoms.values().any(|a| a.cip.as_deref() == Some("S")), "alanine is S");
}

#[test]
fn properties_checks_and_errors() {
    let Some(e) = engine() else { return };
    let k = e.convert(CAFFEINE, Input::Auto, Format::Ket, &[]).unwrap();
    let p = e.calculate(&k, &[]).unwrap();
    assert_eq!(p.formula, "C8 H10 N4 O2");
    assert!(p.weight.starts_with("194.19"), "{p:?}");
    let mut s = Struct::default();
    let c = s.add_atom(Atom::new("C", Default::default()));
    for i in 0..5 {
        let (sin, cos) = (f64::from(i) * 1.2566).sin_cos();
        let end = edit::End::New(Atom::new("C", ketcher_core::geom::v2(cos, sin)));
        s.add_bond(edit::End::Atom(c), end, &Bond::new(0, 0, BondKind::Single, BondStereo::None));
    }
    let report = e.check(&ket::write(&s), "valence", &[]).unwrap();
    assert!(report.contains("valence"), "{report}");
    assert!(e.convert("this is no molecule", Input::Auto, Format::Ket, &[]).is_err());
}

#[test]
fn reactions() {
    let Some(e) = engine() else { return };
    let k = e.convert("CCO>>CC=O", Input::Auto, Format::Ket, &[]).unwrap();
    let s = ket::read(&k).unwrap();
    assert_eq!((s.atoms.len(), s.arrows.len()), (6, 1));
    let p = e.calculate(&k, &[]).unwrap();
    assert_eq!(p.formula, "[C2 H6 O] > [C2 H4 O]");
    let mapped = e.transform(&k, &Action::Automap("discard".into()), &[]).unwrap();
    assert!(ket::read(&mapped).unwrap().atoms.values().any(|a| a.aam > 0));
    assert!(e.convert(&k, Input::Auto, Format::MolV2000, &[]).unwrap().starts_with("$RXN"));
    assert!(e.convert(&k, Input::Auto, Format::RdfV2000, &[]).unwrap().contains("$RDFILE"));
}

#[test]
fn macromolecule_properties() {
    let Some(mut e) = engine() else { return };
    let library = std::fs::read_to_string("../core/data/monomers.ket").unwrap();
    e.set_monomers(&library);
    let helm = "RNA1{R(A)P.R(C)P.R(G)P.R(U)}|PEPTIDE1{A.C.D}$$$$V2.0";
    let ket = e.open(helm, Input::Helm, false, &[]).unwrap();
    let json = e.macro_properties(&ket, 0.14, 2e-7, &[]).unwrap();
    println!("{json}");
    assert!(json.contains("mass"), "{json}");
}

#[test]
fn monomers_expand_to_atoms() {
    let Some(mut e) = engine() else { return };
    let library = std::fs::read_to_string("../core/data/monomers.ket").unwrap();
    e.set_monomers(&library);
    let ket = e.open("PEPTIDE1{A.C}$$$$V2.0", Input::Helm, false, &[]).unwrap();
    let out = e.transform(&ket, &Action::ExpandMonomers, &[]).unwrap();
    let before = ket::read(&ket).unwrap();
    let after = ket::read(&out).unwrap();
    println!("monomers {} -> {}", before.monomers.len(), after.monomers.len());
    println!("atoms {} -> {}", before.atoms.len(), after.atoms.len());
    println!(
        "sgroups {:?}",
        after
            .sgroups
            .values()
            .map(|g| (g.kind.clone(), g.name.clone(), g.expanded, g.atoms.len()))
            .collect::<Vec<_>>()
    );
    println!("--- ket out ---\n{}", &out[..out.len().min(900)]);
    let mol = e.convert(&out, Input::Auto, ketcher_indigo::Format::MolV3000, &[]).unwrap();
    println!("--- molfile head ---\n{}", mol.lines().take(12).collect::<Vec<_>>().join("\n"));
    let direct = e.convert(&ket, Input::Auto, ketcher_indigo::Format::MolV3000, &[]).unwrap();
    println!(
        "--- without expanding ---\n{}",
        direct.lines().take(12).collect::<Vec<_>>().join("\n")
    );
}

/// These crash Indigo itself.
#[test]
fn words_and_open_rings_are_refused() {
    let Some(e) = engine() else { return };
    for text in ["oxacyclohexadecane", "18-crown-6", "S18-crown-6", "-hexaoxacyclooct9decane"] {
        let read = e.open(text, Input::Auto, true, &[]);
        assert!(matches!(read, Err(ketcher_indigo::Error::Word)), "{text}");
    }
    for text in ["1,2-x", "18-c", "S18-c", "C%12CC"] {
        let read = e.open(text, Input::Auto, true, &[]);
        assert!(matches!(read, Err(ketcher_indigo::Error::OpenRings)), "{text}");
    }
    for text in
        ["C1CC1", "C%12CC%12", "C1.C1", "[18F]C", "C1CC1>>C1CCC1", "CC |$;R1$|", "CCO ethanol"]
    {
        assert!(e.open(text, Input::Auto, true, &[]).is_ok(), "{text}");
    }
}
