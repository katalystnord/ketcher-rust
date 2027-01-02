//! What can go wrong, kept as what it is until it is shown.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use ketcher_core::ket::KetError;
use ketcher_core::mol::MolError;
use ketcher_core::sk2::Sk2Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    /// Indigo could not do it.
    Engine(ketcher_indigo::Error),
    /// There is no Indigo to do it.
    NoEngine(Arc<ketcher_indigo::Error>),
    /// A job for Indigo came to grief in this program.
    Broken,
    Ket(KetError),
    Mol(MolError),
    Sk2(Sk2Error),
    File(PathBuf, std::io::Error),
    /// Not a settings file, and what is wrong with it if it is not even JSON.
    Settings(Option<serde_json::Error>),
    /// A chemical name, and the part of it that means nothing if that is known.
    Name(Option<String>),
    Slides(zip::result::ZipError),
    EmptyFile,
    EmptyCanvas,
    Image,
    Pdf,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Engine(e) => write!(f, "{e}"),
            Error::NoEngine(e) => write!(f, "This needs the Indigo library: {e}."),
            Error::Broken => write!(f, "Something went wrong in this program."),
            Error::Ket(e) => write!(f, "{e}"),
            Error::Mol(e) => write!(f, "{e}"),
            Error::Sk2(e) => write!(f, "{e}"),
            Error::File(path, e) => write!(f, "{}: {e}", path.display()),
            Error::Settings(Some(e)) => write!(f, "This is no settings file: {e}"),
            Error::Settings(None) => write!(f, "This is no settings file."),
            Error::Name(Some(part)) => write!(f, "This part of the name is not known: {part}"),
            Error::Name(None) => write!(f, "This name is not known, or could mean several things."),
            Error::Slides(_) => {
                write!(f, "It is not a PowerPoint file, or it is password protected.")
            }
            Error::EmptyFile => write!(f, "There is nothing in it."),
            Error::EmptyCanvas => write!(f, "There is nothing on the canvas."),
            Error::Image => write!(f, "The image could not be made."),
            Error::Pdf => write!(f, "The PDF could not be made."),
        }
    }
}

impl std::error::Error for Error {}

macro_rules! from {
    ($($kind:ident($of:ty);)*) => {
        $(impl From<$of> for Error {
            fn from(e: $of) -> Error {
                Error::$kind(e)
            }
        })*
    };
}

from! {
    Engine(ketcher_indigo::Error);
    Ket(KetError);
    Mol(MolError);
    Sk2(Sk2Error);
    Slides(zip::result::ZipError);
}
