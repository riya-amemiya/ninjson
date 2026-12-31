use std::borrow::Cow;
use std::collections::BTreeMap;
use std::hint::select_unpredictable;

use crate::float::shortest;

pub(crate) const ONES: u64 = 0x0101_0101_0101_0101;
pub(crate) const HIGH: u64 = 0x8080_8080_8080_8080;
const ZEROS: u128 = u128::from_le_bytes([b'0'; 16]);
const SIXTEEN: u64 = 10_000_000_000_000_000;
pub(crate) const HEX: &[u8; 16] = b"0123456789abcdef";
const PAIRS: [u8; 200] = pairs();
const ESCAPES: [u8; 256] = escapes();

const fn zero(word: u64) -> u64 {
    word.wrapping_sub(ONES) & !word & HIGH
}

const fn special(word: u64) -> u64 {
    zero(word ^ (ONES * 0x22))
        | zero(word ^ (ONES * 0x5c))
        | (word.wrapping_sub(ONES * 0x20) & !word & HIGH)
}

pub(crate) fn find_special(bytes: &[u8]) -> Option<usize> {
    let (words, tail) = bytes.as_chunks::<8>();
    words
        .iter()
        .enumerate()
        .find_map(|(index, word)| {
            let mask = special(u64::from_le_bytes(*word));
            (mask != 0).then(|| index * 8 + (mask.trailing_zeros() / 8) as usize)
        })
        .or_else(|| {
            tail.iter()
                .position(|&byte| byte < 0x20 || byte == b'"' || byte == b'\\')
                .map(|at| words.len() * 8 + at)
        })
}

const fn escapes() -> [u8; 256] {
    let mut table = [0; 256];
    let mut byte = 0;
    while byte < 0x20 {
        table[byte] = b'u';
        byte += 1;
    }
    table[0x08] = b'b';
    table[0x09] = b't';
    table[0x0a] = b'n';
    table[0x0c] = b'f';
    table[0x0d] = b'r';
    table[0x22] = b'"';
    table[0x5c] = b'\\';
    table
}

fn escaped(out: &mut [u8; 48], bytes: &[u8]) -> usize {
    let mut len = 0;
    for &byte in bytes.iter().take(8) {
        let letter = ESCAPES[usize::from(byte)];
        out[len..len + 6].copy_from_slice(&[
            if letter == 0 { byte } else { b'\\' },
            letter,
            b'0',
            b'0',
            HEX[usize::from(byte >> 4)],
            HEX[usize::from(byte & 15)],
        ]);
        len += 1 + usize::from(letter != 0) + 4 * usize::from(letter == b'u');
    }
    len
}

fn content(buf: &mut Vec<u8>, text: &str) {
    let bytes = text.as_bytes();
    if let Some(at) = find_special(bytes) {
        let (plain, rest) = bytes.split_at(at);
        let (words, tail) = rest.as_chunks::<8>();
        let mut out = [0; 48];
        let mut start = 0;
        buf.extend_from_slice(plain);
        for (index, word) in words.iter().enumerate() {
            if special(u64::from_le_bytes(*word)) != 0 {
                buf.extend_from_slice(&rest[start..index * 8]);
                let len = escaped(&mut out, word);
                buf.extend_from_slice(&out[..len]);
                start = index * 8 + 8;
            }
        }
        buf.extend_from_slice(&rest[start..words.len() * 8]);
        let len = escaped(&mut out, tail);
        buf.extend_from_slice(&out[..len]);
    } else {
        buf.extend_from_slice(bytes);
    }
}

fn quoted(buf: &mut Vec<u8>, text: &str) {
    buf.reserve(text.len() + 2);
    buf.push(b'"');
    content(buf, text);
    buf.push(b'"');
}

const fn pairs() -> [u8; 200] {
    let mut table = [0; 200];
    let mut value = 0;
    while value < 100 {
        table[value * 2] = b'0' + (value / 10) as u8;
        table[value * 2 + 1] = b'0' + (value % 10) as u8;
        value += 1;
    }
    table
}

