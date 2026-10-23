// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ClaimItemsOperation framing. The parts inbox claims a reward into a
//! vehicle: the client's request serializer writes the sequence, operation
//! byte 0x20, the claimable item ids as a counted u64 list and the vehicle's
//! item id (E1130; serializer at RVA 0x4072bf0, constructor at RVA 0x4078930).
//! Whether a record is claimable and whether the vehicle may receive it is
//! account-service policy; an id in this request authorizes nothing.
use super::{
    CLAIM_ITEMS, Catalog, Collection, Error, MAX_COLLECTION, PurchaseReply, Reader, Writer,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClaimRequest {
    pub sequence: u32,
    pub items: Vec<u64>,
    /// Item id of the vehicle the client claims into; zero when it names none.
    pub owner: u64,
}

impl ClaimRequest {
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

/// Success carries the changed records as a length-delimited collection, the
/// framing purchase and sell already use; failure is sequence and state 3.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClaimReply {
    pub sequence: u32,
    pub claimed: Option<Collection>,
}

impl ClaimReply {
    pub fn encode(&self, catalog: &Catalog) -> Result<Vec<u8>, Error> {
        PurchaseReply {
            sequence: self.sequence,
            purchased: self.claimed.clone(),
        }
        .encode(catalog)
    }

    pub fn decode(bytes: &[u8], catalog: &Catalog) -> Result<Self, Error> {
        let reply = PurchaseReply::decode(bytes, catalog)?;
        Ok(Self {
            sequence: reply.sequence,
            claimed: reply.purchased,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The E1130 shape: seventeen fixed bytes plus eight per claimed item.
    #[test]
    fn round_trip_keeps_ids_owner_and_length() {
        let request = ClaimRequest {
            sequence: 77,
            items: vec![95],
            owner: 12,
        };
        let bytes = request.encode().unwrap();
        assert_eq!(bytes.len(), 17 + 8);
        assert_eq!(&bytes[..5], &[77, 0, 0, 0, CLAIM_ITEMS]);
        assert_eq!(ClaimRequest::decode(&bytes).unwrap(), request);
        let many = ClaimRequest {
            sequence: 1,
            items: vec![1, 2, 3],
            owner: 0,
        };
        let bytes = many.encode().unwrap();
        assert_eq!(bytes.len(), 17 + 3 * 8);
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
        sell[4] = super::super::SELL_ITEMS;
        assert_eq!(ClaimRequest::decode(&sell), Err(Error::Shape));
        assert_eq!(
            ClaimRequest::decode(&bytes[..bytes.len() - 1]),
            Err(Error::Truncated)
        );
        bytes.push(0);
        assert_eq!(ClaimRequest::decode(&bytes), Err(Error::Trailing));
        let mut unbounded = vec![1, 0, 0, 0, CLAIM_ITEMS];
        unbounded.extend((MAX_COLLECTION as u32 + 1).to_le_bytes());
        assert_eq!(ClaimRequest::decode(&unbounded), Err(Error::Bound));
    }

    #[test]
    fn rejection_reply_is_sequence_and_state_three() {
        let catalog = Catalog::default();
        let bytes = ClaimReply {
            sequence: 9,
            claimed: None,
        }
        .encode(&catalog)
        .unwrap();
        assert_eq!(bytes, vec![9, 0, 0, 0, 3]);
        assert_eq!(
            ClaimReply::decode(&bytes, &catalog).unwrap(),
            ClaimReply {
                sequence: 9,
                claimed: None
            }
        );
    }
}
