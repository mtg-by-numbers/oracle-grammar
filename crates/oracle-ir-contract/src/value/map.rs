use smallvec::SmallVec;
use std::fmt;
use std::ops::Index;
use std::sync::Arc;

/// Shared record fields in construction order. Binding can visit fields in that
/// order, while equality and hashing depend only on the named operands.
#[derive(Clone)]
pub struct Map<K, V>(Option<Arc<Vec<(K, V)>>>);

impl<K: PartialEq, V: PartialEq> PartialEq for Map<K, V> {
    fn eq(&self, other: &Self) -> bool {
        if matches!((&self.0, &other.0), (Some(a), Some(b)) if Arc::ptr_eq(a, b)) {
            return true;
        }
        if self.len() != other.len() {
            return false;
        }
        if self.keys().eq(other.keys()) {
            return self.values().eq(other.values());
        }
        self.iter().all(|(key, value)| {
            other
                .iter()
                .find(|(other, _)| *other == key)
                .is_some_and(|(_, other)| value == other)
        })
    }
}

impl<K: Eq, V: Eq> Eq for Map<K, V> {}

impl<K: Ord + std::hash::Hash, V: std::hash::Hash> std::hash::Hash for Map<K, V> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.len().hash(state);
        for pair in self.sorted() {
            pair.hash(state);
        }
    }
}

impl<K, V> Default for Map<K, V> {
    fn default() -> Self {
        Self(None)
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for Map<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<K, V> Map<K, V> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_capacity(capacity: usize) -> Self {
        if capacity == 0 {
            Self::new()
        } else {
            Self(Some(Arc::new(Vec::with_capacity(capacity))))
        }
    }
    /// A record from fields with distinct names, in this order.
    pub(super) fn from_unique(fields: Vec<(K, V)>) -> Self {
        if fields.is_empty() {
            Self::new()
        } else {
            Self(Some(Arc::new(fields)))
        }
    }
    pub fn len(&self) -> usize {
        self.fields().len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn fields(&self) -> &[(K, V)] {
        self.0.as_deref().map_or(&[], Vec::as_slice)
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&K, &V)> + ExactSizeIterator {
        self.into_iter()
    }
    pub fn sorted(&self) -> impl Iterator<Item = (&K, &V)>
    where
        K: Ord,
    {
        let mut fields: SmallVec<[(&K, &V); 8]> = self.iter().collect();
        fields.sort_unstable_by_key(|(left, _)| *left);
        fields.into_iter()
    }
    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.iter().map(|(key, _)| key)
    }
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, value)| value)
    }
}

impl<V> Map<String, V> {
    fn position(&self, key: &str) -> Option<usize> {
        self.fields().iter().position(|(name, _)| name == key)
    }
    pub fn get(&self, key: &str) -> Option<&V> {
        Some(&self.fields()[self.position(key)?].1)
    }
    pub fn contains_key(&self, key: &str) -> bool {
        self.position(key).is_some()
    }
}

impl<V: Clone> Map<String, V> {
    fn fields_mut(&mut self) -> &mut Vec<(String, V)> {
        Arc::make_mut(self.0.get_or_insert_with(|| Arc::new(Vec::new())))
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut V> {
        let index = self.position(key)?;
        Some(&mut self.fields_mut()[index].1)
    }

    pub fn insert(&mut self, key: String, value: V) -> Option<V> {
        let index = self.position(&key);
        let fields = self.fields_mut();
        match index {
            Some(index) => Some(std::mem::replace(&mut fields[index].1, value)),
            None => {
                fields.push((key, value));
                None
            }
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<V> {
        let index = self.position(key)?;
        let removed = self.fields_mut().swap_remove(index).1;
        if self.is_empty() {
            self.0 = None;
        }
        Some(removed)
    }

    pub fn entry(&mut self, key: impl Into<String>) -> Entry<'_, V> {
        Entry {
            key: key.into(),
            fields: self,
        }
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&String, &mut V)> {
        self.into_iter()
    }
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.iter_mut().map(|(_, value)| value)
    }
    pub fn retain(&mut self, mut keep: impl FnMut(&str, &mut V) -> bool) {
        self.fields_mut()
            .retain_mut(|(name, value)| keep(name, value));
        if self.is_empty() {
            self.0 = None;
        }
    }
}

pub struct Entry<'a, V> {
    key: String,
    fields: &'a mut Map<String, V>,
}
impl<'a, V: Clone> Entry<'a, V> {
    pub fn or_insert(self, value: V) -> &'a mut V {
        self.or_insert_with(|| value)
    }
    pub fn or_default(self) -> &'a mut V
    where
        V: Default,
    {
        self.or_insert_with(V::default)
    }

    pub fn or_insert_with(self, create: impl FnOnce() -> V) -> &'a mut V {
        let position = self.fields.position(&self.key);
        let fields = self.fields.fields_mut();
        let index = match position {
            Some(index) => index,
            None => {
                let index = fields.len();
                fields.push((self.key, create()));
                index
            }
        };
        &mut fields[index].1
    }
}

impl<V> Index<&str> for Map<String, V> {
    type Output = V;
    fn index(&self, key: &str) -> &V {
        self.get(key).expect("record field missing")
    }
}

type Fields<'a, K, V> = std::iter::Map<std::slice::Iter<'a, (K, V)>, fn(&(K, V)) -> (&K, &V)>;
type FieldsMut<'a, V> =
    std::iter::Map<std::slice::IterMut<'a, (String, V)>, fn(&mut (String, V)) -> (&String, &mut V)>;

impl<'a, K, V> IntoIterator for &'a Map<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Fields<'a, K, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.fields().iter().map(|(key, value)| (key, value))
    }
}

impl<'a, V: Clone> IntoIterator for &'a mut Map<String, V> {
    type Item = (&'a String, &'a mut V);
    type IntoIter = FieldsMut<'a, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.fields_mut()
            .iter_mut()
            .map(|(key, value)| (&*key, value))
    }
}

impl<K: Clone, V: Clone> IntoIterator for Map<K, V> {
    type Item = (K, V);
    type IntoIter = std::vec::IntoIter<(K, V)>;
    fn into_iter(self) -> Self::IntoIter {
        self.0
            .map(Arc::unwrap_or_clone)
            .unwrap_or_default()
            .into_iter()
    }
}

impl<V: Clone> FromIterator<(String, V)> for Map<String, V> {
    fn from_iter<I: IntoIterator<Item = (String, V)>>(items: I) -> Self {
        let mut map = Self::new();
        for (key, value) in items {
            map.insert(key, value);
        }
        map
    }
}

impl<K: serde::Serialize, V: serde::Serialize> serde::Serialize for Map<K, V> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self)
    }
}
