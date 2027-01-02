//! JSON writer and reader without dependencies and without `unsafe`.
//!
//! A type writes itself through [`ToJson`]. [`to_string`] and
//! [`to_string_pretty`] return its compact and its indented JSON, and
//! [`append`] and [`append_pretty`] add the same bytes to a buffer.
//!
//! ```
//! use ninjson::{Out, ToJson, to_string};
//!
//! struct Hit<'a> {
//!     path: &'a str,
//!     line: u64,
//! }
//!
//! impl ToJson for Hit<'_> {
//!     fn to_json(&self, out: &mut Out<'_>) {
//!         out.object()
//!             .field("path", self.path)
//!             .field("line", &self.line);
//!     }
//! }
//!
//! let hit = Hit {
//!     path: "src/lib.rs",
//!     line: 7,
//! };
//! assert_eq!(to_string(&hit), r#"{"path":"src/lib.rs","line":7}"#);
//! ```
//!
//! [`parse`] reads a text into a [`Value`], and [`to_value`] turns anything
//! that implements [`ToJson`] into one.
//!
//! ```
//! use ninjson::{Value, parse};
//!
//! let header = parse(r#"{"typ":"JWT","alg":"HS256"}"#)?;
//! assert_eq!(header.get("alg").and_then(Value::as_str), Some("HS256"));
//! # Ok::<(), ninjson::Error>(())
//! ```
//!
//! No text makes [`parse`] panic, and no value of a type that the crate
//! implements [`ToJson`] for makes a function that writes panic.

mod float;
/// [`Map`], the fields of an object, and its iterators.
pub mod map;
mod value;
mod write;

#[cfg(test)]
mod tests;

pub use map::Map;
pub use value::{Error, Number, Value, Wide, parse, to_value};
pub use write::{
    Array, Key, KeyOut, Object, Out, ToJson, append, append_pretty, to_string, to_string_pretty,
};
