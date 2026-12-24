//! Values as text.

use opentelemetry_proto::tonic::common::v1::{AnyValue, any_value::Value};

/// shortcut: long values are cut for display, add an expand button when people need the rest.
const MAX_VALUE_CHARS: usize = 2_000;

/// Three significant digits: "82 ns", "1.50 µs", "33.1 ms", "412 ms", "3.70 s".
pub fn format_duration(ns: u64) -> String {
    let (value, unit) = match ns {
        0..1_000 => return format!("{ns} ns"),
        1_000..1_000_000 => (ns as f64 / 1e3, "µs"),
        1_000_000..1_000_000_000 => (ns as f64 / 1e6, "ms"),
        _ => (ns as f64 / 1e9, "s"),
    };
    let decimals = match value {
        ..10. => 2,
        10. ..100. => 1,
        _ => 0,
    };
    format!("{value:.decimals$} {unit}")
}

/// "1 span", "12,345 spans"
pub fn format_count(count: usize, noun: &str) -> String {
    let digits = count.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        let digits_left = digits.len() - index;
        if index > 0 && digits_left.is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    format!("{text} {noun}{}", if count == 1 { "" } else { "s" })
}

/// Local wall clock time, or nothing for a timestamp out of range.
pub fn format_time(ns: u64) -> String {
    jiff::Timestamp::from_nanosecond(ns as i128)
        .map(|timestamp| {
            timestamp.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%H:%M:%S").to_string()
        })
        .unwrap_or_default()
}

pub fn format_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn format_value(value: Option<&AnyValue>) -> String {
    match value.and_then(|value| value.value.as_ref()) {
        None => String::new(),
        Some(Value::StringValue(text)) => text.clone(),
        Some(Value::BoolValue(flag)) => flag.to_string(),
        Some(Value::IntValue(number)) => number.to_string(),
        Some(Value::DoubleValue(number)) => number.to_string(),
        Some(Value::BytesValue(bytes)) => format_hex(bytes),
        Some(Value::ArrayValue(array)) => {
            let items: Vec<_> = array.values.iter().map(|item| format_value(Some(item))).collect();
            format!("[{}]", items.join(", "))
        }
        Some(Value::KvlistValue(list)) => {
            let items: Vec<_> = list
                .values
                .iter()
                .map(|entry| format!("{}: {}", entry.key, format_value(entry.value.as_ref())))
                .collect();
            format!("{{{}}}", items.join(", "))
        }
        Some(other) => format!("{other:?}"),
    }
}

/// Cuts a value that is too long to show.
pub fn shorten(mut text: String) -> String {
    if let Some((cut, _)) = text.char_indices().nth(MAX_VALUE_CHARS) {
        let total = text.chars().count();
        text.truncate(cut);
        text.push_str(&format!("… ({total} characters)"));
    }
    text
}

#[cfg(test)]
mod tests {
    use opentelemetry_proto::tonic::common::v1::ArrayValue;

    use super::*;

    #[test]
    fn formats_durations_and_values() {
        assert_eq!(format_duration(999), "999 ns");
        assert_eq!(format_duration(1_500), "1.50 µs");
        assert_eq!([format_duration(33_100_000), format_duration(412_000_000)], ["33.1 ms", "412 ms"]);
        assert_eq!(format_duration(2_500_000_000), "2.50 s");
        assert_eq!(
            [format_count(1, "span"), format_count(0, "span"), format_count(1234567, "span")],
            ["1 span", "0 spans", "1,234,567 spans"]
        );
        let any = |value| AnyValue { value: Some(value) };
        let list = any(Value::ArrayValue(ArrayValue {
            values: vec![any(Value::IntValue(1)), any(Value::StringValue("a".into()))],
        }));
        assert_eq!(format_value(Some(&list)), "[1, a]");
        assert_eq!(format_value(None), "");
    }

    #[test]
    fn shortens_only_long_values_at_a_character_boundary() {
        assert_eq!(shorten("ğ".repeat(MAX_VALUE_CHARS)).chars().count(), MAX_VALUE_CHARS);
        assert!(shorten("ğ".repeat(MAX_VALUE_CHARS + 1)).ends_with("ğ… (2001 characters)"));
    }
}
