//! EPAM's Indigo chemistry library, loaded at run time and called the way
//! Ketcher's own wrapper (`indigo-ketcher.cpp`) calls it: structures go in and
//! out as text, and every call has a session of its own.

use std::ffi::{CStr, CString, c_char, c_double, c_float, c_int};
use std::path::{Path, PathBuf};

use libloading::Library;

pub type Result<T> = std::result::Result<T, Error>;

/// Why something did not work.
#[derive(Debug)]
pub enum Error {
    /// The library, by its file name, is in none of the places it could be.
    NotFound(String),
    /// The library is there but cannot be loaded.
    Load(PathBuf, libloading::Error),
    /// The library lacks a function: it is of another version.
    Function(libloading::Error),
    /// What Indigo itself says about it.
    Refused(String),
    ZeroByte,
    NothingToRead,
    /// Plain words, which are no structure.
    Word,
    /// A ring bond in SMILES that leads nowhere.
    OpenRings,
    /// Nothing can be calculated while parts are left open.
    RGroups,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::NotFound(file) => write!(f, "{file} was not found"),
            Error::Load(path, e) => write!(f, "{}: {e}", path.display()),
            Error::Function(e) => write!(f, "{e}"),
            Error::Refused(why) => write!(f, "{why}"),
            Error::ZeroByte => write!(f, "The text contains a zero byte"),
            Error::NothingToRead => write!(f, "Nothing to read"),
            Error::Word => write!(f, "These are words, and no structure"),
            Error::OpenRings => write!(f, "This is no SMILES: a ring is opened and not closed"),
            Error::RGroups => write!(f, "Cannot calculate properties for RGroups"),
        }
    }
}

impl std::error::Error for Error {}

/// Indigo settings, by Indigo's names.
pub type Settings = [(String, String)];

