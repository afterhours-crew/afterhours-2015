// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

/// Installed direct spawners retained for the lifetime of their garage scene.
/// These disabled objects begin with two explicit null references; they confer
/// no vehicle or participant authority.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GarageSpawners {
    pub scene: u32,
    pub count: u16,
    pub indices: Vec<u16>,
}
impl GarageSpawners {
    pub fn from_json(value: &Value) -> Result<Self, Failure> {
        fields(value, &["scene", "count", "indices"])?;
        let result = Self {
            scene: uint(&value["scene"])?,
            count: uint(&value["count"])?,
            indices: array(&value["indices"], 64)?
                .iter()
                .map(uint)
                .collect::<Result<_, _>>()?,
        };
        if result.scene == 0
            || result.count == 0
            || result.indices.is_empty()
            || result
                .indices
                .iter()
                .enumerate()
                .any(|(i, value)| usize::from(*value) != i || *value >= result.count)
        {
            return Err(Failure::ProfileConfig);
        }
        Ok(result)
    }
    pub fn to_json(&self) -> Value {
        json!({"scene":self.scene,"count":self.count,"indices":self.indices})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn garage_spawners_refuse_missing_unknown_duplicate_out_of_order_and_out_of_bounds_fields() {
        let good = json!({"scene":42,"count":9,"indices":[0,1,2]});
        assert_eq!(GarageSpawners::from_json(&good).unwrap().to_json(), good);
        for change in [
            json!({"scene":0,"count":9,"indices":[0]}),
            json!({"scene":42,"count":0,"indices":[0]}),
            json!({"scene":42,"count":2,"indices":[0,1,2]}),
            json!({"scene":42,"count":9,"indices":[0,0]}),
            json!({"scene":42,"count":9,"indices":[1,0]}),
            json!({"scene":42,"count":9,"indices":[]}),
            json!({"scene":42,"count":9,"indices":[0],"extra":0}),
        ] {
            assert!(GarageSpawners::from_json(&change).is_err());
        }
        let mut oversized = good.clone();
        oversized["indices"] = json!((0..65).collect::<Vec<_>>());
        assert!(GarageSpawners::from_json(&oversized).is_err());
    }
}
