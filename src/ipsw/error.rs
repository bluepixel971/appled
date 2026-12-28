use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    /// The input cannot be a valid identifier or model number; nothing was sent.
    InvalidInput(String),
    /// The request failed: network, TLS, timeout or an HTTP error status.
    Http(ureq::Error),
    /// The API answered with a plain-text message. It does this with status 200,
    /// and uses the same text for unknown devices and for its own failures.
    Api(String),
    /// The API answered with JSON of an unexpected shape.
    Decode(serde_json::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidInput(input) => {
                write!(f, "{input:?} is not a valid identifier or model number")
            }
            Error::Http(err) => write!(f, "request to ipsw.me failed: {err}"),
            Error::Api(message) => write!(f, "ipsw.me answered: {message}"),
            Error::Decode(err) => write!(f, "unexpected response from ipsw.me: {err}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Http(err) => Some(err),
            Error::Decode(err) => Some(err),
            Error::InvalidInput(_) | Error::Api(_) => None,
        }
    }
}
