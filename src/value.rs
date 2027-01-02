use std::fmt;

use crate::float::nearest;
use crate::map::Map;
use crate::write::{HEX, HIGH, ONES, Out, ToJson, find_special, to_string};

const DEEPEST: usize = 128;
const HALVES: u64 = 0x0000_00ff_0000_00ff;
const PLACES: [u64; 9] = [
    1,
    10,
    100,
    1000,
    10_000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
];
const TENS: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];
const LETTERS: [u8; 256] = letters();
const NIBBLES: [u8; 256] = nibbles();

const fn letters() -> [u8; 256] {
    let mut table = [0; 256];
    table[b'"' as usize] = b'"';
    table[b'\\' as usize] = b'\\';
    table[b'/' as usize] = b'/';
    table[b'b' as usize] = 0x08;
    table[b'f' as usize] = 0x0c;
    table[b'n' as usize] = b'\n';
    table[b'r' as usize] = b'\r';
    table[b't' as usize] = b'\t';
    table
}

const fn nibbles() -> [u8; 256] {
    let mut table = [0xff; 256];
    let mut value = 0;
    while value < 16 {
        let digit = HEX[value as usize];
        table[digit as usize] = value;
        table[digit.to_ascii_uppercase() as usize] = value;
        value += 1;
    }
    table
}

/// A whole number that fits a `u128` or an `i128` and neither a `u64` nor an `i64`,
/// or `-0`.
///
/// [`Number::as_i128`] and [`Number::as_u128`] return it. It is written as the
/// nearest `f64`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Wide {
    negative: bool,
    magnitude: [u8; 16],
}

impl Wide {
    fn magnitude(self) -> u128 {
        u128::from_ne_bytes(self.magnitude)
    }
}

impl fmt::Debug for Wide {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.negative { "-" } else { "" };
        write!(f, "{sign}{}", self.magnitude())
    }
}

/// A number of a JSON text.
///
/// [`parse`] gives every number one of the four forms, so two numbers of equal
/// value in different forms, such as `1` and `1.0`, are not equal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    /// A whole number from 0 to `u64::MAX`, written without a fraction or an exponent.
    Unsigned(u64),
    /// A whole number from `i64::MIN` to -1, written without a fraction or an
    /// exponent.
    Signed(i64),
    /// A whole number from 2^64 to `u128::MAX` or from `i128::MIN` to -2^63 - 1, or
    /// `-0`, written without a fraction or an exponent.
    Wide(Wide),
    /// Any other number, as the nearest `f64`.
    Float(f64),
}

impl Number {
    /// Returns the number as an `f64`, which is the nearest one for an integer past
    /// 2^53.
    #[must_use]
    pub fn as_f64(self) -> f64 {
        match self {
            Number::Unsigned(value) => value as f64,
            Number::Signed(value) => value as f64,
            Number::Wide(value) if value.negative => -(value.magnitude() as f64),
            Number::Wide(value) => value.magnitude() as f64,
            Number::Float(value) => value,
        }
    }

    /// Returns a whole number as an `i128`, or `None` when it does not fit one and
    /// when the text writes the number with a fraction or an exponent.
    ///
    /// `-0` is 0.
    ///
    /// ```
    /// use ninjson::{Value, parse};
    ///
    /// let Value::Number(number) = parse("-9223372036854775809")? else {
    ///     unreachable!()
    /// };
    /// assert_eq!(number.as_i128(), Some(-9_223_372_036_854_775_809));
    /// # Ok::<(), ninjson::Error>(())
    /// ```
    #[must_use]
    pub fn as_i128(self) -> Option<i128> {
        match self {
            Number::Unsigned(value) => Some(i128::from(value)),
            Number::Signed(value) => Some(i128::from(value)),
            Number::Wide(value) if value.negative => 0i128.checked_sub_unsigned(value.magnitude()),
            Number::Wide(value) => i128::try_from(value.magnitude()).ok(),
            Number::Float(_) => None,
        }
    }

    /// Returns a whole number as a `u128`, or `None` when it has a minus sign, as
    /// `-0` does, and when the text writes the number with a fraction or an
    /// exponent.
    ///
    /// ```
    /// use ninjson::{Value, parse};
    ///
    /// let Value::Number(number) = parse("18446744073709551616")? else {
    ///     unreachable!()
    /// };
    /// assert_eq!(number.as_u128(), Some(18_446_744_073_709_551_616));
    /// # Ok::<(), ninjson::Error>(())
    /// ```
    #[must_use]
    pub fn as_u128(self) -> Option<u128> {
        match self {
            Number::Unsigned(value) => Some(u128::from(value)),
            Number::Wide(value) if !value.negative => Some(value.magnitude()),
            _ => None,
        }
    }
}

