# Architecture

`ninjson` writes values as JSON and reads a JSON text into a tree
of values. It depends on no crate and has no `unsafe`. The crate root
exports the public items. The module `map` is public for the iterators of
`Map`, and the other three modules are private.

```mermaid
flowchart TD
    lib["lib: the public items"] --> write["write: ToJson, Key, Out, KeyOut, Object, Array, append, to_string"]
    lib --> value["value: Value, Number, Wide, Error, parse, to_value"]
    lib --> map["map: Map, Iter, IntoIter"]
    value -- "the fields of an object" --> map
    value -- "find_special, to_string" --> write
    write -- "shortest" --> float["float: Shortest, POWERS, nearest"]
    value -- "nearest" --> float
```

The bytes that the writer produces for a value are the bytes that
serde_json 1.0.157 produces for it, in compact and in indented form.

Other programs read the text that a caller writes, so `float`, `quoted`,
`content`, `escaped`, and `Out::line` in `src/write.rs` and `shortest` in
`src/float.rs` keep their layout. A whole float ends in `.0`, and a float
below 1e-5 or from 1e16 on takes an exponent. The digits of a float are the
fewest that read back as the same value and the closest to it among those,
with the even digit on a tie. Only the quote, the backslash, and the bytes
below 0x20 are escaped, and indented output steps by two spaces.

## Writing

A value writes itself through `ToJson::to_json`, which receives an `Out`.
An `Out` holds the `Vec<u8>` that takes the output, whether the output is
indented, and the number of open containers. `append` and `append_pretty`
build it over a buffer of the caller, and `to_string` and `to_string_pretty`
over a new buffer that they return as a `String`. A caller that writes many
values, such as a printer of one JSON text per line, keeps one buffer and
clears it between the lines.

