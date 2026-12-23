//! Why a client call failed (ARCHITECTURE §3: every error a value).

use std::fmt;
use std::io;

#[derive(Debug)]
pub enum ClientError {
    Io(io::Error),
    /// The peer ended the stream.
    Eof,
    /// Nothing arrived within the budget; `waiting_for` names what.
    Idle {
        waiting_for: &'static str,
    },
    Tls(String),
    /// A frame the wire does not have, one above the bound, or a payload
    /// that does not decode.
    Frame(String),
    /// The server's ERROR.
    Refused {
        code: u16,
        hint: String,
        detail: String,
    },
    /// A frame out of order.
    Unexpected {
        wanted: &'static str,
        got: String,
    },
    /// A field missing or malformed in a frame the client could read.
    Field {
        frame: &'static str,
        field: &'static str,
    },
    Scram(String),
    /// SCRAM ended without the server's proof: the server is not verified.
    ServerNotVerified,
    /// What the caller asked for cannot be done as asked.
    Config(String),
    /// The host's PARAMS speak another version of the protocol — another
    /// major, or a minor above this client's: the frames would not mean the
    /// same on both sides (SPEC-02 §3, WPT-3.5).
    VersionMismatch {
        offered: u32,
        host: u32,
        said: String,
    },
}

impl ClientError {
    /// Whether the server refused it with this code.
    pub fn is_refused(&self, code: u16) -> bool {
        matches!(self, Self::Refused { code: found, .. } if *found == code)
    }
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "the socket: {e}"),
            Self::Eof => write!(f, "the server ended the stream"),
            Self::Idle { waiting_for } => {
                write!(f, "nothing arrived for {waiting_for} within the budget")
            }
            Self::Tls(reason) => write!(f, "tls: {reason}"),
            Self::Frame(reason) => write!(f, "a frame: {reason}"),
            Self::Refused { code, hint, detail } => {
                write!(f, "{code:#06x}: {hint}")?;
                if detail.is_empty() {
                    Ok(())
                } else {
                    write!(f, " — {detail}")
                }
            }
            Self::Unexpected { wanted, got } => {
                write!(f, "expected {wanted}, got {got}")
            }
            Self::Field { frame, field } => {
                write!(f, "{frame}: the field `{field}` is missing or malformed")
            }
            Self::Scram(reason) => write!(f, "scram: {reason}"),
            Self::ServerNotVerified => {
                write!(f, "scram: the server sent no proof — it is not verified")
            }
            Self::Config(reason) => write!(f, "cannot connect: {reason}"),
            Self::VersionMismatch { offered, host, .. } => write!(
                f,
                "VERSION_MISMATCH: the host speaks protocol {}.{}; this client speaks {}.{}",
                host >> 16,
                host & 0xFFFF,
                offered >> 16,
                offered & 0xFFFF
            ),
        }
    }
}

impl std::error::Error for ClientError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for ClientError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<icelatte_wire::frame::FrameError> for ClientError {
    fn from(e: icelatte_wire::frame::FrameError) -> Self {
        Self::Frame(e.to_string())
    }
}

/// A reply the wire crate's own codec could not read — a field missing or
/// malformed, named by it.
impl From<icelatte_wire::commands::CommandError> for ClientError {
    fn from(e: icelatte_wire::commands::CommandError) -> Self {
        Self::Frame(format!("a reply: {} ({})", e.detail, e.hint))
    }
}

impl From<icelatte_wire::tlv::TlvError> for ClientError {
    fn from(e: icelatte_wire::tlv::TlvError) -> Self {
        Self::Frame(format!("the payload does not decode as TLV: {e}"))
    }
}

impl From<icelatte_wire::tls::TlsError> for ClientError {
    fn from(e: icelatte_wire::tls::TlsError) -> Self {
        Self::Tls(e.to_string())
    }
}
