use std::collections::{BTreeMap, btree_map};
use std::fmt;

use crate::value::Value;
use crate::write::{Out, ToJson};

/// The fields of an object in a [`Value`].
///
/// A key occurs once, and the iterators visit the fields in the order of their
/// keys, compared by their bytes.
///
/// ```
/// use ninjson::{Map, Value, to_string};
///
/// let mut fields = Map::new();
/// fields.insert("line".to_owned(), Value::from(7));
/// fields.insert("file".to_owned(), Value::from("lib.rs"));
/// assert_eq!(to_string(&Value::Object(fields)), r#"{"file":"lib.rs","line":7}"#);
/// ```
#[derive(Clone, Default, PartialEq)]
pub struct Map(BTreeMap<String, Value>);

impl Map {
    /// Returns a map without fields.
    #[must_use]
    pub fn new() -> Map {
        Map::default()
    }

    /// Returns the number of fields.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns whether the map has no field.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns the value of a field.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    /// Returns the value of a field, to change it in place.
    #[must_use]
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.0.get_mut(key)
    }

    /// Adds a field, or replaces its value, and returns the value that the key held
    /// before.
    pub fn insert(&mut self, key: String, value: Value) -> Option<Value> {
        self.0.insert(key, value)
    }

    /// Removes a field and returns its value.
    pub fn remove(&mut self, key: &str) -> Option<Value> {
        self.0.remove(key)
    }

    /// Returns an iterator over the keys and the values, in the order of the keys.
    #[must_use]
    pub fn iter(&self) -> Iter<'_> {
        Iter(self.0.iter())
    }
}

impl fmt::Debug for Map {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl ToJson for Map {
    fn to_json(&self, out: &mut Out<'_>) {
        self.0.to_json(out);
    }
}

impl FromIterator<(String, Value)> for Map {
    fn from_iter<I: IntoIterator<Item = (String, Value)>>(fields: I) -> Map {
        Map(fields.into_iter().collect())
    }
}

impl<'a> IntoIterator for &'a Map {
    type Item = (&'a str, &'a Value);
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}

impl IntoIterator for Map {
    type Item = (String, Value);
    type IntoIter = IntoIter;

    fn into_iter(self) -> IntoIter {
        IntoIter(self.0.into_iter())
    }
}

/// The iterator that [`Map::iter`] returns.
#[derive(Clone, Debug)]
pub struct Iter<'a>(btree_map::Iter<'a, String, Value>);

impl<'a> Iterator for Iter<'a> {
    type Item = (&'a str, &'a Value);

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|(key, value)| (key.as_str(), value))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl ExactSizeIterator for Iter<'_> {}

/// The iterator over the owned keys and values of a [`Map`], in the order of the
/// keys.
#[derive(Debug)]
pub struct IntoIter(btree_map::IntoIter<String, Value>);

impl Iterator for IntoIter {
    type Item = (String, Value);

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl ExactSizeIterator for IntoIter {}