impl ToJson for Number {
    fn to_json(&self, out: &mut Out<'_>) {
        match *self {
            Number::Unsigned(value) => out.unsigned(value),
            Number::Signed(value) => out.signed(value),
            Number::Wide(_) => out.float(self.as_f64()),
            Number::Float(value) => out.float(value),
        }
    }
}

/// A JSON text as a tree.
///
/// [`parse`] nests at most 127 arrays and objects. Writing, comparing, cloning,
/// and dropping a value recurse once for each level, so a value that code nests
/// many thousand levels deep can overflow the stack.
///
/// ```
/// use ninjson::{Value, parse, to_string};
///
/// let mut header = parse(r#"{"typ":"JWT","alg":"RS256"}"#)?;
/// assert_eq!(header.get("alg").and_then(Value::as_str), Some("RS256"));
/// assert!(header.set("alg", Value::from("HS256")));
/// assert_eq!(to_string(&header), r#"{"alg":"HS256","typ":"JWT"}"#);
/// # Ok::<(), ninjson::Error>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number.
    Number(Number),
    /// A string, with its escapes decoded.
    String(String),
    /// An array.
    Array(Vec<Value>),
    /// An object.
    Object(Map),
}

impl Value {
    /// Returns the value of a field, or `None` when the object has no such field and
    /// when the value is not an object.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(fields) => fields.get(key),
            _ => None,
        }
    }

    /// Returns the text of a string, or `None` for any other value.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    /// Adds a field to an object, or replaces its value, and returns `true`.
    ///
    /// `null` becomes an object with that field. Any other value stays as it is, and
    /// the result is `false`.
    #[must_use]
    pub fn set(&mut self, key: &str, value: Value) -> bool {
        if matches!(self, Value::Null) {
            *self = Value::Object(Map::new());
        }
        match self {
            Value::Object(fields) => {
                fields.insert(key.to_owned(), value);
                true
            }
            _ => false,
        }
    }
}

impl From<u64> for Value {
    fn from(value: u64) -> Value {
        Value::Number(Number::Unsigned(value))
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Value {
        Value::String(text.to_owned())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Value {
        Value::String(text)
    }
}

impl<const N: usize> From<[(&str, Value); N]> for Value {
    fn from(fields: [(&str, Value); N]) -> Value {
        Value::Object(
            fields
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    }
}

impl ToJson for Value {
    fn to_json(&self, out: &mut Out<'_>) {
        match self {
            Value::Null => out.null(),
            Value::Bool(value) => out.bool(*value),
            Value::Number(number) => number.to_json(out),
            Value::String(text) => out.string(text),
            Value::Array(items) => items.to_json(out),
            Value::Object(fields) => fields.to_json(out),
        }
    }
}

/// The reason for which a text is not read, and where.
///
/// `Display` writes the reason and the offset in bytes at which reading stopped.
///
/// ```
/// let error = ninjson::parse("[1,]").unwrap_err();
/// assert_eq!(error.to_string(), "expected a value at byte 3");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    message: &'static str,
    at: usize,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.message, self.at)
    }
}

impl std::error::Error for Error {}

fn group(bytes: &[u8], from: usize) -> Option<(usize, u64)> {
    let word = bytes.get(from..)?.first_chunk::<8>()?;
    let word = u64::from_le_bytes(*word) ^ (ONES * 0x30);
    let other = (word.wrapping_add(ONES * 0x76) | word) & HIGH;
    let count = other.trailing_zeros() / 8;
    let digits = word.unbounded_shl(64 - count * 8);
    let pairs = digits.wrapping_mul(10).wrapping_add(digits >> 8);
    let value = (pairs & HALVES)
        .wrapping_mul((1_000_000 << 32) + 100)
        .wrapping_add((pairs >> 16 & HALVES).wrapping_mul((10_000 << 32) + 1))
        >> 32;
    Some((count as usize, value))
}