macro_rules! api {
    ($($lib:ident { $($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)* })*) => {
        #[allow(non_snake_case)]
        struct Api { $($($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*)* }
        impl Api {
            /// # Safety
            /// The libraries must be Indigo's, and must outlive the result.
            unsafe fn load($($lib: &Library),*) -> Result<Api> {
                Ok(Api { $($($name: {
                    let symbol = concat!(stringify!($name), "\0").as_bytes();
                    // SAFETY: the types are those in Indigo's headers.
                    *unsafe { $lib.get(symbol) }.map_err(Error::Function)?
                },)*)* })
            }
        }
    };
}

type Text = *const c_char;

api! {
    base {
        indigoVersion: fn() -> Text;
        indigoAllocSessionId: fn() -> u64;
        indigoSetSessionId: fn(u64);
        indigoReleaseSessionId: fn(u64);
        indigoGetLastError: fn() -> Text;
        indigoSetOption: fn(Text, Text) -> c_int;
        indigoFree: fn(c_int) -> c_int;
        indigoLoadMonomerLibraryFromString: fn(Text) -> c_int;
        indigoLoadMoleculeWithLibFromBuffer: fn(Text, c_int, c_int) -> c_int;
        indigoLoadReactionWithLibFromBuffer: fn(Text, c_int, c_int) -> c_int;
        indigoLoadQueryMoleculeWithLibFromBuffer: fn(Text, c_int, c_int) -> c_int;
        indigoLoadQueryReactionWithLibFromBuffer: fn(Text, c_int, c_int) -> c_int;
        indigoLoadKetDocumentFromBuffer: fn(Text, c_int) -> c_int;
        indigoLoadSmartsFromBuffer: fn(Text, c_int) -> c_int;
        indigoLoadReactionSmartsFromBuffer: fn(Text, c_int) -> c_int;
        indigoLoadSequenceFromString: fn(Text, Text, c_int) -> c_int;
        indigoLoadFastaFromString: fn(Text, Text, c_int) -> c_int;
        indigoLoadIdtFromString: fn(Text, c_int) -> c_int;
        indigoLoadHelmFromString: fn(Text, c_int) -> c_int;
        indigoLoadBilnFromString: fn(Text, c_int) -> c_int;
        indigoLoadAxoLabsFromString: fn(Text, c_int) -> c_int;
        indigoJson: fn(c_int) -> Text;
        indigoMolfile: fn(c_int) -> Text;
        indigoRxnfile: fn(c_int) -> Text;
        indigoSmiles: fn(c_int) -> Text;
        indigoCanonicalSmiles: fn(c_int) -> Text;
        indigoSmarts: fn(c_int) -> Text;
        indigoCml: fn(c_int) -> Text;
        indigoCdxml: fn(c_int) -> Text;
        indigoCdxBase64: fn(c_int) -> Text;
        indigoFragmentedSdf: fn(c_int) -> Text;
        indigoSequence: fn(c_int, c_int) -> Text;
        indigoSequence3Letter: fn(c_int, c_int) -> Text;
        indigoFasta: fn(c_int, c_int) -> Text;
        indigoIdt: fn(c_int, c_int) -> Text;
        indigoHelm: fn(c_int, c_int) -> Text;
        indigoBiln: fn(c_int, c_int) -> Text;
        indigoAxoLabs: fn(c_int, c_int) -> Text;
        indigoWriteBuffer: fn() -> c_int;
        indigoToString: fn(c_int) -> Text;
        indigoRdfHeader: fn(c_int) -> c_int;
        indigoRdfAppend: fn(c_int, c_int) -> c_int;
        indigoIterateReactions: fn(c_int) -> c_int;
        indigoIterateMolecules: fn(c_int) -> c_int;
        indigoIterateReactants: fn(c_int) -> c_int;
        indigoIterateProducts: fn(c_int) -> c_int;
        indigoCountReactants: fn(c_int) -> c_int;
        indigoCountProducts: fn(c_int) -> c_int;
        indigoNext: fn(c_int) -> c_int;
        indigoClone: fn(c_int) -> c_int;
        indigoLayout: fn(c_int) -> c_int;
        indigoClean2d: fn(c_int) -> c_int;
        indigoGetSubmolecule: fn(c_int, c_int, *mut c_int) -> c_int;
        indigoAromatize: fn(c_int) -> c_int;
        indigoDearomatize: fn(c_int) -> c_int;
        indigoAutomap: fn(c_int, Text) -> c_int;
        indigoFoldUnfoldHydrogens: fn(c_int) -> c_int;
        indigoExpandMonomers: fn(c_int) -> c_int;
        indigoMacroProperties: fn(c_int, c_float, c_float) -> Text;
        indigoCheckObj: fn(c_int, Text) -> Text;
        indigoCountComponents: fn(c_int) -> c_int;
        indigoComponent: fn(c_int, c_int) -> c_int;
        indigoCountRGroups: fn(c_int) -> c_int;
        indigoCountAttachmentPoints: fn(c_int) -> c_int;
        indigoMolecularWeight: fn(c_int) -> c_double;
        indigoMostAbundantMass: fn(c_int) -> c_double;
        indigoMonoisotopicMass: fn(c_int) -> c_double;
        indigoMassComposition: fn(c_int) -> Text;
        indigoGrossFormula: fn(c_int) -> c_int;
    }
    inchi {
        indigoInchiInit: fn(u64) -> c_int;
        indigoInchiDispose: fn(u64) -> c_int;
        indigoInchiLoadMolecule: fn(Text) -> c_int;
        indigoInchiGetInchi: fn(c_int) -> Text;
        indigoInchiGetInchiKey: fn(Text) -> Text;
        indigoInchiGetAuxInfo: fn() -> Text;
    }
}

/// What can be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Ket,
    MolV2000,
    MolV3000,
    Smiles,
    CanonicalSmiles,
    ExtendedSmiles,
    Smarts,
    InChI,
    InChIAux,
    InChIKey,
    Cml,
    Cdxml,
    CdxBase64,
    SdfV2000,
    SdfV3000,
    RdfV2000,
    RdfV3000,
    Sequence,
    Sequence3Letter,
    Fasta,
    Idt,
    Helm,
    Biln,
    AxoLabs,
}

impl Format {
    /// Formats of whole polymers, made from the document and not from atoms.
    pub fn is_sequence(self) -> bool {
        use Format::*;
        matches!(self, Sequence | Sequence3Letter | Fasta | Idt | Helm | Biln | AxoLabs)
    }
}