fn eight(value: u32) -> u64 {
    let lanes = u64::from(value / 10_000) | u64::from(value % 10_000) << 32;
    let hundreds = ((lanes * 10_486) >> 20) & 0x0000_007f_0000_007f;
    let pairs = ((lanes - hundreds * 100) << 16) | hundreds;
    let tens = ((pairs * 103) >> 10) & 0x000f_000f_000f_000f;
    ((pairs - tens * 10) << 8) | tens
}

fn sixteen(value: u64) -> u128 {
    u128::from(eight((value / 100_000_000) as u32))
        | u128::from(eight((value % 100_000_000) as u32)) << 64
}

fn short(buf: &mut Vec<u8>, value: u32) {
    let found = eight(value);
    let skip = (found | 1 << 56).trailing_zeros() / 8;
    let end = buf.len() + 8 - skip as usize;
    buf.extend_from_slice(&((found | ZEROS as u64) >> (skip * 8)).to_le_bytes());
    buf.truncate(end);
}

fn unsigned(buf: &mut Vec<u8>, value: u64) {
    if value < 100_000_000 {
        short(buf, value as u32);
    } else if value < SIXTEEN {
        let found = sixteen(value);
        let skip = found.trailing_zeros() / 8;
        let end = buf.len() + 16 - skip as usize;
        buf.extend_from_slice(&((found | ZEROS) >> (skip * 8)).to_le_bytes());
        buf.truncate(end);
    } else {
        short(buf, (value / SIXTEEN) as u32);
        buf.extend_from_slice(&(sixteen(value % SIXTEEN) | ZEROS).to_le_bytes());
    }
}

fn signed(buf: &mut Vec<u8>, value: i64) {
    if value < 0 {
        buf.push(b'-');
    }
    unsigned(buf, value.unsigned_abs());
}

fn float(buf: &mut Vec<u8>, value: f64) {
    if !value.is_finite() {
        buf.extend_from_slice(b"null");
        return;
    }
    let sign = usize::from(value.is_sign_negative());
    if value == 0.0 {
        buf.extend_from_slice(&b"-0.0"[1 - sign..]);
        return;
    }
    let found = shortest(value);
    let wide = found.whole >= SIXTEEN / 10;
    let both = sixteen(found.whole);
    let count = select_unpredictable(
        found.more,
        16 + usize::from(wide),
        15 + usize::from(wide) - (both.leading_zeros() / 8) as usize,
    );
    let last = b'0' + found.last;
    let lead = select_unpredictable(
        wide,
        both | ZEROS,
        (both | ZEROS) >> 8 | u128::from(last) << 120,
    );
    let tail = select_unpredictable(wide, last, b'0');
    let exponent = found.power + 15 + i32::from(wide);
    let places = exponent.unsigned_abs() as usize;
    buf.push(b'-');
    let body = buf.len() - 1 + sign;
    buf.truncate(body);
    if !(-5..=15).contains(&exponent) {
        let pair = places % 100 * 2;
        let power =
            u32::from_le_bytes([b'0' + (places / 100) as u8, PAIRS[pair], PAIRS[pair + 1], 0]);
        let skip = usize::from(places < 100) + usize::from(places < 10);
        let mark = u64::from(b'e')
            | u64::from(if exponent < 0 { b'-' } else { b'+' }) << 8
            | u64::from(power >> (8 * skip)) << 16;
        let at = body + if count == 1 { 1 } else { count + 1 };
        buf.extend_from_slice(
            &(u128::from(lead as u8) | u128::from(b'.') << 8 | (lead >> 8) << 16).to_le_bytes(),
        );
        buf.extend_from_slice(&[(lead >> 120) as u8, tail]);
        buf.truncate(at);
        buf.extend_from_slice(&mark.to_le_bytes());
        buf.truncate(at + 5 - skip);
    } else if exponent < 0 {
        buf.extend_from_slice(b"0.000000");
        buf.truncate(body + places + 1);
        buf.extend_from_slice(&lead.to_le_bytes());
        buf.push(tail);
        buf.truncate(body + places + 1 + count);
    } else {
        let rest = lead >> (8 * places) >> 8 | u128::from(tail) << (120 - 8 * places);
        buf.extend_from_slice(&lead.to_le_bytes());
        buf.truncate(body + places + 1);
        buf.push(b'.');
        buf.extend_from_slice(&rest.to_le_bytes());
        buf.truncate(body + count.max(places + 2) + 1);
    }
}