fn digits(bytes: &[u8], from: usize, sum: u64) -> (usize, u64) {
    let mut at = from;
    let mut value = sum;
    while let Some(digit) = bytes
        .get(at)
        .map(|byte| byte.wrapping_sub(b'0'))
        .filter(|&digit| digit < 10)
    {
        value = value.wrapping_mul(10).wrapping_add(u64::from(digit));
        at += 1;
    }
    (at, value)
}

fn places(bytes: &[u8], from: usize, sum: u64) -> (usize, u64) {
    let Some((8, high)) = group(bytes, from) else {
        return digits(bytes, from, sum);
    };
    let value = sum.wrapping_mul(PLACES[8]).wrapping_add(high);
    let Some((count, low)) = group(bytes, from + 8) else {
        return digits(bytes, from + 8, value);
    };
    digits(
        bytes,
        from + 8 + count,
        value.wrapping_mul(PLACES[count]).wrapping_add(low),
    )
}

#[inline(never)]
fn zeros(bytes: &[u8], from: usize) -> usize {
    bytes
        .iter()
        .skip(from)
        .take_while(|&&byte| byte == b'0')
        .count()
}

#[inline(never)]
fn closing(rest: &[u8]) -> Result<usize, usize> {
    let found = find_special(rest).unwrap_or(rest.len());
    if rest.get(found) == Some(&b'"') {
        Ok(found)
    } else {
        Err(found)
    }
}

fn integer(digits: &str, negative: bool) -> Option<Number> {
    if !negative && let Ok(value) = digits.parse() {
        return Some(Number::Unsigned(value));
    }
    digits
        .parse::<u128>()
        .ok()
        .filter(|&magnitude| !negative || magnitude <= i128::MIN.unsigned_abs())
        .map(|magnitude| {
            Number::Wide(Wide {
                negative,
                magnitude: magnitude.to_ne_bytes(),
            })
        })
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    spare: String,
}