/// What the text to read is, for the formats that cannot be told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Input {
    #[default]
    Auto,
    Smarts,
    /// "PEPTIDE", "PEPTIDE-3-LETTER", "RNA" or "DNA".
    Sequence(&'static str),
    Fasta(&'static str),
    Idt,
    Helm,
    Biln,
    AxoLabs,
}

/// What to do to a structure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Layout,
    /// Tidy coordinates; of these atoms only, if any are given.
    Clean(Vec<i32>),
    Aromatize,
    Dearomatize,
    CalculateCip,
    /// Add hydrogens as atoms, or fold them in again.
    ToggleHydrogens,
    /// "discard", "keep", "alter" or "clear".
    Automap(String),
    ExpandMonomers,
}

/// The values in Ketcher's "Calculated Values" window. Several molecules are
/// separated by semicolons, the two sides of a reaction by " > ".
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Properties {
    pub formula: String,
    pub weight: String,
    pub monoisotopic_mass: String,
    pub most_abundant_mass: String,
    pub composition: String,
}

pub struct Engine {
    api: Api,
    monomers: String,
    // Kept last: the functions above live in these.
    _inchi: Library,
    _base: Library,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Engine({})", self.version())
    }
}

impl Engine {
    /// Folders to look in: `KETCHER_ENGINE`, beside the program, and `engine`
    /// up the tree from it, where the fetch script puts the library.
    pub fn places() -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> =
            std::env::var_os("KETCHER_ENGINE").map(Into::into).into_iter().collect();
        let exe = std::env::current_exe().and_then(|p| p.canonicalize());
        if let Some(dir) = exe.as_deref().ok().and_then(Path::parent) {
            out.extend([
                dir.to_path_buf(),
                dir.join("../lib/ketcher-rust"),
                dir.join("../Frameworks"),
            ]);
            out.extend(dir.ancestors().take(5).map(|d| d.join("engine")));
        }
        out
    }

    pub fn find() -> Result<Engine> {
        let file = libloading::library_filename("indigo");
        let places = Engine::places();
        match places.iter().find(|d| d.join(&file).is_file()) {
            Some(dir) => Engine::load(dir),
            None => Err(Error::NotFound(file.to_string_lossy().into_owned())),
        }
    }

    pub fn load(dir: &Path) -> Result<Engine> {
        let open = |name: &str| {
            let path = dir.join(libloading::library_filename(name));
            // SAFETY: Indigo's initializers have no requirements.
            unsafe { Library::new(&path) }.map_err(|e| Error::Load(path, e))
        };
        // The InChI part needs the main one, so that has to be there first.
        let base = open("indigo")?;
        let inchi = open("indigo-inchi")?;
        // SAFETY: both are kept in the engine, next to the functions.
        let api = unsafe { Api::load(&base, &inchi)? };
        Ok(Engine { api, monomers: r#"{"root":{}}"#.into(), _inchi: inchi, _base: base })
    }

    /// Use a monomer library, in KET, for reading and writing sequences.
    pub fn set_monomers(&mut self, ket: &str) {
        self.monomers = ket.into();
    }

    pub fn version(&self) -> String {
        // SAFETY: returns a static string.
        unsafe { own((self.api.indigoVersion)()) }.unwrap_or_default()
    }

    /// Read a structure in any format and write it in another.
    pub fn convert(&self, data: &str, from: Input, to: Format, set: &Settings) -> Result<String> {
        let s = Session::new(self, set)?;
        let library = s.library()?;
        let query = to == Format::Smarts;
        let object = s.read(data, from, library, query, to.is_sequence())?;
        s.write(&object, to, library)
    }

    /// Read a structure as KET, laying it out if its format has no coordinates.
    pub fn open(&self, data: &str, from: Input, layout: bool, set: &Settings) -> Result<String> {
        let s = Session::new(self, set)?;
        let library = s.library()?;
        let object = s.read(data, from, library, false, false)?;
        if layout {
            // SAFETY: the object belongs to the session, which is current.
            s.check(unsafe { (self.api.indigoLayout)(object.id) })?;
        }
        s.write(&object, Format::Ket, library)
    }

    /// Change a structure. Takes and returns KET.
    pub fn transform(&self, ket: &str, action: &Action, set: &Settings) -> Result<String> {
        let s = Session::new(self, set)?;
        let a = &self.api;
        if *action == Action::CalculateCip {
            s.option("json-saving-add-stereo-desc", "true")?;
        }
        let expand = *action == Action::ExpandMonomers;
        let library = s.library()?;
        let object = s.read(ket, Input::Auto, library, false, expand)?;
        let id = object.id;
        // SAFETY: the object belongs to the session, which is current.
        unsafe {
            match action {
                Action::Layout => s.check((a.indigoLayout)(id))?,
                Action::Clean(atoms) if atoms.is_empty() => s.check((a.indigoClean2d)(id))?,
                Action::Clean(atoms) => {
                    let mut atoms = atoms.clone();
                    let n = atoms.len() as c_int;
                    let part = s.hold((a.indigoGetSubmolecule)(id, n, atoms.as_mut_ptr()))?;
                    s.check((a.indigoClean2d)(part.id))?
                }
                Action::Aromatize => s.check((a.indigoAromatize)(id))?,
                Action::Dearomatize => s.check((a.indigoDearomatize)(id))?,
                Action::ToggleHydrogens => s.check((a.indigoFoldUnfoldHydrogens)(id))?,
                Action::Automap(mode) => s.check((a.indigoAutomap)(id, c(mode)?.as_ptr()))?,
                Action::ExpandMonomers => s.check((a.indigoExpandMonomers)(id))?,
                Action::CalculateCip => 0,
            };
        }
        s.write(&object, Format::Ket, library)
    }

    /// Look for mistakes. `what` lists checks by Indigo's names, separated by
    /// semicolons. Returns Indigo's JSON.
    pub fn check(&self, ket: &str, what: &str, set: &Settings) -> Result<String> {
        let s = Session::new(self, set)?;
        let object = s.read(ket, Input::Auto, -1, false, false)?;
        // SAFETY: as above.
        s.text(unsafe { (self.api.indigoCheckObj)(object.id, c(what)?.as_ptr()) })
    }

    /// What Indigo works out about a macromolecule: its JSON, chain by chain.
    /// The two concentrations, of unipositive ions and of the oligonucleotide
    /// itself, are in moles per liter and tell the melting point.
    pub fn macro_properties(
        &self,
        ket: &str,
        upc: f64,
        nac: f64,
        set: &Settings,
    ) -> Result<String> {
        let s = Session::new(self, set)?;
        let object = s.read(ket, Input::Auto, -1, false, false)?;
        // SAFETY: the object is this session's, and the library outlives it.
        let text =
            unsafe { (self.api.indigoMacroProperties)(object.id, upc as c_float, nac as c_float) };
        s.text(text)
    }

    pub fn calculate(&self, ket: &str, set: &Settings) -> Result<Properties> {
        let s = Session::new(self, set)?;
        let object = s.read(ket, Input::Auto, -1, false, false)?;
        if !object.reaction {
            return s.properties_of(object.id);
        }
        let (a, id) = (&self.api, object.id);
        // SAFETY: as above.
        unsafe {
            if s.check((a.indigoCountReactants)(id))? + s.check((a.indigoCountProducts)(id))? == 0 {
                return Ok(join(&s.each((a.indigoIterateMolecules)(id))?, "; ", false));
            }
            let left = s.each((a.indigoIterateReactants)(id))?;
            let right = s.each((a.indigoIterateProducts)(id))?;
            let both = !left.is_empty() && !right.is_empty();
            let sides: Vec<Properties> = [left, right]
                .iter()
                .filter(|side| !side.is_empty())
                .map(|side| join(side, "+", both || side.len() > 1))
                .collect();
            Ok(join(&sides, " > ", false))
        }
    }
}

fn join(parts: &[Properties], with: &str, brackets: bool) -> Properties {
    let get = |f: fn(&Properties) -> &String| {
        let parts = parts.iter().map(f);
        let parts = parts.map(|p| if brackets { format!("[{p}]") } else { p.clone() });
        parts.collect::<Vec<_>>().join(with)
    };
    Properties {
        formula: get(|p| &p.formula),
        weight: get(|p| &p.weight),
        monoisotopic_mass: get(|p| &p.monoisotopic_mass),
        most_abundant_mass: get(|p| &p.most_abundant_mass),
        composition: get(|p| &p.composition),
    }
}

fn c(text: &str) -> Result<CString> {
    CString::new(text).map_err(|_| Error::ZeroByte)
}

/// Copy a string Indigo owns.
///
/// # Safety
/// `p` must be null or a zero-terminated string.
unsafe fn own(p: Text) -> Option<String> {
    // SAFETY: promised by the caller.
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

/// One call's worth of Indigo state. Sessions are per thread, and this is not
/// sent between threads.
struct Session<'a> {
    engine: &'a Engine,
    id: u64,
    _here: std::marker::PhantomData<*const ()>,
}

/// An Indigo object, freed when dropped.
struct Object<'a> {
    api: &'a Api,
    id: c_int,
    reaction: bool,
}