/// The place that a value writes itself to.
///
/// [`ToJson::to_json`] receives it and calls one of its methods once, because
/// one value is one JSON text. A value that calls none or more than one of them
/// leaves a text that is not JSON. [`parse`](crate::parse) refuses that text, and
/// [`to_value`](crate::to_value) returns the error.
pub struct Out<'a> {
    buf: &'a mut Vec<u8>,
    pretty: bool,
    depth: usize,
}

impl<'a> Out<'a> {
    /// Writes `null`.
    pub fn null(&mut self) {
        self.buf.extend_from_slice(b"null");
    }

    /// Writes `true` or `false`.
    pub fn bool(&mut self, value: bool) {
        self.buf
            .extend_from_slice(if value { b"true" } else { b"false" });
    }

    /// Writes an integer in decimal digits.
    pub fn unsigned(&mut self, value: u64) {
        unsigned(self.buf, value);
    }

    /// Writes an integer in decimal digits, with a minus sign when it is negative.
    pub fn signed(&mut self, value: i64) {
        signed(self.buf, value);
    }

    /// Writes a number with the fewest digits that read back as the same `f64`.
    ///
    /// A whole number ends in `.0`. A number below 1e-5 or from 1e16 on takes an
    /// exponent, such as `1e-6` and `1e+16`. NaN and the infinities, which JSON does
    /// not have, are written as `null`.
    pub fn float(&mut self, value: f64) {
        float(self.buf, value);
    }

    /// Writes a string between quotes.
    ///
    /// The quote, the backslash, and the characters below U+0020 are escaped, and
    /// every other character is written as it is.
    pub fn string(&mut self, text: &str) {
        quoted(self.buf, text);
    }

    /// Opens an object, which closes when the returned [`Object`] is dropped.
    ///
    /// ```
    /// use ninjson::{Out, ToJson, to_string};
    ///
    /// struct Point {
    ///     x: i64,
    ///     y: i64,
    /// }
    ///
    /// impl ToJson for Point {
    ///     fn to_json(&self, out: &mut Out<'_>) {
    ///         out.object().field("x", &self.x).field("y", &self.y);
    ///     }
    /// }
    ///
    /// assert_eq!(to_string(&Point { x: 3, y: -4 }), r#"{"x":3,"y":-4}"#);
    /// ```
    pub fn object(&mut self) -> Object<'_, 'a> {
        self.open(b'{');
        Object {
            out: self,
            filled: false,
        }
    }

    /// Opens an array, which closes when the returned [`Array`] is dropped.
    ///
    /// ```
    /// use ninjson::{Out, ToJson, to_string};
    ///
    /// struct Point(i64, i64);
    ///
    /// impl ToJson for Point {
    ///     fn to_json(&self, out: &mut Out<'_>) {
    ///         out.array().item(&self.0).item(&self.1);
    ///     }
    /// }
    ///
    /// assert_eq!(to_string(&Point(3, -4)), "[3,-4]");
    /// ```
    pub fn array(&mut self) -> Array<'_, 'a> {
        self.open(b'[');
        Array {
            out: self,
            filled: false,
        }
    }

    fn open(&mut self, bracket: u8) {
        self.depth += 1;
        self.buf.push(bracket);
    }

    fn line(&mut self) {
        self.buf.push(b'\n');
        self.buf.extend(std::iter::repeat_n(b' ', self.depth * 2));
    }

    fn next(&mut self, filled: bool) {
        if filled {
            self.buf.push(b',');
        }
        if self.pretty {
            self.line();
        }
    }

    fn close(&mut self, filled: bool, bracket: u8) {
        self.depth -= 1;
        if filled && self.pretty {
            self.line();
        }
        self.buf.push(bracket);
    }
}

/// The place that a key writes its text to.
///
/// [`Object::field`] writes the quotes, and the methods add text between them,
/// so a key is one JSON string whatever its [`Key::key`] calls. A key that calls
/// no method is the empty string.
pub struct KeyOut<'a> {
    buf: &'a mut Vec<u8>,
}

