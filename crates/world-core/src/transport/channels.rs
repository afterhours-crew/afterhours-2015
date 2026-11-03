// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{MAX_CHANNEL, MAX_DATAGRAM, MAX_PART_BYTES, MAX_PARTS, Part};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChannelZeroError {
    Bounds,
    Missing,
    Multiple,
}

/// A unique channel-zero body and the untouched, ordered other-channel parts.
/// Selection is structural only: it neither authenticates nor interprets bodies.
pub struct ChannelZero<'a> {
    pub body: &'a [u8],
    parts: &'a [Part],
}

impl<'a> ChannelZero<'a> {
    pub fn opaque_parts(&self) -> impl Iterator<Item = &'a Part> + '_ {
        self.parts.iter().filter(|part| part.channel != 0)
    }
}

/// Select exactly one channel-zero part without discarding other channels.
/// Multiple channel-zero bodies are conservatively rejected, including repeats;
/// this is not a claim that native virtual sockets reject duplicate descriptors.
pub fn channel_zero(parts: &[Part]) -> Result<ChannelZero<'_>, ChannelZeroError> {
    if parts.len() > MAX_PARTS {
        return Err(ChannelZeroError::Bounds);
    }
    let mut total = 0usize;
    let mut body = None;
    for part in parts {
        if part.channel > MAX_CHANNEL || part.bytes.len() > MAX_PART_BYTES {
            return Err(ChannelZeroError::Bounds);
        }
        total += 2 + part.bytes.len();
        if total > MAX_DATAGRAM - 4 - crate::crypto::MAC_LEN {
            return Err(ChannelZeroError::Bounds);
        }
        if part.channel == 0 && body.replace(part.bytes.as_slice()).is_some() {
            return Err(ChannelZeroError::Multiple);
        }
    }
    Ok(ChannelZero {
        body: body.ok_or(ChannelZeroError::Missing)?,
        parts,
    })
}

#[cfg(test)]
mod tests;