/// What is SMILES in this text, if it can be SMILES at all.
fn smiles_part(text: &str) -> Option<&str> {
    let text = text.trim();
    let others = ["InChI", "AuxInfo", "VmpD", "{", "<", "$", ">"];
    let is_other = text.contains('\n') || others.iter().any(|o| text.starts_with(o));
    text.split_whitespace().next().filter(|_| !is_other)
}

/// Whether there is a word in this that no SMILES has. Indigo reads a few names,
/// and crashes on others, such as `oxacyclohexadecane`.
fn has_word(text: &str) -> bool {
    let mut words = text.split(|c: char| !c.is_ascii_lowercase());
    words.any(|w| w.len() > 3 && w.contains(|c| !"bcnops".contains(c)))
}

/// Whether a ring is left open, or opened before there is an atom. Indigo
/// crashes on some of those, such as `S18-c`.
fn has_open_rings(text: &str) -> bool {
    let mut open = std::collections::BTreeSet::new();
    let (mut depth, mut is_first) = (0, true);
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        let ring = match c {
            '[' => {
                depth += 1;
                is_first = false;
                continue;
            }
            ']' => {
                depth -= 1;
                continue;
            }
            _ if depth > 0 => continue,
            '%' => {
                let mut two = || rest.next_if(char::is_ascii_digit);
                let (a, b) = (two(), two());
                a.zip(b).map(|(a, b)| format!("{a}{b}"))
            }
            '0'..='9' => Some(format!("0{c}")),
            _ => {
                is_first &= !(c.is_ascii_alphabetic() || c == '*');
                continue;
            }
        };
        let Some(ring) = ring else { continue };
        if is_first {
            return true;
        }
        if !open.remove(&ring) {
            open.insert(ring);
        }
    }
    !open.is_empty()
}

