#![no_main]

use libfuzzer_sys::fuzz_target;
use ninjson::{ToJson, parse, to_string, to_string_pretty};
use serde_json::Value;

fn write<T: ToJson>(value: T, other: impl Into<Value>) {
    assert_eq!(to_string(&value), other.into().to_string());
}

fuzz_target!(|data: &[u8]| {
    if data.len() > 65_536 {
        return;
    }
    let text = String::from_utf8_lossy(data);
    match (parse(&text), serde_json::from_str::<Value>(&text)) {
        (Ok(own), Ok(other)) => {
            let written = to_string(&own);
            assert_eq!(written, other.to_string());
            assert_eq!(to_string_pretty(&own), format!("{other:#}"));
            assert_eq!(parse(&written), Ok(own));
        }
        (Err(_), Err(_)) => {}
        (own, other) => panic!("{own:?} {other:?}"),
    }
    write(&*text, &*text);
    for word in data.as_chunks::<8>().0 {
        write(u64::from_le_bytes(*word), u64::from_le_bytes(*word));
        write(i64::from_le_bytes(*word), i64::from_le_bytes(*word));
        write(f64::from_le_bytes(*word), f64::from_le_bytes(*word));
    }
});