| Method of `Out` | Output |
| --- | --- |
| `null` | `null` |
| `bool` | `true` or `false` |
| `unsigned`, `signed` | The decimal digits, after a minus sign for a negative value |
| `float` | The layout that [Numbers](#numbers) describes |
| `string` | The quoted text with the escapes that [Strings](#strings) describes |
| `object` | `{`, and an `Object` whose `field` writes a key and a value |
| `array` | `[`, and an `Array` whose `item` writes a value |

`Object` and `Array` borrow the `Out` until they are dropped, and their
`Drop` writes the closing bracket. A `to_json` therefore writes a struct as
one statement, `out.object().field("path", self.path).field("line",
&self.line);`, and the object closes at its end. `field` and `item` write a
comma before every entry but the first. In indented output they also start
a new line with two spaces for each open container before the entry,
`field` puts a colon and a space between the key and the value in place of
the colon, and the closing bracket of a container that holds an entry goes on
a line of its own. An empty container is `{}` or `[]` in both forms.

A key implements `Key`, whose `key` receives a `KeyOut` in place of the
`Out`. `field` writes the quote before the key and the quote after it, and
the methods `string`, `unsigned`, and `signed` of `KeyOut` add escaped text
and digits between them, so a key is one string whatever its `key` calls.
`str` and `String` write their text, and the integer types their digits, so a
`BTreeMap<u16, u64>` is written as an object.

| Type | Written as |
| --- | --- |
| `bool` | `true` or `false` |
| `u8`, `u16`, `u32`, `u64`, `usize`, `i8`, `i16`, `i32`, `i64`, `isize` | A number |
| `f64` | A number, or `null` when it is not finite |
| `str`, `String`, `Cow<str>` | A string |
| `Option<T>` | The value, or `null` |
| `[T]`, `Vec<T>` | An array |
| `BTreeMap<K, V>`, `Map` | An object with its keys in the order of the map |
| `Value`, `Number` | The value they hold, with a `Wide` as the nearest `f64` |
| `&T` | What `T` writes |

## Strings

`find_special` returns the offset of the first byte of a string that needs
an escape, which is a byte below 0x20, the quote, or the backslash. It reads
eight bytes at a time as a little-endian `u64` and marks those bytes with
word arithmetic. `zero` sets the high bit of every zero byte of a word.
`special` passes it the word XORed with 0x22 in every byte and the word
XORed with 0x5c in every byte, which marks the bytes equal to the quote and
to the backslash, and the same subtraction with 0x20 in every byte marks the
bytes below 0x20. A borrow of the subtraction can set a mark above the
lowest marked byte and never below it, so the trailing zeros of the mask
divided by 8 are the offset of the first special byte. The bytes after the
last full word are checked one by one.

`quoted` reserves room for the string and its quotes, and writes the quotes
around `content`, which `KeyOut::string` calls without them. `content`
appends a string without a special byte in one piece. Otherwise it appends
the bytes before the first special byte and goes over the rest in words of
eight bytes. The words without a special byte wait in a run that one
`extend_from_slice` appends. `escaped` writes a word with a special byte
into a buffer of 48 bytes on the stack. For each byte of the word it stores
six bytes there, which are the byte itself or a backslash, the letter of the
escape from the table `ESCAPES`, and `00` with the two hexadecimal digits of
the byte, and it advances by 1 of them for a plain byte, by 2 for an escape
with a letter, and by all 6 for a `\u` escape. The next byte overwrites what
the last one did not use, so the loop over the word has no branch that
depends on its bytes. The bytes after the last full word go through
`escaped` the same way.

| Byte | Escape |
| --- | --- |
| `"` | `\"` |
| `\` | `\\` |
| 0x08, 0x09, 0x0a, 0x0c, 0x0d | `\b`, `\t`, `\n`, `\f`, `\r` |
| Any other byte below 0x20 | `\u00` and two lowercase hexadecimal digits |

Every other byte is written as it is, the slash, U+007F, and the bytes of
the characters past ASCII among them.

## Numbers

`eight` turns a number below 10^8 into its eight decimal digits, one in
each byte of a `u64`, with the first digit in the lowest byte. It puts the
upper and the lower four digits into the two halves of the word, splits both
into pairs of digits with one multiplication, and the four pairs into digits
with another. `sixteen` joins two such words into a `u128` of sixteen
digits.

`unsigned` writes a `u64` below 10^8 through `short`. `short` counts the
zero digits in front of the number through the trailing zero bits of the
word of `eight`, shifts them out, turns the digits into characters, appends
the eight bytes, and truncates the buffer after the last digit. A value
below 10^16 takes the same steps with the word of `sixteen`. A larger value
writes its digits above the sixteenth through `short` and then all sixteen
digits of the rest. `signed` writes a minus sign and the digits of the
absolute value.

`float` writes a value that is not finite as `null`, and zero as `0.0` or
`-0.0`. For any other value, `shortest` of the module `float` gives the
shortest digits that read back as the same `f64`. It follows the method of
zmij 1.0.23, the crate through which serde_json writes an `f64`.

`POWERS` holds the 128 leading bits of every power of ten from 10^-342 to
10^324. The writer takes the powers from 10^-293 up, and the reader the whole
table. `powers` computes the table at compile time. It multiplies a number
of 15 limbs by 5 for the powers from 10^0 up, and divides a number whose
limbs are all ones by 5 for the powers below, and `leading` takes the 128
bits under the highest set bit of each, because a power of ten and the same
power of five differ only by a power of two.

`shortest` splits the bits of the value into the significand and the binary
exponent, and `regular` handles a normal value whose significand is not a
power of two. It takes the binary exponent times 315653, shifted right by 20
bits, as the decimal exponent, which is the binary exponent times the
logarithm of 2 to base 10, rounded down. `scaled` multiplies the significand
by the power of ten of `POWERS` for that exponent, and returns `whole`, a
whole part of 15 or 16 digits, `fraction`, the 64 bits after the point, and
`step`, half of the distance to the next `f64` on the same scale. `regular`
compares the fraction with `half`, which is `step`, and one more for an even
significand, to which a decimal text exactly between two values is read.

| Fraction | Digits |
| --- | --- |
| The fraction plus `half` passes 1 | `whole` plus 1, and no further digit |
| The fraction is below `half` | `whole`, and no further digit |
| Neither | `whole`, and `last`, the fraction times ten rounded to the nearest digit |

Two shortest candidates can lie at the same distance from the value, as
`1860064424682456.2` and `1860064424682456.3` do around
1860064424682456.25. The fraction is then exactly a quarter, and `regular`
takes the even digit 2, as serde_json does.

A power of two has its lower neighbor at half the distance of its upper
one. `irregular` uses the whole `step` above the value and half of it below,
and takes as `last` the greater of the nearest digit and the least digit
that is not below the lower bound, so 2^-24 is written as
`5.960464477539063e-8`. A subnormal value goes through `regular` with the
least binary exponent, -1074, and `subnormal` multiplies its digits by ten
until they reach 10^15, lowers the decimal exponent by one for each step,
and splits the last digit off again.

`float` turns `whole` into sixteen digits with `sixteen`. When `whole` has
16 digits, they are `lead`, the first sixteen digits, and `last` is `tail`,
the seventeenth. When it has 15, `lead` is those 15 digits and `last` after
them. The count of digits is 16 or 17 when `last` follows, and otherwise the
15 or 16 of `whole` less the zeros at their end, which `float` reads from
the leading zero bits of the word. Whether `last` follows, whether `whole`
has 16 digits, and which of the rows above applies change from one value to
the next, so `regular` and `float` choose between their two results with
`std::hint::select_unpredictable`, which compiles to a conditional move in
place of a branch that the processor would predict wrongly.

`float` lays the digits out by the decimal exponent of the first digit,
which is the exponent of `shortest` plus 15 or 16.

| Exponent of the first digit | Layout | Example |
| --- | --- | --- |
| 16 or more | The first digit, the other digits after a point, `e+`, and the exponent | `1.234e+16` |
| 0 to 15, with more digits than the exponent plus one | The digits with a point after the first exponent plus one of them | `1234.5678` |
| 0 to 15, with fewer digits | The digits, zeros up to the point, and `.0` | `1000000000000000.0` |
| -5 to -1 | `0.`, zeros, and the digits | `0.00001` |
| -6 or less | As for 16 or more, with `e-` | `1.5e-6` |

It writes each layout into the buffer itself. It pushes a minus sign and
truncates the buffer before or after that sign. Each part of a layout then
appends a word of a fixed length, such as the sixteen bytes of `lead` or the
eight bytes that hold `e`, the sign, and up to three digits of the exponent,
and truncates the buffer to where the next part starts, so the next part
overwrites the bytes that the part before it wrote past its end.

## Reading

`parse` runs `Reader`, a recursive descent over the bytes of the text that
keeps the offset of the next byte. It skips spaces, tabs, line feeds, and
carriage returns around every value, and refuses bytes that follow the
outermost value.

```mermaid
flowchart TD
    value["Reader::value"] -- "n, t, f" --> word["word: null, true, false"]
    value -- "quote" --> plain["plain: closing"]
    plain -- "an escape or a control byte" --> decoded["decoded"]
    value -- "opening bracket" --> array["array"]
    value -- "opening brace" --> object["object"]
    value -- "minus or digit" --> whole["digits, whole"]
    whole -- "anything but 1 to 19 plain digits" --> decimal["decimal: places, exponent"]
    decimal -- "past one multiplication" --> nearest["float: nearest"]
    decimal -- "20 digits or more, or undecided" --> std["str::parse"]
    array -- "enter" --> value
    object -- "enter" --> value
    object -- "key" --> string["string: plain, decoded"]
    decoded -- "backslash and u" --> unicode["unicode: hex4, surrogate pair"]
```

`value` takes a closure, `put`, and calls it with the value that it reads.
`array` passes a closure that pushes the value onto its `Vec`, `object` one
that inserts it into its map under the key, and `parse` the identity. The
paths of `value` that read a word, a string without an escape, or a whole
number are inlined into those callers, so such a value is built in the place
where it stays, and is not returned from a function and copied there.

`array` and `object` call `enter`, which counts down from `DEEPEST`, 128,
and refuses the container that would bring the count to zero. So 127 nested
containers are read, the 128th is refused with `nested too deeply`, and the
recursion of `value` is bounded.

`plain` reads a string without an escape. `closing` calls `find_special`
for the next quote, backslash, or control byte after the opening quote, and
when that byte is a quote, `plain` copies the text before it in one piece.
Any other string goes to `decoded` with the offset of that byte. `string`
reads the key of an object the same way, with `plain` first and `decoded`
after it.

`decoded` appends the text between special bytes and the decoded characters to
`spare`, a `String` that the reader keeps and clears for every string, and
returns a copy of it with the exact capacity. The buffer grows only for a
string longer than the ones before it. Text of fewer than eight bytes is
appended as the eight bytes that start there, and the buffer is truncated
after the ones that belong to it, because a copy of a fixed length needs no
call. When the text ends within those eight bytes, or a character lies across
their end, the text is appended at its own length.

After a backslash, the table `LETTERS` gives the character of `\"`, `\\`,
`\/`, `\b`, `\f`, `\n`, `\r`, and `\t`, and 0 for every other byte. `unicode`
reads four hexadecimal digits in either case, whose values `hex4` takes from
the table `NIBBLES`. A high surrogate followed by `\u` and a low surrogate
becomes one character, and any other surrogate is refused. Escapes that
follow each other are decoded in a row, and `find_special` looks for the next
special byte only after the last one. A raw byte below 0x20 in a string is
refused.

`digits` walks over a run of decimal digits and adds them to a `u64`, which
wraps past 19 digits. `value` calls it for the digits in front of the point
and passes the offset of their end and their value on. `whole` takes the
number when it has an optional minus sign and 1 to 19 digits that do not
start with a zero, unless the zero is the only digit, and when no point and
no `e` or `E` follows. Without a minus sign that is `Number::Unsigned`, and
with one it is `Number::Signed` when the digits are from 1 to 2^63.

`decimal` reads every other number, `-0` and the whole numbers of 20 digits
or past -2^63 among them. It checks the grammar: an optional minus sign, then
a zero or digits that do not start with a zero, an optional point with at
least one digit, and an optional `e` or `E` with an optional sign and at
least one digit. `places` reads the digits behind the point. `group` loads
eight bytes as a little-endian `u64`, counts the digits at its start, and
turns them into their value with three multiplications. `places` reads one
group and, when all eight bytes are digits, a second one of any count. A
shorter fraction and the digits after the second group go through `digits`.
`exponent` reads the digits of the exponent with `group` or, near the end of
the text, with `digits`, and gives no value when there are more than four of
them.

`integer` takes a number without a point and an exponent. Without a minus sign
it is `Number::Unsigned` when it fits a `u64`. Otherwise it is `Number::Wide`
when it fits a `u128` or, with a minus sign, an `i128`, so `-0` is one too. A
`Wide` holds the sign and the 16 bytes of the absolute value. Bytes need no
alignment of 16, so a `Value` stays at 32 bytes, and the sign tells `-0` from 0.

Every other number is `Number::Float`, the `f64` nearest to the decimal text.
The digits without the point are a whole number, and the exponent less the
count of digits behind the point is the power of ten that it is multiplied by.
`decimal` takes the first row that applies, and puts the sign into the bits of
the result.

| Number | Conversion |
| --- | --- |
| At most 15 digits, the zeros in front among them, and a power from -22 to 22 | One multiplication or division of two `f64` by the power in the table `TENS` |
| At most 19 digits after the zeros in front | `nearest` of the module `float` |
| Any other number, and one that `nearest` leaves undecided | `str::parse::<f64>` |

In the first row both numbers are exact as an `f64`, so the one operation
rounds to the nearest `f64`. An exponent of more than four digits always goes
to the last row, so no exponent overflows.

`nearest` follows the method of Eisel and Lemire. It shifts the digits up to
the highest bit of a `u64` and multiplies them by the 128 bits of `POWERS`
for the power of ten. `wide` holds the upper 128 bits of the 192-bit product.
From its highest set bit on, the first 53 bits are the significand, the next
bit is half of its last place, and `rest` holds the bits below. The powers
from 0 to 55 are exact in `POWERS`, and every other one is cut off after 128
bits, so the true product lies less than two units of the last bit above
`wide`. For a negative power, `wide` is one unit greater, so that a product
exactly on a boundary leaves a `rest` of zero although its power is cut off.
With a `rest` of all zeros or all ones, the true product could lie on either
side of a boundary, and `nearest` returns `None`.

A power from -27 to 27 is decided in every case. 5^27 is below 2^63, so a
product that is not exactly on a boundary is more than two units away from it,
and a `rest` of zero means that the number is exactly on one. Halfway between
two `f64`, the even one is taken. `nearest` also returns `None` for a result
below the least normal `f64` or past the greatest one. The binary exponent
comes from the power times 217706, shifted right by 16 bits, which is the
power times the logarithm of 10 to base 2, rounded down, for every power of
the table.

A number that would be infinite is refused, and one too small for an `f64`
is read as zero.

`object` keeps its fields in a `Map`, so a repeated key keeps its last
value, and an object is written back with its keys in order.

`Error` holds a message and the byte offset where reading stopped, and is
shown as the message, ` at byte `, and the offset.

| Message | Refused input |
| --- | --- |
| `unexpected end of input` | A text that ends where a value starts |
| `expected a value` | A byte that starts no value, and a misspelled `null`, `true`, or `false` |
| ``expected `,` or `]` `` | Anything else after an item of an array |
| `expected a key` | Anything but a string where a key of an object starts |
| ``expected `:` `` | Anything else after a key |
| ``expected `,` or `}` `` | Anything else after a field of an object |
| `nested too deeply` | The 128th nested array or object |
| `unterminated string` | A string without its closing quote |
| `control character in a string` | A raw byte below 0x20 in a string |
| `invalid escape` | A backslash before any byte other than the ones above |
| `invalid \u escape` | Fewer than four hexadecimal digits after `\u` |
| `lone surrogate in a \u escape` | A surrogate that is not half of a pair |
| `invalid number` | A minus sign without digits, a digit after a leading zero, and a point or an exponent without digits |
| `number out of range` | A number too large for an `f64` |
| `trailing characters` | Bytes after the outermost value, such as the `2` of `1 2` and the `x` of `[1]x` |

## Value

`Value` is `Null`, `Bool`, `Number`, `String`, `Array`, or `Object`. `get`
returns a field of an object and `None` for any other value, and `as_str`
the text of a string. `set` puts a field into an object, turns `Null` into
an object first, and returns `false` without a change for any other value.
`From` builds a value from a `u64`, a `&str`, a `String`, or an array of
pairs of a key and a value, which becomes an object.

`as_i128` and `as_u128` of `Number` return a whole number exactly, and `None` for
one outside the type and for a `Float`. They accept the texts that serde_json
1.0.157 reads as an `i128` or a `u128`, so `-0` is 0 as an `i128` and `None` as a
`u128`. A `Wide` is written as the nearest `f64`, and `-0` as `-0.0`, because a
`Value` of serde_json writes them so. Reading that text back gives a `Float`.

`Object` holds a `Map`, a `BTreeMap` from `String` to `Value` in a private
field. Its methods, its iterators `Iter` and `IntoIter`, and its `Debug` show
no type of `std::collections`, so the fields can be stored another way without
a change of the public items. `Iter` gives a key as `&str` for the same reason.

`Value` implements `ToJson`. `to_value` gives the `Value` of anything that
does, by writing it and reading the text back, so its objects hold their
keys in order, while a `to_json` that opens an object writes the keys in the
order of its `field` calls. When `parse` refuses the text, `to_value` returns
that `Error`, whose offset counts the bytes of the compact text. This happens
to a value with more than 127 nested arrays and objects, and to a `to_json`
that does not write exactly one value.

## Tests

`src/tests.rs` pins the layouts of the tables above, the even digit of a float
between two shortest candidates and the digit of a power of two, the integers
on both sides of 8 and of 16 digits, the offset that `find_special` returns
for a special byte at every place of a word, the indentation, the numbers on
both sides of the conditions under which the reader converts a float with one
multiplication or with `nearest`, the whole numbers at the ends of 64 and of
128 bits, the floats halfway between two others and those below the least
normal one, the agreement with `str::parse::<f64>` for 2 to 21 digits and the
exponents from -345 to 310, the text of every short length between two escapes,
the messages and offsets of the refusals, those of `to_value` among them, both
sides of the nesting limit, the quotes around the keys, and the methods of
`Value`, `Number`, and `Map`.