impl Drop for Object<'_> {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and its session is still current.
        unsafe { (self.api.indigoFree)(self.id) };
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        // SAFETY: the session was made in `new`.
        unsafe {
            (self.engine.api.indigoInchiDispose)(self.id);
            (self.engine.api.indigoReleaseSessionId)(self.id);
        }
    }
}

impl<'a> Session<'a> {
    fn new(engine: &'a Engine, set: &Settings) -> Result<Session<'a>> {
        // SAFETY: the calls Indigo documents for starting a session.
        let id = unsafe { (engine.api.indigoAllocSessionId)() };
        unsafe { (engine.api.indigoSetSessionId)(id) };
        let s = Session { engine, id, _here: std::marker::PhantomData };
        // SAFETY: as above.
        s.check(unsafe { (engine.api.indigoInchiInit)(id) })?;
        for (name, value) in set {
            s.option(name, value)?;
        }
        Ok(s)
    }

    fn error(&self) -> String {
        // SAFETY: returns a string that lives until the next call.
        let text = unsafe { own((self.engine.api.indigoGetLastError)()) };
        text.filter(|t| !t.is_empty()).unwrap_or_else(|| "Unknown error".into())
    }
    fn check(&self, code: c_int) -> Result<c_int> {
        if code < 0 { Err(Error::Refused(self.error())) } else { Ok(code) }
    }
    fn text(&self, p: Text) -> Result<String> {
        // SAFETY: only called on what Indigo just returned.
        unsafe { own(p) }.ok_or_else(|| Error::Refused(self.error()))
    }
    fn hold(&self, id: c_int) -> Result<Object<'a>> {
        self.check(id).map(|id| Object { api: &self.engine.api, id, reaction: false })
    }
    fn option(&self, name: &str, value: &str) -> Result<()> {
        // SAFETY: two valid strings.
        self.check(unsafe {
            (self.engine.api.indigoSetOption)(c(name)?.as_ptr(), c(value)?.as_ptr())
        })?;
        Ok(())
    }
    fn library(&self) -> Result<c_int> {
        let text = c(&self.engine.monomers)?;
        // SAFETY: a valid string. The object goes with the session.
        self.check(unsafe { (self.engine.api.indigoLoadMonomerLibraryFromString)(text.as_ptr()) })
    }

