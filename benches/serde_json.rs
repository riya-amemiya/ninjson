use std::hint::black_box;
use std::time::{Duration, Instant};

use ninjson::{append, append_pretty, parse, to_string, to_string_pretty};
use serde_json::Value;

const ROUNDS: usize = 101;
const RECORDS: u64 = 4000;
const NUMBERS: usize = 50_000;
const STRINGS: usize = 10_000;
const WORDS: [&str; 12] = [
    "build", "error", "warning", "finished", "test", "passed", "running", "crate", "target",
    "release", "thread", "panicked",
];

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, end: u64) -> u64 {
        self.next() % end
    }

    fn word(&mut self) -> &'static str {
        WORDS[self.below(WORDS.len() as u64) as usize]
    }

    fn sentence(&mut self, gap: &str) -> String {
        (0..4 + self.below(12))
            .map(|_| self.word())
            .collect::<Vec<_>>()
            .join(gap)
    }

    fn record(&mut self, id: u64) -> String {
        format!(
            concat!(
                r#"{{"id":{},"name":"{}","active":{},"parent":{},"size":{},"ratio":{},"#,
                r#""tags":["{}","{}"],"span":{{"line":{},"column":{}}},"message":"{}"}}"#,
            ),
            id,
            self.word(),
            self.below(2) == 0,
            if self.below(4) == 0 { "null" } else { "7" },
            self.below(10_000_000),
            self.below(100_000) as f64 / 1000.0,
            self.word(),
            self.word(),
            self.below(5000),
            self.below(120),
            self.sentence(" "),
        )
    }
}

fn time<T>(run: &mut impl FnMut() -> T) -> Duration {
    let start = Instant::now();
    black_box(run());
    start.elapsed()
}

fn rate(bytes: usize, mut times: Vec<Duration>) -> f64 {
    times.sort_unstable();
    bytes as f64 / times[times.len() / 2].as_secs_f64() / 1e6
}

fn compare<A, B>(
    name: &str,
    bytes: usize,
    mut own: impl FnMut() -> A,
    mut other: impl FnMut() -> B,
) {
    let (own, other) = (0..ROUNDS)
        .map(|_| (time(&mut own), time(&mut other)))
        .unzip();
    let own = rate(bytes, own);
    let other = rate(bytes, other);
    println!(
        "| {name} | {bytes} | {own:.0} | {other:.0} | {:.2} |",
        own / other
    );
}

fn both(name: &str, other: &Value) {
    let text = other.to_string();
    let own = parse(&text).unwrap();
    assert!(to_string(&own) == text, "{name}");
    compare(
        &format!("read {name}"),
        text.len(),
        || parse(&text),
        || serde_json::from_str::<Value>(&text),
    );
    let mut own_buf = Vec::with_capacity(text.len() + 64);
    let mut other_buf = Vec::with_capacity(text.len() + 64);
    compare(
        &format!("write {name}"),
        text.len(),
        || {
            own_buf.clear();
            append(&mut own_buf, &own);
        },
        || {
            other_buf.clear();
            serde_json::to_writer(&mut other_buf, other)
        },
    );
}

fn main() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let records: Vec<String> = (0..RECORDS).map(|id| random.record(id)).collect();
    let array = format!("[{}]", records.join(","));
    let own = parse(&array).unwrap();
    let other: Value = serde_json::from_str(&array).unwrap();
    let indented = format!("{other:#}");
    assert_eq!(to_string_pretty(&own), indented);
    let integers: Vec<u64> = (0..NUMBERS)
        .map(|_| random.next() >> random.below(64))
        .collect();
    let coordinates: Vec<f64> = (0..NUMBERS)
        .map(|_| random.below(360_000_000) as f64 / 1e6 - 180.0)
        .collect();
    let floats: Vec<f64> = (0..NUMBERS)
        .map(|_| f64::from_bits(random.next()))
        .filter(|value| value.is_finite())
        .collect();
    let plain: Vec<String> = (0..STRINGS).map(|_| random.sentence(" ")).collect();
    let quoted: Vec<String> = (0..STRINGS)
        .map(|_| format!("{} \"{}\"\n", random.sentence(" "), random.sentence(" ")))
        .collect();
    let escaped: Vec<String> = (0..STRINGS).map(|_| random.sentence("\n\t")).collect();
    let wide: Vec<String> = (0..STRINGS)
        .map(|_| random.sentence("\u{65e5}\u{672c}\u{8a9e}"))
        .collect();

    println!(
        "| Case | Bytes | {} MB/s | serde_json MB/s | Ratio |",
        env!("CARGO_PKG_NAME")
    );
    println!("| --- | ---: | ---: | ---: | ---: |");
    both("an array of records", &other);
    compare(
        "read an indented array of records",
        indented.len(),
        || parse(&indented),
        || serde_json::from_str::<Value>(&indented),
    );
    let mut own_buf = Vec::with_capacity(indented.len() + 64);
    let mut other_buf = Vec::with_capacity(indented.len() + 64);
    compare(
        "write an indented array of records",
        indented.len(),
        || {
            own_buf.clear();
            append_pretty(&mut own_buf, &own);
        },
        || {
            other_buf.clear();
            serde_json::to_writer_pretty(&mut other_buf, &other)
        },
    );
    compare(
        "read records one by one",
        records.iter().map(String::len).sum(),
        || {
            for record in &records {
                black_box(parse(record).unwrap());
            }
        },
        || {
            for record in &records {
                black_box(serde_json::from_str::<Value>(record).unwrap());
            }
        },
    );
    both("integers", &Value::from(integers));
    both("coordinates", &Value::from(coordinates));
    both("floats of 17 digits", &Value::from(floats));
    both("plain strings", &Value::from(plain));
    both("strings with three escapes", &Value::from(quoted));
    both("strings with escapes at every word", &Value::from(escaped));
    both("strings with Japanese text", &Value::from(wide));
}
