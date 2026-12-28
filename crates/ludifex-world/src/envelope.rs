//! Versioned wire envelope for commands.
//!
//! Wire format: the 4-byte magic `LDFX`, a little-endian `u16` protocol
//! version, then the postcard payload of `Envelope`. The variant order of
//! `Command` and of the op types it carries is append-only: reordering or
//! removing a variant changes the wire format.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::command::Command;

/// The magic that opens every envelope.
pub const ENVELOPE_MAGIC: [u8; 4] = *b"LDFX";
/// The current protocol version.
pub const ENVELOPE_VERSION: u16 = 1;

/// The client that issued a command. `ClientId::LOCAL` is the local issuer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClientId(pub u64);

impl ClientId {
    pub const LOCAL: Self = Self(0);
}

/// One command on the wire, with the client that issued it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub issuer: ClientId,
    pub command: Command,
}

/// Why an envelope could not be decoded.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum EnvelopeError {
    #[error("malformed envelope: {0}")]
    Malformed(String),
    #[error("unknown envelope protocol version {0}")]
    UnknownVersion(u16),
}

/// Encodes an envelope: magic, version, postcard payload.
pub fn encode_envelope(envelope: &Envelope) -> Vec<u8> {
    let mut wire = Vec::with_capacity(64);
    wire.extend_from_slice(&ENVELOPE_MAGIC);
    wire.extend_from_slice(&ENVELOPE_VERSION.to_le_bytes());
    let payload = postcard::to_stdvec(envelope).expect("a command envelope serializes into a Vec");
    wire.extend_from_slice(&payload);
    wire
}

/// Decodes an envelope, refusing an unknown version or any trailing bytes.
pub fn decode_envelope(wire: &[u8]) -> Result<Envelope, EnvelopeError> {
    if wire.len() < 6 {
        return Err(EnvelopeError::Malformed(
            "shorter than the header".to_string(),
        ));
    }
    if wire[..4] != ENVELOPE_MAGIC {
        return Err(EnvelopeError::Malformed("bad magic".to_string()));
    }
    let version = u16::from_le_bytes([wire[4], wire[5]]);
    if version != ENVELOPE_VERSION {
        return Err(EnvelopeError::UnknownVersion(version));
    }
    let (envelope, rest) = postcard::take_from_bytes::<Envelope>(&wire[6..])
        .map_err(|error| EnvelopeError::Malformed(error.to_string()))?;
    if !rest.is_empty() {
        return Err(EnvelopeError::Malformed(
            "trailing bytes after the envelope".to_string(),
        ));
    }
    Ok(envelope)
}
