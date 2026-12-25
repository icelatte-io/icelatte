//! A node handle (SPEC-02 §12.64): how a frame names a node.
//!
//! A **request** names a node by a handle — `[u8 form][payload]`: `form = 0`
//! carries a reference, the UUID as 16 bytes; `form = 1` carries an address,
//! UTF-8, by the grammar of SPEC-02 §12.66. A **reply**, an event and a
//! column name a node by its reference alone — 16 bytes, no form byte. No
//! frame carries the slot.
//!
//! A handle is resolved to a reference at the boundary of every command, in
//! the session's context — the kernel's doing, never this crate's: the wire
//! decodes, the listener asks, the kernel answers.

use icelatte_core::ids::NodeRef;
use std::fmt;

/// The address-book block of tags (SPEC-02 §12.65): one block so that an
/// SDK holds one enum — `0x01C0–0x01CF`.
pub mod address_book {
    /// `string` — a node's name: `CREATE_NODE`'s (optional; absent, the
    /// kernel names the node), `RENAME_NODE`'s, and a reply's beside the
    /// reference.
    pub const NAME: u16 = 0x01C0;
    /// Retired (SPEC-02 §12.64 (e), §12.65; DEC-77): the number stays out
    /// of use, and `CREATE_NODE` refuses it by name — a reference is the
    /// kernel's to draw, and no frame carries one for a new node.
    pub const RETIRED_REFERENCE: u16 = 0x01C1;
    /// `string` — `SET_ALIAS`'s alias.
    pub const ALIAS: u16 = 0x01C2;
    /// `string` — a reply's: the path of the node it names.
    pub const PATH: u16 = 0x01C3;
    /// `string` — `CONTEXT`'s key.
    pub const CONTEXT_KEY: u16 = 0x01C4;
    /// `string` — `CONTEXT`'s value.
    pub const CONTEXT_VALUE: u16 = 0x01C5;
    /// `list<entry {context_key, context_value}>` — `CONTEXT`'s ACK.
    pub const CONTEXT: u16 = 0x01C6;
}

/// `form = 0`: a reference, 16 bytes.
pub const FORM_REFERENCE: u8 = 0;
/// `form = 1`: an address, UTF-8.
pub const FORM_ADDRESS: u8 = 1;

/// What a request's node tag carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Handle {
    Reference(NodeRef),
    Address(String),
}

/// A handle that is not one: the error says what was wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BadHandle {
    /// No bytes at all.
    Empty,
    /// `form = 0`: a reference is 16 bytes.
    ReferenceLength { got: usize },
    /// The 16 bytes are not a UUID in version 4's layout — the nil UUID
    /// included (SPEC-02 §12.64 (e)).
    NotAReference(NodeRef),
    /// `form = 1`: an address is UTF-8.
    AddressNotUtf8,
    /// `form = 1`: an address is not empty.
    AddressEmpty,
    /// A form byte outside the registry's.
    UnknownForm(u8),
}

impl fmt::Display for BadHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "a handle is a form byte, then its payload: got nothing"),
            Self::ReferenceLength { got } => {
                write!(f, "a reference is 16 bytes: got {got}")
            }
            Self::NotAReference(r) => write!(
                f,
                "{r} is not a reference: a reference is a UUID in version 4's layout"
            ),
            Self::AddressNotUtf8 => write!(f, "an address is utf-8"),
            Self::AddressEmpty => write!(f, "an address is not empty"),
            Self::UnknownForm(form) => write!(
                f,
                "form {form} is none of the registry's: 0 a reference, 1 an address"
            ),
        }
    }
}

impl std::error::Error for BadHandle {}

impl Handle {
    /// The bytes of a request's node tag.
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Reference(r) => {
                let mut out = Vec::with_capacity(17);
                out.push(FORM_REFERENCE);
                out.extend_from_slice(&r.0);
                out
            }
            Self::Address(a) => {
                let mut out = Vec::with_capacity(1 + a.len());
                out.push(FORM_ADDRESS);
                out.extend_from_slice(a.as_bytes());
                out
            }
        }
    }

    /// A request's node tag. A reference of another layout than version 4's
    /// is not one (SPEC-02 §12.64 (e)).
    pub fn decode(bytes: &[u8]) -> Result<Self, BadHandle> {
        let Some((&form, payload)) = bytes.split_first() else {
            return Err(BadHandle::Empty);
        };
        match form {
            FORM_REFERENCE => {
                let reference: [u8; 16] = payload
                    .try_into()
                    .map_err(|_| BadHandle::ReferenceLength { got: payload.len() })?;
                let reference = NodeRef(reference);
                if !reference.is_version4() {
                    return Err(BadHandle::NotAReference(reference));
                }
                Ok(Self::Reference(reference))
            }
            FORM_ADDRESS => {
                let address =
                    std::str::from_utf8(payload).map_err(|_| BadHandle::AddressNotUtf8)?;
                if address.is_empty() {
                    return Err(BadHandle::AddressEmpty);
                }
                Ok(Self::Address(address.to_string()))
            }
            other => Err(BadHandle::UnknownForm(other)),
        }
    }

    /// A handle of the form a reference takes.
    pub fn reference(reference: NodeRef) -> Self {
        Self::Reference(reference)
    }

    /// The text a refusal names a handle by: the reference or the address.
    pub fn named(&self) -> String {
        match self {
            Self::Reference(r) => r.text(),
            Self::Address(a) => a.clone(),
        }
    }
}