impl Reader<'_> {
    fn fail<T>(&self, message: &'static str) -> Result<T, Error> {
        Err(Error {
            message,
            at: self.at,
        })
    }

    fn rest(&self) -> &[u8] {
        self.text.as_bytes().get(self.at..).unwrap_or_default()
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn blank(&mut self) {
        let bytes = self.text.as_bytes();
        let mut at = self.at;
        while matches!(bytes.get(at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            at += 1;
        }
        self.at = at;
    }

    fn value<T>(&mut self, depth: usize, put: impl FnOnce(Value) -> T) -> Result<T, Error> {
        self.blank();
        match self.peek() {
            None => self.fail("unexpected end of input"),
            Some(b'n') => self.word("null").map(|()| put(Value::Null)),
            Some(b't') => self.word("true").map(|()| put(Value::Bool(true))),
            Some(b'f') => self.word("false").map(|()| put(Value::Bool(false))),
            Some(b'"') => match self.plain() {
                Ok(text) => Ok(put(Value::String(text))),
                Err(found) => self.decoded(found).map(|text| put(Value::String(text))),
            },
            Some(b'[') => self.array(depth).map(|items| put(Value::Array(items))),
            Some(b'{') => self.object(depth).map(|fields| put(Value::Object(fields))),
            Some(b'-' | b'0'..=b'9') => {
                let (point, whole) = digits(self.text.as_bytes(), self.first(), 0);
                match self.whole(point, whole) {
                    Some(number) => Ok(put(Value::Number(number))),
                    None => self.decimal(point, whole, |number| put(Value::Number(number))),
                }
            }
            Some(_) => self.fail("expected a value"),
        }
    }

    fn word(&mut self, word: &str) -> Result<(), Error> {
        if self.rest().starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(())
        } else {
            self.fail("expected a value")
        }
    }

    fn enter(&mut self, depth: usize) -> Result<usize, Error> {
        if depth <= 1 {
            return self.fail("nested too deeply");
        }
        self.at += 1;
        self.blank();
        Ok(depth - 1)
    }

    fn array(&mut self, depth: usize) -> Result<Vec<Value>, Error> {
        let inner = self.enter(depth)?;
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(items);
        }
        loop {
            self.value(inner, |value| items.push(value))?;
            self.blank();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(items);
                }
                _ => return self.fail("expected `,` or `]`"),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Map, Error> {
        let inner = self.enter(depth)?;
        let mut fields = Map::new();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(fields);
        }
        loop {
            self.blank();
            if self.peek() != Some(b'"') {
                return self.fail("expected a key");
            }
            let key = self.string()?;
            self.blank();
            if self.peek() != Some(b':') {
                return self.fail("expected `:`");
            }
            self.at += 1;
            self.value(inner, |value| {
                fields.insert(key, value);
            })?;
            self.blank();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(fields);
                }
                _ => return self.fail("expected `,` or `}`"),
            }
        }
    }

    #[inline]
    fn plain(&mut self) -> Result<String, usize> {
        let start = self.at + 1;
        let found = closing(self.text.as_bytes().get(start..).unwrap_or_default())?;
        self.at = start + found + 1;
        Ok(self
            .text
            .get(start..start + found)
            .unwrap_or_default()
            .to_owned())
    }

    #[inline(never)]
    fn string(&mut self) -> Result<String, Error> {
        match self.plain() {
            Ok(text) => Ok(text),
            Err(found) => self.decoded(found),
        }
    }

    #[inline(never)]
    fn decoded(&mut self, plain: usize) -> Result<String, Error> {
        let bytes = self.text.as_bytes();
        let mut at = self.at + 1;
        let mut found = plain;
        self.spare.clear();
        loop {
            let rest = self.text.get(at..).unwrap_or_default();
            if let Some(word) = rest.get(..8).filter(|_| found < 8) {
                let end = self.spare.len() + found;
                self.spare.push_str(word);
                self.spare.truncate(end);
            } else {
                self.spare.push_str(rest.get(..found).unwrap_or_default());
            }
            at += found;
            match bytes.get(at) {
                Some(b'\\') => {}
                Some(b'"') => {
                    self.at = at + 1;
                    return Ok(self.spare.clone());
                }
                special => {
                    self.at = at;
                    return self.fail(if special.is_some() {
                        "control character in a string"
                    } else {
                        "unterminated string"
                    });
                }
            }
            while bytes.get(at) == Some(&b'\\') {
                let letter = bytes.get(at + 1).copied().unwrap_or_default();
                let decoded = LETTERS[usize::from(letter)];
                if decoded != 0 {
                    self.spare.push(char::from(decoded));
                    at += 2;
                } else if letter == b'u' {
                    self.at = at + 2;
                    let decoded = self.unicode()?;
                    self.spare.push(decoded);
                    at = self.at;
                } else {
                    self.at = at + 1;
                    return self.fail("invalid escape");
                }
            }
            let rest = bytes.get(at..).unwrap_or_default();
            found = find_special(rest).unwrap_or(rest.len());
        }
    }

    fn hex4(&mut self) -> Result<u32, Error> {
        let Some(digits) = self.rest().first_chunk::<4>() else {
            return self.fail("invalid \\u escape");
        };
        let [a, b, c, d] = digits.map(|digit| u32::from(NIBBLES[usize::from(digit)]));
        if a | b | c | d > 0xf {
            return self.fail("invalid \\u escape");
        }
        self.at += 4;
        Ok(a << 12 | b << 8 | c << 4 | d)
    }

    fn unicode(&mut self) -> Result<char, Error> {
        let start = self.at;
        let first = self.hex4()?;
        let code = if (0xd800..=0xdbff).contains(&first) && self.rest().starts_with(b"\\u") {
            self.at += 2;
            let second = self.hex4()?;
            if (0xdc00..=0xdfff).contains(&second) {
                0x1_0000 + ((first - 0xd800) << 10) + (second - 0xdc00)
            } else {
                first
            }
        } else {
            first
        };
        if let Some(decoded) = char::from_u32(code) {
            Ok(decoded)
        } else {
            self.at = start;
            self.fail("lone surrogate in a \\u escape")
        }
    }

    fn first(&self) -> usize {
        self.at + usize::from(self.peek() == Some(b'-'))
    }

    #[inline]
    fn whole(&mut self, point: usize, whole: u64) -> Option<Number> {
        let bytes = self.text.as_bytes();
        let first = self.first();
        let negative = first != self.at;
        let plain = (point - first).wrapping_sub(1) < 19
            && (point == first + 1 || bytes.get(first) != Some(&b'0'))
            && !matches!(bytes.get(point), Some(b'.' | b'e' | b'E'));
        if plain && !negative {
            self.at = point;
            Some(Number::Unsigned(whole))
        } else if plain && whole.wrapping_sub(1) < 1 << 63 {
            self.at = point;
            Some(Number::Signed(0i64.wrapping_sub_unsigned(whole)))
        } else {
            None
        }
    }

    #[inline(never)]
    fn decimal<T>(
        &mut self,
        point: usize,
        whole: u64,
        put: impl FnOnce(Number) -> T,
    ) -> Result<T, Error> {
        let bytes = self.text.as_bytes();
        let start = self.at;
        let first = self.first();
        if point == first || (point > first + 1 && bytes.get(first) == Some(&b'0')) {
            self.at = point;
            return self.fail("invalid number");
        }
        let fraction = bytes.get(point) == Some(&b'.');
        let (mark, mantissa) = if fraction {
            places(bytes, point + 1, whole)
        } else {
            (point, whole)
        };
        if fraction && mark == point + 1 {
            self.at = mark;
            return self.fail("invalid number");
        }
        let exponent = matches!(bytes.get(mark), Some(b'e' | b'E'));
        let (end, power) = if exponent {
            self.exponent(mark + 1)?
        } else {
            (mark, Some(0))
        };
        let negative = first != start;
        let text = self.text;
        let text = || text.get(start..end).unwrap_or_default();
        let count = mark - first - usize::from(fraction);
        let number = if fraction || exponent {
            None
        } else {
            integer(self.text.get(first..end).unwrap_or_default(), negative)
        }
        .or_else(|| {
            let shift = power?.wrapping_sub((count - (point - first)) as i64);
            if count <= 15 && (-22..=22).contains(&shift) {
                let ten = TENS[shift.unsigned_abs() as usize];
                Some(if shift < 0 {
                    mantissa as f64 / ten
                } else {
                    mantissa as f64 * ten
                })
            } else if count <= 19
                || (bytes.get(first) == Some(&b'0') && count - zeros(bytes, point + 1) <= 20)
            {
                nearest(mantissa, shift)
            } else {
                None
            }
            .map(|value| Number::Float(f64::from_bits(value.to_bits() | u64::from(negative) << 63)))
        })
        .or_else(|| {
            text()
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .map(Number::Float)
        });
        if let Some(number) = number {
            self.at = end;
            Ok(put(number))
        } else {
            self.fail("number out of range")
        }
    }

    fn exponent(&mut self, from: usize) -> Result<(usize, Option<i64>), Error> {
        let bytes = self.text.as_bytes();
        let sign = bytes.get(from);
        let down = sign == Some(&b'-');
        let from = from + usize::from(matches!(sign, Some(b'+' | b'-')));
        let (end, power) = match group(bytes, from) {
            Some((count, power)) if count < 8 => (from + count, power),
            _ => digits(bytes, from, 0),
        };
        if end == from {
            self.at = end;
            return self.fail("invalid number");
        }
        let power = (end - from <= 4).then_some(power as i64);
        Ok((end, power.map(|power| if down { -power } else { power })))
    }
}

