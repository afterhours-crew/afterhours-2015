// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ClaimItemsOperation request framing. The parts inbox claims a reward into
//! a vehicle: the claim handler (`0x144323650`) passes the selected claimable
//! item and the vehicle widget's item to the Items manager (`0x14407e2f0`),
//! whose operation (`0x144078930`) keeps the id list and the vehicle id; the
//! request serializer (`0x1440728c0`) writes the sequence, operation byte
//! 0x20, the ids as a counted u64 list and the vehicle id. A request
//! authorizes nothing, and no successful claim reply has been traced or
//! captured, so this codec only reads requests.
use super::{CLAIM_ITEMS, Error, MAX_COLLECTION, Reader, Writer};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClaimRequest {
    pub sequence: u32,
    pub items: Vec<u64>,
    /// Item id of the vehicle the client claims into.
    pub owner: u64,
}

impl ClaimRequest {
    /// Sequence, operation, count and owner; each item adds eight bytes.
    pub const FIXED: usize = 17;

    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let mut reader = Reader::new(bytes)?;
        let sequence = reader.u32()?;
        if reader.u8()? != CLAIM_ITEMS {
            return Err(Error::Shape);
        }
        let count = reader.u32()? as usize;
        if count > MAX_COLLECTION {
            return Err(Error::Bound);
        }
        let items = (0..count).map(|_| reader.u64()).collect::<Result<_, _>>()?;
        let owner = reader.u64()?;
        reader.finish()?;
        Ok(Self {
            sequence,
            items,
            owner,
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        if self.items.len() > MAX_COLLECTION {
            return Err(Error::Bound);
        }
        let mut writer = Writer::default();
        writer.u32(self.sequence)?;
        writer.bytes(&[CLAIM_ITEMS])?;
        writer.u32(self.items.len() as u32)?;
        for &id in &self.items {
            writer.u64(id)?;
        }
        writer.u64(self.owner)?;
        Ok(writer.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::{SELL_ITEMS, rejected_reply};

    /// The E1130 claim shape: seventeen fixed bytes plus eight per item.
    #[test]
    fn round_trip_keeps_ids_owner_and_length() {
        let one = ClaimRequest {
            sequence: 77,
            items: vec![95],
            owner: 12,
        };
        let bytes = one.encode().unwrap();
        assert_eq!(bytes.len(), ClaimRequest::FIXED + 8);
        assert_eq!(&bytes[..9], &[77, 0, 0, 0, CLAIM_ITEMS, 1, 0, 0, 0]);
        assert_eq!(&bytes[9..17], &95u64.to_le_bytes());
        assert_eq!(&bytes[17..], &12u64.to_le_bytes());
        assert_eq!(ClaimRequest::decode(&bytes).unwrap(), one);
        let many = ClaimRequest {
            sequence: 1,
            items: vec![1, 2, 3],
            owner: 0,
        };
        let bytes = many.encode().unwrap();
        assert_eq!(bytes.len(), ClaimRequest::FIXED + 3 * 8);
        assert_eq!(ClaimRequest::decode(&bytes).unwrap(), many);
    }

    #[test]
    fn rejects_other_operations_truncation_trailing_bytes_and_unbounded_counts() {
        let mut bytes = ClaimRequest {
            sequence: 1,
            items: vec![95],
            owner: 12,
        }
        .encode()
        .unwrap();
        let mut sell = bytes.clone();
        sell[4] = SELL_ITEMS;
        assert_eq!(ClaimRequest::decode(&sell), Err(Error::Shape));
        for end in 0..bytes.len() {
            assert!(ClaimRequest::decode(&bytes[..end]).is_err(), "{end}");
        }
        bytes.push(0);
        assert_eq!(ClaimRequest::decode(&bytes), Err(Error::Trailing));
        let mut unbounded = vec![1, 0, 0, 0, CLAIM_ITEMS];
        unbounded.extend((MAX_COLLECTION as u32 + 1).to_le_bytes());
        assert_eq!(ClaimRequest::decode(&unbounded), Err(Error::Bound));
        // A count beyond the bytes that follow is truncation.
        let mut short = vec![1, 0, 0, 0, CLAIM_ITEMS];
        short.extend(4u32.to_le_bytes());
        assert_eq!(ClaimRequest::decode(&short), Err(Error::Truncated));
    }

    #[test]
    fn rejection_is_the_sequence_and_state_three_for_any_request() {
        assert_eq!(rejected_reply(&[9, 0, 0, 0]), Some([9, 0, 0, 0, 3]));
        assert_eq!(
            rejected_reply(&[0x78, 0x56, 0x34, 0x12, CLAIM_ITEMS, 1, 2]),
            Some([0x78, 0x56, 0x34, 0x12, 3])
        );
        assert_eq!(rejected_reply(&[1, 2, 3]), None);
        assert_eq!(rejected_reply(&[]), None);
    }
}
