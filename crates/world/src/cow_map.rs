// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! An ordered map whose clone is shared until written.
//!
//! The host's owners take transactional copies of their state (clone, change
//! the copy, keep it on success, drop it on refusal) many times per 50 ms
//! tick. For a map of large values a deep copy each time dominated the world
//! loop. [`CowMap`] keeps the entries behind one `Arc` and each value behind
//! its own: a clone copies two pointers, the first write to a shared map
//! copies its entries (keys and value pointers), and a write to a value copies
//! only that value. Reads, iteration order, equality and `Debug` output are
//! those of the plain `BTreeMap<K, V>`.
use std::collections::BTreeMap;
use std::sync::Arc;

pub struct CowMap<K, V>(Arc<BTreeMap<K, Arc<V>>>);

impl<K, V> Default for CowMap<K, V> {
    fn default() -> Self {
        Self(Arc::default())
    }
}

impl<K, V> Clone for CowMap<K, V> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<K: Ord + Clone, V: Clone> CowMap<K, V> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn get(&self, key: &K) -> Option<&V> {
        self.0.get(key).map(|value| &**value)
    }
    pub fn contains_key(&self, key: &K) -> bool {
        self.0.contains_key(key)
    }
    /// The value, copied first when another clone still shares it.
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        Arc::make_mut(&mut self.0).get_mut(key).map(Arc::make_mut)
    }
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        Arc::make_mut(&mut self.0)
            .insert(key, Arc::new(value))
            .map(Arc::unwrap_or_clone)
    }
    pub fn remove(&mut self, key: &K) -> Option<V> {
        Arc::make_mut(&mut self.0)
            .remove(key)
            .map(Arc::unwrap_or_clone)
    }
    /// Keep the entries `keep` accepts; the map is copied only when one goes.
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        if self.0.iter().all(|(key, value)| keep(key, value)) {
            return;
        }
        Arc::make_mut(&mut self.0).retain(|key, value| keep(key, value));
    }
    pub fn iter(&self) -> Iter<'_, K, V> {
        self.into_iter()
    }
    pub fn keys(&self) -> std::collections::btree_map::Keys<'_, K, Arc<V>> {
        self.0.keys()
    }
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &V> {
        self.0.values().map(|value| &**value)
    }
}

pub type Iter<'a, K, V> = std::iter::Map<
    std::collections::btree_map::Iter<'a, K, Arc<V>>,
    fn((&'a K, &'a Arc<V>)) -> (&'a K, &'a V),
>;

impl<'a, K, V> IntoIterator for &'a CowMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(|(key, value)| (key, &**value))
    }
}

impl<K: Ord + Clone, V: Clone> FromIterator<(K, V)> for CowMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        Self(Arc::new(
            iter.into_iter().map(|(k, v)| (k, Arc::new(v))).collect(),
        ))
    }
}

impl<K: Ord + Clone, V: Clone> std::ops::Index<&K> for CowMap<K, V> {
    type Output = V;
    fn index(&self, key: &K) -> &V {
        self.get(key).expect("no entry found for key")
    }
}

impl<K: PartialEq, V: PartialEq> PartialEq for CowMap<K, V> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.0.len() == other.0.len()
                && self
                    .0
                    .iter()
                    .zip(other.0.iter())
                    .all(|((ka, va), (kb, vb))| ka == kb && (Arc::ptr_eq(va, vb) || va == vb)))
    }
}

impl<K: Eq, V: Eq> Eq for CowMap<K, V> {}

/// Formats exactly as the plain `BTreeMap<K, V>`.
impl<K: std::fmt::Debug, V: std::fmt::Debug> std::fmt::Debug for CowMap<K, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map()
            .entries(self.0.iter().map(|(key, value)| (key, &**value)))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::CowMap;
    use std::collections::BTreeMap;

    #[test]
    fn a_clone_shares_until_written_and_reads_as_the_plain_map() {
        let mut a: CowMap<u16, Vec<u8>> = [(3, vec![3]), (1, vec![1]), (2, vec![2])]
            .into_iter()
            .collect();
        let plain: BTreeMap<u16, Vec<u8>> = a.iter().map(|(k, v)| (*k, v.clone())).collect();
        assert_eq!(format!("{a:?}"), format!("{plain:?}"));
        let b = a.clone();
        a.get_mut(&2).unwrap().push(9);
        a.insert(4, vec![4]);
        assert_eq!(a.remove(&1), Some(vec![1]));
        // The clone kept every value as it was.
        assert_eq!(format!("{b:?}"), format!("{plain:?}"));
        assert_eq!(b[&2], vec![2]);
        assert_eq!(
            a.iter().map(|(k, v)| (*k, v.clone())).collect::<Vec<_>>(),
            vec![(2, vec![2, 9]), (3, vec![3]), (4, vec![4])]
        );
        let mut c = b.clone();
        c.retain(|_, _| true);
        assert_eq!(c, b);
        c.retain(|k, _| *k != 3);
        assert_eq!(c.keys().copied().collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(b.len(), 3);
        assert_ne!(c, b);
    }
}
