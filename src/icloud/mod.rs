//! Client for iCloud's Find My service.
//!
//! Apple has no public API for this. The requests are those of the icloud.com
//! website, so Apple may change them at any time.

mod find_my;
mod profiles;
mod session;
mod srp;

pub use find_my::{FindMy, Location, RemoteDevice, Status};
pub use profiles::{Profile, Profiles};
pub use session::{Phone, Session, SignIn, TwoFactor};

use std::{fmt, io};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    /// Not signed in, or the saved sign-in is no longer accepted
    SignInRequired,
    WrongPassword,
    WrongCode,
    /// The account needs attention on Apple's website first
    Account(String),
    /// The device does not offer the requested action
    Unsupported(&'static str),
    Http(ureq::Error),
    Io(io::Error),
    /// Apple answered with something unexpected
    Protocol(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::SignInRequired => {
                write!(f, "not signed in to iCloud; run `appled icloud auth login`")
            }
            Error::WrongPassword => {
                write!(f, "Apple did not accept this Apple Account and password")
            }
            Error::WrongCode => write!(f, "Apple did not accept the code"),
            Error::Account(message) => write!(f, "{message}"),
            Error::Unsupported(action) => write!(f, "this device does not support {action}"),
            Error::Http(err) => write!(f, "request to Apple failed: {err}"),
            Error::Io(err) => write!(f, "could not access the saved sign-in: {err}"),
            Error::Protocol(message) => write!(f, "unexpected answer from Apple: {message}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<ureq::Error> for Error {
    fn from(err: ureq::Error) -> Self {
        Error::Http(err)
    }
}

impl From<io::Error> for Error {
    fn from(err: io::Error) -> Self {
        Error::Io(err)
    }
}