    fn read(
        &self,
        data: &str,
        input: Input,
        library: c_int,
        query: bool,
        document: bool,
    ) -> Result<Object<'a>> {
        if matches!(input, Input::Auto | Input::Smarts)
            && let Some(line) = smiles_part(data)
        {
            if has_word(line) {
                return Err(Error::Word);
            }
            if has_open_rings(line) {
                return Err(Error::OpenRings);
            }
        }
        let a = &self.engine.api;
        let text = c(data)?;
        let (p, n) = (text.as_ptr(), data.len() as c_int);
        let mut first = None;
        let mut attempt = |id: c_int, reaction: bool| match self.check(id) {
            Ok(id) => Some(Object { api: a, id, reaction }),
            Err(e) => {
                // The first complaint is about the likeliest reading of the text.
                first.get_or_insert(e);
                None
            }
        };
        macro_rules! attempts {
            ($($call:expr, $reaction:expr;)*) => {
                {$(if let Some(o) = attempt($call, $reaction) { return Ok(o); })*}
            };
        }
        // SAFETY: the buffer is valid for its length, and zero-terminated.
        unsafe {
            match input {
                Input::Smarts => attempts! {
                    (a.indigoLoadSmartsFromBuffer)(p, n), false;
                    (a.indigoLoadReactionSmartsFromBuffer)(p, n), true;
                },
                Input::Sequence(kind) => attempts! {
                    (a.indigoLoadSequenceFromString)(p, c(kind)?.as_ptr(), library), false;
                },
                Input::Fasta(kind) => attempts! {
                    (a.indigoLoadFastaFromString)(p, c(kind)?.as_ptr(), library), false;
                },
                Input::Idt => attempts! { (a.indigoLoadIdtFromString)(p, library), false; },
                Input::Helm => attempts! { (a.indigoLoadHelmFromString)(p, library), false; },
                Input::Biln => attempts! { (a.indigoLoadBilnFromString)(p, library), false; },
                Input::AxoLabs => attempts! { (a.indigoLoadAxoLabsFromString)(p, library), false; },
                Input::Auto => {
                    if data.starts_with("InChI") {
                        attempts! { (a.indigoInchiLoadMolecule)(p), false; }
                    }
                    if document {
                        attempts! { (a.indigoLoadKetDocumentFromBuffer)(p, n), false; }
                    }
                    if !query {
                        attempts! {
                            (a.indigoLoadMoleculeWithLibFromBuffer)(p, n, library), false;
                            (a.indigoLoadReactionWithLibFromBuffer)(p, n, library), true;
                        }
                    }
                    attempts! {
                        (a.indigoLoadQueryMoleculeWithLibFromBuffer)(p, n, library), false;
                        (a.indigoLoadQueryReactionWithLibFromBuffer)(p, n, library), true;
                    }
                }
            }
        }
        Err(first.unwrap_or(Error::NothingToRead))
    }

    fn write(&self, o: &Object, to: Format, library: c_int) -> Result<String> {
        let (a, id) = (&self.engine.api, o.id);
        match to {
            Format::MolV2000 | Format::SdfV2000 | Format::RdfV2000 => {
                self.option("molfile-saving-mode", "2000")?;
            }
            Format::MolV3000 | Format::SdfV3000 | Format::RdfV3000 => {
                self.option("molfile-saving-mode", "3000")?;
            }
            Format::ExtendedSmiles => self.option("smiles-saving-format", "chemaxon")?,
            Format::Smiles => self.option("smiles-saving-format", "daylight")?,
            _ => {}
        }
        // SAFETY: the object belongs to the session, which is current.
        unsafe {
            self.text(match to {
                Format::Ket => (a.indigoJson)(id),
                Format::MolV2000 | Format::MolV3000 if o.reaction => (a.indigoRxnfile)(id),
                Format::MolV2000 | Format::MolV3000 => (a.indigoMolfile)(id),
                Format::Smiles | Format::ExtendedSmiles => (a.indigoSmiles)(id),
                Format::CanonicalSmiles => (a.indigoCanonicalSmiles)(id),
                Format::Smarts => (a.indigoSmarts)(id),
                Format::Cml => (a.indigoCml)(id),
                Format::Cdxml => (a.indigoCdxml)(id),
                Format::CdxBase64 => (a.indigoCdxBase64)(id),
                Format::SdfV2000 | Format::SdfV3000 => (a.indigoFragmentedSdf)(id),
                Format::Sequence => (a.indigoSequence)(id, library),
                Format::Sequence3Letter => (a.indigoSequence3Letter)(id, library),
                Format::Fasta => (a.indigoFasta)(id, library),
                Format::Idt => (a.indigoIdt)(id, library),
                Format::Helm => (a.indigoHelm)(id, library),
                Format::Biln => (a.indigoBiln)(id, library),
                Format::AxoLabs => (a.indigoAxoLabs)(id, library),
                Format::InChI => (a.indigoInchiGetInchi)(id),
                Format::InChIAux => {
                    let inchi = self.text((a.indigoInchiGetInchi)(id))?;
                    let aux = self.text((a.indigoInchiGetAuxInfo)())?;
                    return Ok(format!("{inchi}\n{aux}"));
                }
                Format::InChIKey => {
                    let inchi = self.text((a.indigoInchiGetInchi)(id))?;
                    (a.indigoInchiGetInchiKey)(c(&inchi)?.as_ptr())
                }
                Format::RdfV2000 | Format::RdfV3000 => {
                    let buffer = self.hold((a.indigoWriteBuffer)())?;
                    let all = self.hold((a.indigoIterateReactions)(id))?;
                    self.check((a.indigoRdfHeader)(buffer.id))?;
                    loop {
                        let next = self.hold((a.indigoNext)(all.id))?;
                        if next.id == 0 {
                            break;
                        }
                        let copy = self.hold((a.indigoClone)(next.id))?;
                        self.check((a.indigoRdfAppend)(buffer.id, copy.id))?;
                    }
                    return self.text((a.indigoToString)(buffer.id));
                }
            })
        }
    }

    /// Properties of every molecule an iterator gives.
    fn each(&self, iterator: c_int) -> Result<Vec<Properties>> {
        let all = self.hold(iterator)?;
        let mut out = Vec::new();
        loop {
            // SAFETY: a valid iterator.
            let next = self.hold(unsafe { (self.engine.api.indigoNext)(all.id) })?;
            if next.id == 0 {
                return Ok(out);
            }
            out.push(self.properties_of(next.id)?);
        }
    }

    fn properties_of(&self, molecule: c_int) -> Result<Properties> {
        let a = &self.engine.api;
        let mass = |m: f64| {
            if m < 0.5 { self.error() } else { format!("{m:.7}") }
        };
        // SAFETY: valid handles of the current session.
        unsafe {
            if (a.indigoCountRGroups)(molecule) > 0 || (a.indigoCountAttachmentPoints)(molecule) > 0
            {
                return Err(Error::RGroups);
            }
            let mut parts = Vec::new();
            for i in 0..self.check((a.indigoCountComponents)(molecule))? {
                let part = self.hold((a.indigoComponent)(molecule, i))?;
                let part = self.hold((a.indigoClone)(part.id))?;
                parts.push(Properties {
                    weight: mass((a.indigoMolecularWeight)(part.id)),
                    most_abundant_mass: mass((a.indigoMostAbundantMass)(part.id)),
                    monoisotopic_mass: mass((a.indigoMonoisotopicMass)(part.id)),
                    composition: self
                        .text((a.indigoMassComposition)(part.id))
                        .unwrap_or_else(|e| e.to_string()),
                    formula: {
                        let formula = self.hold((a.indigoGrossFormula)(part.id))?;
                        self.text((a.indigoToString)(formula.id)).unwrap_or_else(|e| e.to_string())
                    },
                });
            }
            Ok(join(&parts, "; ", false))
        }
    }
}