/// `CONTEXT`'s ACK — the session's context, an entry a pair of tags in a
/// list (SPEC-02 §12.66), in key order as given.
pub fn encode_context(t: &mut crate::tlv::TlvMap, entries: &[(String, String)]) {
    let listed: Vec<Vec<u8>> = entries
        .iter()
        .map(|(key, value)| {
            let mut entry = crate::tlv::TlvMap::new();
            entry.put_str(address_book::CONTEXT_KEY, key);
            entry.put_str(address_book::CONTEXT_VALUE, value);
            entry.encode()
        })
        .collect();
    t.put(address_book::CONTEXT, crate::tlv::encode_list(&listed));
}

/// `CONTEXT`'s entries as the ACK carries them; an entry without both of its
/// tags is malformed, never read as empty.
pub fn decode_context(t: &crate::tlv::TlvMap) -> Result<Vec<(String, String)>, BadContext> {
    let Some(list) = t.get(address_book::CONTEXT) else {
        return Ok(Vec::new());
    };
    crate::tlv::decode_list(list)
        .map_err(|e| BadContext::List(e.to_string()))?
        .into_iter()
        .map(|bytes| {
            let entry =
                crate::tlv::TlvMap::decode(bytes).map_err(|e| BadContext::Entry(e.to_string()))?;
            let key = entry
                .get_str(address_book::CONTEXT_KEY)
                .ok_or(BadContext::NoKey)?
                .to_string();
            let value = entry
                .get_str(address_book::CONTEXT_VALUE)
                .ok_or(BadContext::NoValue)?
                .to_string();
            Ok((key, value))
        })
        .collect()
}

/// What is wrong with a `CONTEXT` reply that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BadContext {
    List(String),
    Entry(String),
    NoKey,
    NoValue,
}

impl fmt::Display for BadContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::List(e) => write!(f, "CONTEXT: the list of entries: {e}"),
            Self::Entry(e) => write!(f, "CONTEXT: an entry: {e}"),
            Self::NoKey => write!(f, "CONTEXT: an entry without its context_key"),
            Self::NoValue => write!(f, "CONTEXT: an entry without its context_value"),
        }
    }
}

impl fmt::Display for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.named())
    }
}

impl From<NodeRef> for Handle {
    fn from(reference: NodeRef) -> Self {
        Self::Reference(reference)
    }
}

/// A reference as a reply, an event or a column carries it: 16 bytes alone.
pub fn encode_reference(reference: NodeRef) -> [u8; 16] {
    reference.0
}

/// A reference from a reply's tag: exactly 16 bytes, in version 4's layout.
pub fn decode_reference(bytes: &[u8]) -> Result<NodeRef, BadHandle> {
    let reference: [u8; 16] = bytes
        .try_into()
        .map_err(|_| BadHandle::ReferenceLength { got: bytes.len() })?;
    let reference = NodeRef(reference);
    if !reference.is_version4() {
        return Err(BadHandle::NotAReference(reference));
    }
    Ok(reference)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(bits: u128) -> NodeRef {
        NodeRef::from_random_bits(bits)
    }

    #[test]
    fn a_handle_is_a_reference_or_an_address_and_nothing_else() {
        let reference = r(7);
        assert_eq!(
            Handle::decode(&Handle::Reference(reference).encode()),
            Ok(Handle::Reference(reference))
        );
        assert_eq!(
            Handle::decode(&Handle::Address("@backlog".into()).encode()),
            Ok(Handle::Address("@backlog".into()))
        );
        assert_eq!(
            Handle::decode(&Handle::Address("/pm/projects".into()).encode())
                .unwrap()
                .named(),
            "/pm/projects"
        );
        for bad in [
            &b""[..],
            &[FORM_REFERENCE, 1, 2, 3],
            &[FORM_REFERENCE; 17],
            &[2, b'x'],
            &[FORM_ADDRESS],
        ] {
            assert!(Handle::decode(bad).is_err(), "{bad:?}");
        }
        // the nil UUID and another version's layout are not references
        assert_eq!(
            Handle::decode(&[0u8; 17]),
            Err(BadHandle::NotAReference(NodeRef::NIL))
        );
        let v7 = NodeRef::from_u128((0x7u128 << 120) | 1);
        let mut bytes = vec![FORM_REFERENCE];
        bytes.extend_from_slice(&v7.0);
        assert!(Handle::decode(&bytes).is_err());
    }

    #[test]
    fn a_reply_carries_the_reference_alone() {
        let reference = r(9);
        assert_eq!(encode_reference(reference), reference.0);
        assert_eq!(decode_reference(&reference.0), Ok(reference));
        assert!(decode_reference(&reference.0[..15]).is_err());
        assert!(decode_reference(&[0u8; 16]).is_err());
    }
}
