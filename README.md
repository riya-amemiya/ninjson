# ninjson

JSON writer and reader in Rust. It writes a value as compact or indented JSON through the `ToJson` trait, and reads a JSON text into a tree of `Value`. The crate has no dependencies and no `unsafe`.

## Installation

```bash
cargo add ninjson
```

## Usage

```rust
use ninjson::{Out, ToJson, Value};

struct Hit<'a> {
    path: &'a str,
    line: u64,
}

impl ToJson for Hit<'_> {
    fn to_json(&self, out: &mut Out<'_>) {
        out.object()
            .field("path", self.path)
            .field("line", &self.line);
    }
}

fn main() -> Result<(), ninjson::Error> {
    let hit = Hit {
        path: "src/lib.rs",
        line: 7,
    };
    assert_eq!(ninjson::to_string(&hit), r#"{"path":"src/lib.rs","line":7}"#);

    let mut header = ninjson::parse(r#"{"typ":"JWT","alg":"RS256"}"#)?;
    assert_eq!(header.get("alg").and_then(Value::as_str), Some("RS256"));
    assert!(header.set("alg", Value::from("HS256")));
    assert_eq!(ninjson::to_string(&header), r#"{"alg":"HS256","typ":"JWT"}"#);
    Ok(())
}
```

## Contents

| Item                                                       | Contents                                                                                           |
| ---------------------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| `ToJson`                                                   | The trait of a value that writes itself as JSON                                                    |
| `Out`, `Object`, `Array`                                   | The writer that `ToJson::to_json` receives, and the open object and array that it hands out        |
| `Key`, `KeyOut`                                            | The trait of an object key, which strings and integers implement, and the writer that it receives  |
| `to_string`, `to_string_pretty`                            | Compact and indented JSON of a value as a `String`                                                 |
| `append`, `append_pretty`                                  | The same output added to a `Vec<u8>`, which a caller that writes many values keeps and reuses      |
| `parse`                                                    | Reads a JSON text into a `Value`                                                                   |
| `Value`                                                    | The tree of a JSON text, with `get`, `as_str`, and `set`                                           |
| `Number`, `Wide`                                           | A number of a JSON text, with `as_f64`, `as_i128`, and `as_u128`                                   |
| `Map`                                                      | The fields of an object in a `Value`, with `get`, `get_mut`, `insert`, `remove`, and `iter`        |
| `to_value`                                                 | The `Value` of anything that implements `ToJson`, or the reason for which `parse` refuses its text |
| `Error`                                                    | The reason for which a text is refused, with the byte offset where reading stopped                 |

`ToJson` is implemented for `bool`, the integer types, `f64`, `str`, `String`, `Cow<str>`, `Option`, slices, `Vec`, `BTreeMap`, `Value`, `Number`, `Map`, and references to them. A struct implements it by opening an object with `Out::object` and naming its fields in order.

Indented output puts every field and item on its own line after two spaces per level. A whole `f64` is written with `.0`, a value below 1e-5 or from 1e16 on with an exponent, and a value that is not finite as `null`. A string escapes the quote, the backslash, and the characters below U+0020, and nothing else. The quotes around a key come from the crate, so an integer key is quoted, and so is whatever an own `Key` writes.

`parse` accepts the JSON of RFC 8259 with at most 127 nested arrays and objects. A whole number is read as `u64` or as a negative `i64`, and any other number as the nearest `f64`. A whole number outside both ranges that fits a `u128` or an `i128` keeps its value, as `-0` does, and is written back as the nearest `f64`. `Number::as_i128` and `Number::as_u128` return the exact value of a whole number. An object keeps its fields sorted by key, and the last value of a repeated key.

[docs/architecture.md](https://github.com/riya-amemiya/ninjson/blob/main/docs/architecture.md) explains how the writer and the reader work.

## Development

```bash
cargo test
cargo +nightly fmt --all -- --check
cargo +nightly clippy --all-targets -- -D warnings
```

`cargo bench --bench serde_json` reads and writes generated texts with this crate and with `serde_json` in turn, and prints the median rate of both for each kind of text. The `benchmark` label on a pull request runs it on macOS and Linux for the base and the head. `serde_json` reads some numbers with a fraction as a neighbor of the nearest `f64` unless its feature `float_roundtrip` is on, and the benchmark uses it with its default features.

The fuzz target `compare` reads the same text with this crate and with `serde_json` and fails when one of them refuses a text that the other accepts, when the two write a different text, or when they read a number as a different `i128` or `u128`. It needs [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz).

```bash
cargo +nightly fuzz run compare
```

## License

[MIT](LICENSE)