impl KeyOut<'_> {
    /// Adds the decimal digits of an integer to the key.
    pub fn unsigned(&mut self, value: u64) {
        unsigned(self.buf, value);
    }

    /// Adds the decimal digits of an integer to the key, after a minus sign when it
    /// is negative.
    pub fn signed(&mut self, value: i64) {
        signed(self.buf, value);
    }

    /// Adds text to the key, with the escapes of [`Out::string`] and without quotes.
    #[inline]
    pub fn string(&mut self, text: &str) {
        content(self.buf, text);
    }
}

/// An open object, which [`Out::object`] returns. Dropping it writes the closing
/// brace.
pub struct Object<'o, 'a> {
    out: &'o mut Out<'a>,
    filled: bool,
}

impl Object<'_, '_> {
    /// Writes a key and its value.
    ///
    /// The fields keep the order of the calls. A key that is written twice stays
    /// twice in the text.
    pub fn field<K: Key + ?Sized, T: ToJson + ?Sized>(&mut self, key: &K, value: &T) -> &mut Self {
        self.out.next(self.filled);
        self.filled = true;
        self.out.buf.push(b'"');
        key.key(&mut KeyOut { buf: self.out.buf });
        self.out
            .buf
            .extend_from_slice(if self.out.pretty { b"\": " } else { b"\":" });
        value.to_json(self.out);
        self
    }
}

impl Drop for Object<'_, '_> {
    fn drop(&mut self) {
        self.out.close(self.filled, b'}');
    }
}

/// An open array, which [`Out::array`] returns. Dropping it writes the closing
/// bracket.
pub struct Array<'o, 'a> {
    out: &'o mut Out<'a>,
    filled: bool,
}

impl Array<'_, '_> {
    /// Writes the next item.
    pub fn item<T: ToJson + ?Sized>(&mut self, value: &T) -> &mut Self {
        self.out.next(self.filled);
        self.filled = true;
        value.to_json(self.out);
        self
    }
}

impl Drop for Array<'_, '_> {
    fn drop(&mut self) {
        self.out.close(self.filled, b']');
    }
}