/// Reads a JSON text.
///
/// It accepts the JSON of RFC 8259 with at most 127 nested arrays and objects. A
/// repeated key keeps its last value.
///
/// # Errors
///
/// Returns an [`Error`] when the text is not JSON, holds bytes after its value,
/// nests a 128th array or object, holds a number too large for an `f64`, or
/// escapes a surrogate that is not half of a pair.
pub fn parse(text: &str) -> Result<Value, Error> {
    let mut reader = Reader {
        text,
        at: 0,
        spare: String::new(),
    };
    let value = reader.value(DEEPEST, std::convert::identity)?;
    reader.blank();
    if reader.at == text.len() {
        Ok(value)
    } else {
        reader.fail("trailing characters")
    }
}

/// Returns the [`Value`] that [`parse`] reads from the compact JSON of a value.
///
/// ```
/// use std::collections::BTreeMap;
///
/// use ninjson::{Value, to_value};
///
/// let sizes = BTreeMap::from([("a.txt", 120_u64)]);
/// assert_eq!(to_value(&sizes)?.get("a.txt"), Some(&Value::from(120)));
/// # Ok::<(), ninjson::Error>(())
/// ```
///
/// # Errors
///
/// Returns the [`Error`] of [`parse`], with an offset into the compact JSON, when
/// the value nests more than 127 arrays and objects, or when a
/// [`to_json`](ToJson::to_json) does not write exactly one value.
pub fn to_value<T: ToJson + ?Sized>(value: &T) -> Result<Value, Error> {
    parse(&to_string(value))
}
