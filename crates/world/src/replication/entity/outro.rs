// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Event outro player provider update (client reader `0x1443e0340`, E1288).
//!
//! After a gate bit and a flag bit the reader takes `a` and `b` (8 bits each)
//! and four lists, each with an 8-bit count: ranked humans and ranked AI as
//! (13-bit participant reference, signed 32-bit value), then unranked humans
//! and unranked AI as 13-bit participant references. Every full update clears
//! and replaces all four lists before the client applies them (`0x1443ea980`).
//! A flag of 0 returns before anything is stored, so the empty form leaves the
//! client unchanged. The meaning of `a` and `b` is not established; the names
//! stay neutral.
use super::{Error, Reader, Writer};

/// Every list count is eight bits wide.
pub const MAX_OUTRO_LIST: usize = 255;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OutroPlayers {
    pub a: u8,
    pub b: u8,
    /// List A: human participants with a result value.
    pub ranked_humans: Vec<(u16, i32)>,
    /// List B: AI participants with a result value.
    pub ranked_ai: Vec<(u16, i32)>,
    /// List C: human participants without a result value.
    pub unranked_humans: Vec<u16>,
    /// List D: AI participants without a result value.
    pub unranked_ai: Vec<u16>,
}

impl OutroPlayers {
    /// Lossless: any 13-bit value is accepted, including the null reference,
    /// so official streams decode as sent.
    fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        let a = r.take(8)? as u8;
        let b = r.take(8)? as u8;
        let mut ranked = || {
            let count = r.take(8)?;
            (0..count)
                .map(|_| Ok((r.reference()?, r.take(32)? as i32)))
                .collect::<Result<Vec<_>, Error>>()
        };
        let ranked_humans = ranked()?;
        let ranked_ai = ranked()?;
        let mut unranked = || {
            let count = r.take(8)?;
            (0..count)
                .map(|_| r.reference())
                .collect::<Result<Vec<_>, Error>>()
        };
        let unranked_humans = unranked()?;
        let unranked_ai = unranked()?;
        Ok(Self {
            a,
            b,
            ranked_humans,
            ranked_ai,
            unranked_humans,
            unranked_ai,
        })
    }

    /// Refuses a list the 8-bit count cannot carry and the null reference: the
    /// client stops its walk at the first null participant (`0x1443e8eba`,
    /// `0x1443eaa02`), which would silently drop every later entry.
    fn write(&self, w: &mut Writer) -> Result<(), Error> {
        if [
            self.ranked_humans.len(),
            self.ranked_ai.len(),
            self.unranked_humans.len(),
            self.unranked_ai.len(),
        ]
        .into_iter()
        .any(|len| len > MAX_OUTRO_LIST)
        {
            return Err(Error::Bound);
        }
        if self.references().any(|id| id == 0) {
            return Err(Error::Shape);
        }
        w.put(u64::from(self.a), 8)?;
        w.put(u64::from(self.b), 8)?;
        for list in [&self.ranked_humans, &self.ranked_ai] {
            w.put(list.len() as u64, 8)?;
            for (reference, value) in list {
                w.reference(reference)?;
                w.put(u64::from(*value as u32), 32)?;
            }
        }
        for list in [&self.unranked_humans, &self.unranked_ai] {
            w.put(list.len() as u64, 8)?;
            for reference in list {
                w.reference(reference)?;
            }
        }
        Ok(())
    }

    /// Every participant reference, in wire order.
    pub fn references(&self) -> impl Iterator<Item = u16> + '_ {
        self.ranked_humans
            .iter()
            .chain(&self.ranked_ai)
            .map(|(reference, _)| *reference)
            .chain(self.unranked_humans.iter().copied())
            .chain(self.unranked_ai.iter().copied())
    }
}

/// Gate bit, then flag bit, then the full form: `None` is gate 0, `Some(None)`
/// the empty form (bits `1 0`) and `Some(Some(_))` a full replacement.
pub(super) fn read_update(r: &mut Reader<'_>) -> Result<Option<Option<OutroPlayers>>, Error> {
    r.optional(|r| r.optional(OutroPlayers::read))
}

pub(super) fn write_update(
    w: &mut Writer,
    value: &Option<Option<OutroPlayers>>,
) -> Result<(), Error> {
    w.optional(value, |w, value| w.optional(value, |w, v| v.write(w)))
}