/// A value that writes itself as JSON.
///
/// The crate implements it for `bool`, `f64`, the integers of up to 64 bits,
/// `str`, `String`, `Cow<str>`, `Option`, slices, `Vec`, `BTreeMap`,
/// [`Value`](crate::Value), [`Number`](crate::Number), [`Map`](crate::Map), and
/// references to them. `None` is written as `null`. [`Out::object`] shows an
/// implementation for a struct.
pub trait ToJson {
    /// Writes the value with one call of a method of `out`, or of the `to_json` of
    /// another value.
    fn to_json(&self, out: &mut Out<'_>);
}

/// The key of a field.
///
/// The crate implements it for `str`, `String`, the integers of up to 64 bits,
/// and references to them.
///
/// ```
/// use std::collections::BTreeMap;
///
/// use ninjson::{Key, KeyOut, to_string};
///
/// #[derive(PartialEq, Eq, PartialOrd, Ord)]
/// struct Port {
///     host: &'static str,
///     number: u16,
/// }
///
/// impl Key for Port {
///     fn key(&self, out: &mut KeyOut<'_>) {
///         out.string(self.host);
///         out.string(":");
///         out.unsigned(self.number.into());
///     }
/// }
///
/// let port = Port {
///     host: "localhost",
///     number: 443,
/// };
/// let open = BTreeMap::from([(port, true)]);
/// assert_eq!(to_string(&open), r#"{"localhost:443":true}"#);
/// ```
pub trait Key {
    /// Writes the text of the key, without the quotes around it.
    fn key(&self, out: &mut KeyOut<'_>);
}

impl<T: ToJson + ?Sized> ToJson for &T {
    fn to_json(&self, out: &mut Out<'_>) {
        (**self).to_json(out);
    }
}

impl<K: Key + ?Sized> Key for &K {
    fn key(&self, out: &mut KeyOut<'_>) {
        (**self).key(out);
    }
}

impl<T: ToJson> ToJson for Option<T> {
    fn to_json(&self, out: &mut Out<'_>) {
        match self {
            Some(value) => value.to_json(out),
            None => out.null(),
        }
    }
}

impl ToJson for bool {
    fn to_json(&self, out: &mut Out<'_>) {
        out.bool(*self);
    }
}

impl ToJson for f64 {
    fn to_json(&self, out: &mut Out<'_>) {
        out.float(*self);
    }
}

impl ToJson for str {
    fn to_json(&self, out: &mut Out<'_>) {
        out.string(self);
    }
}

impl Key for str {
    #[inline]
    fn key(&self, out: &mut KeyOut<'_>) {
        out.string(self);
    }
}

impl ToJson for String {
    fn to_json(&self, out: &mut Out<'_>) {
        out.string(self);
    }
}

impl Key for String {
    #[inline]
    fn key(&self, out: &mut KeyOut<'_>) {
        out.string(self);
    }
}

impl ToJson for Cow<'_, str> {
    fn to_json(&self, out: &mut Out<'_>) {
        out.string(self);
    }
}

macro_rules! whole {
    ($write:ident, $wide:ty, $($narrow:ty),+) => {
        $(
            impl ToJson for $narrow {
                fn to_json(&self, out: &mut Out<'_>) {
                    out.$write(*self as $wide);
                }
            }

            impl Key for $narrow {
                fn key(&self, out: &mut KeyOut<'_>) {
                    out.$write(*self as $wide);
                }
            }
        )+
    };
}

whole!(unsigned, u64, u8, u16, u32, u64, usize);
whole!(signed, i64, i8, i16, i32, i64, isize);

impl<T: ToJson> ToJson for [T] {
    fn to_json(&self, out: &mut Out<'_>) {
        let mut array = out.array();
        for item in self {
            array.item(item);
        }
    }
}

impl<T: ToJson> ToJson for Vec<T> {
    fn to_json(&self, out: &mut Out<'_>) {
        self.as_slice().to_json(out);
    }
}

impl<K: Key, V: ToJson> ToJson for BTreeMap<K, V> {
    fn to_json(&self, out: &mut Out<'_>) {
        let mut object = out.object();
        for (key, value) in self {
            object.field(key, value);
        }
    }
}

/// Adds the compact JSON of a value to the end of a buffer.
///
/// A caller that writes many values clears and reuses one buffer.
///
/// ```
/// let mut line = b"data: ".to_vec();
/// ninjson::append(&mut line, &[1, 2][..]);
/// assert_eq!(line, b"data: [1,2]");
/// ```
pub fn append<T: ToJson + ?Sized>(buf: &mut Vec<u8>, value: &T) {
    value.to_json(&mut Out {
        buf,
        pretty: false,
        depth: 0,
    });
}

/// Adds the indented JSON of a value to the end of a buffer, in the layout of
/// [`to_string_pretty`].
pub fn append_pretty<T: ToJson + ?Sized>(buf: &mut Vec<u8>, value: &T) {
    value.to_json(&mut Out {
        buf,
        pretty: true,
        depth: 0,
    });
}

fn text(buf: Vec<u8>) -> String {
    String::from_utf8(buf)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

/// Returns the compact JSON of a value, without a space or a line break between
/// its parts.
///
/// ```
/// assert_eq!(ninjson::to_string(&["a\nb"][..]), r#"["a\nb"]"#);
/// ```
#[must_use]
pub fn to_string<T: ToJson + ?Sized>(value: &T) -> String {
    let mut buf = Vec::new();
    append(&mut buf, value);
    text(buf)
}

/// Returns the indented JSON of a value.
///
/// Every field and item goes on a line of its own, after two spaces for each
/// object and array around it. An empty object is `{}` and an empty array `[]`.
/// The text does not end in a line break.
///
/// ```
/// let ports = [80, 443];
/// assert_eq!(ninjson::to_string_pretty(&ports[..]), "[\n  80,\n  443\n]");
/// ```
#[must_use]
pub fn to_string_pretty<T: ToJson + ?Sized>(value: &T) -> String {
    let mut buf = Vec::new();
    append_pretty(&mut buf, value);
    text(buf)
}
