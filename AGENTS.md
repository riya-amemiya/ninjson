# AI Assistant Guide for ninjson

## Project Overview

`ninjson` is a Rust library that writes values as compact or indented JSON
through the `ToJson` trait, and reads a JSON text into a tree of `Value`.

| Path | Contents |
| --- | --- |
| `src/lib.rs` | The public names |
| `src/write.rs` | `ToJson`, `Key`, `Out`, `KeyOut`, `Object`, `Array`, and the functions that write |
| `src/float.rs` | The shortest digits of an `f64`, the `f64` nearest to a decimal number, and the table of powers of ten |
| `src/value.rs` | `Value`, `Number`, `Wide`, `Error`, `parse`, and `to_value` |
| `src/map.rs` | `Map`, the fields of an object in a `Value`, and its iterators |
| `src/tests.rs` | The unit tests |
| `benches/serde_json.rs` | The rates next to those of `serde_json` |
| `fuzz/` | The fuzz target `compare`, a workspace of its own |

Read [`docs/architecture.md`](docs/architecture.md) before changing the writer
or the reader, and update it in the same change. Read
[`docs/claude/ci.md`](docs/claude/ci.md) before changing a workflow, Dependabot,
or the Mergify rules, or when a CI job fails.

## Commands

```sh
cargo test
cargo +nightly fmt --all
cargo +nightly clippy --all-targets -- -D warnings
cargo bench --bench serde_json
cargo +nightly fuzz run compare -- -runs=100000
```

## Code Conventions

- The crate has no `unsafe`, calls no C code, and has no dependency.
  `serde_json` is a dev-dependency for the benchmark. A new dependency needs
  the approval of the maintainer and an exact version when it is a
  dev-dependency.
- The bytes that the writer produces are part of the API. They are the bytes
  that `serde_json` 1.0.157 produces for the same value, in compact and in
  indented form.
- `parse` takes the JSON of RFC 8259 with at most 127 nested arrays and
  objects. A crafted text never causes a panic, a stack overflow, or work that
  grows faster than the text.
- Every public item carries a doc comment that says what it does and when it
  returns an error. Source files carry no other comment. Add one only when the
  maintainer asks for it.
- Clippy pedantic passes with `-D warnings`. The lints that are off stand in
  `[lints.clippy]` of `Cargo.toml`, and no file adds an `#[allow]`.
- Code, tests, commits, and documentation are in English. Characters outside
  ASCII in tests are written as `\u{...}` escapes.
- A test checks one behavior and is named as a sentence.

## Pull Requests

- Commit messages and pull request titles follow Conventional Commits and are a
  single line.
- Put `!` before the colon of the title of a pull request that breaks the public
  API on purpose, such as `feat!: ...`. Without it the job `semver` fails.
- Open a pull request as soon as the change is written, formatted, and linted.
  CI runs the tests, the fuzzing, and CodeQL.
- Put the `benchmark` label on a pull request that changes the writer or the
  reader, and compare the head with the base. Neither gets slower.
- Describe a change by what it does for this crate. No file, commit, or pull
  request names a project that depends on the crate.
- Only the maintainer pushes a version tag, because the tag publishes the crate.
