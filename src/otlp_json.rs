//! OTLP in JSON: decoding requests and encoding responses.

use opentelemetry_proto::tonic::collector::trace::v1::{
    ExportTraceServiceRequest, ExportTraceServiceResponse,
};
use serde_json::{Value, json};

/// The fields of an `AnyValue`, the value of an attribute.
const ANY_VALUE_FIELDS: [&str; 7] =
    ["stringValue", "boolValue", "intValue", "doubleValue", "arrayValue", "kvlistValue", "bytesValue"];

pub fn decode_request(body: &[u8]) -> serde_json::Result<ExportTraceServiceRequest> {
    serde_json::from_slice(body).or_else(|_| {
        // `opentelemetry-proto` refuses some valid requests, which are rare: only they are read twice.
        let mut request: Value = serde_json::from_slice(body)?;
        tidy(&mut request);
        serde_json::from_value(request)
    })
}

pub fn encode_response(response: ExportTraceServiceResponse) -> String {
    let body = match response.partial_success {
        None => json!({}),
        Some(partial) => json!({ "partialSuccess": {
            "rejectedSpans": partial.rejected_spans.to_string(),
            "errorMessage": partial.error_message,
        }}),
    };
    body.to_string()
}

/// Rewrites what OTLP allows and `opentelemetry-proto` does not read: null for a missing field,
/// empty lists without `values`, unknown fields in an attribute value, and doubles such as "NaN".
fn tidy(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(tidy),
        Value::Object(fields) => {
            fields.retain(|_, field| !field.is_null());
            if let Some(attribute_value) = fields.get_mut("value") {
                tidy_any_value(attribute_value);
            }
            if let Some(Value::Array(items)) = fields.get_mut("values") {
                // Pairs of a key and a value, in a key-value list, have their own "value".
                items.iter_mut().filter(|item| item.get("key").is_none()).for_each(tidy_any_value);
            }
            fields.values_mut().for_each(tidy);
        }
        _ => {}
    }
}

fn tidy_any_value(value: &mut Value) {
    let Value::Object(fields) = value else { return };
    fields.retain(|name, _| ANY_VALUE_FIELDS.contains(&name.as_str()));
    for list in ["arrayValue", "kvlistValue"] {
        if let Some(Value::Object(list)) = fields.get_mut(list) {
            list.entry("values").or_insert(json!([]));
        }
    }
    if fields.get("doubleValue").is_some_and(Value::is_string) {
        let text = fields.remove("doubleValue").unwrap();
        fields.insert("stringValue".into(), text);
    }
}

#[cfg(test)]
mod tests {
    use opentelemetry_proto::tonic::{
        collector::trace::v1::ExportTracePartialSuccess, common::v1::any_value::Value as AnyValue,
        trace::v1::Span,
    };

    use super::*;

    fn decode_span(span: &str) -> Span {
        let body = format!(r#"{{"resourceSpans":[{{"scopeSpans":[{{"spans":[{span}]}}]}}]}}"#);
        let mut request = decode_request(body.as_bytes()).unwrap();
        request.resource_spans.remove(0).scope_spans.remove(0).spans.remove(0)
    }

    fn decode_attribute(value: &str) -> Option<AnyValue> {
        let mut span = decode_span(&format!(r#"{{"attributes":[{{"key":"a","value":{value}}}]}}"#));
        span.attributes.remove(0).value.unwrap().value
    }

    #[test]
    fn reads_hex_ids_and_integers_as_strings_or_numbers() {
        let span = decode_span(
            r#"{"traceId":"5B8EFFF798038103D269B633813FC60C","spanId":"eee19b7ec3c1b174",
                "parentSpanId":"","name":"GET /","kind":2,"startTimeUnixNano":"1544712660000000000",
                "endTimeUnixNano":1544712661000000000,"status":{},"events":[{"name":"e"}]}"#,
        );
        assert_eq!(span.trace_id[..3], [0x5b, 0x8e, 0xff]);
        assert_eq!(span.span_id.len(), 8);
        assert!(span.parent_span_id.is_empty());
        assert_eq!(span.start_time_unix_nano, 1_544_712_660_000_000_000);
        assert_eq!(span.end_time_unix_nano, 1_544_712_661_000_000_000);
        assert_eq!(decode_attribute(r#"{"intValue":"42"}"#), Some(AnyValue::IntValue(42)));
    }

    #[test]
    fn ignores_unknown_fields_and_nulls() {
        let span = decode_span(r#"{"name":"a","future":{"x":[1]},"status":null,"links":null}"#);
        assert_eq!(span.name, "a");
        assert_eq!(decode_attribute(r#"{"future":{"x":1}}"#), None);
        let known_and_unknown = r#"{"future":1,"boolValue":true}"#;
        assert_eq!(decode_attribute(known_and_unknown), Some(AnyValue::BoolValue(true)));
    }

    #[test]
    fn reads_lists_and_doubles_that_are_not_numbers() {
        let Some(AnyValue::ArrayValue(list)) = decode_attribute(r#"{"arrayValue":{}}"#) else { panic!() };
        assert!(list.values.is_empty());
        let nested =
            r#"{"kvlistValue":{"values":[{"key":"k","value":{"arrayValue":{"values":[{"new":1}]}}}]}}"#;
        let Some(AnyValue::KvlistValue(list)) = decode_attribute(nested) else { panic!() };
        assert_eq!(list.values[0].key, "k");
        let text = decode_attribute(r#"{"doubleValue":"NaN"}"#);
        assert_eq!(text, Some(AnyValue::StringValue("NaN".into())));
    }

    #[test]
    fn refuses_what_is_not_a_request() {
        assert!(decode_request(b"nonsense").is_err());
        assert!(
            decode_request(br#"{"resourceSpans":[{"scopeSpans":[{"spans":[{"traceId":"xyz"}]}]}]}"#).is_err()
        );
    }

    #[test]
    fn writes_integers_as_strings_and_leaves_out_what_is_missing() {
        assert_eq!(encode_response(ExportTraceServiceResponse::default()), "{}");
        let partial_success =
            Some(ExportTracePartialSuccess { rejected_spans: 1, error_message: "no".into() });
        let body = encode_response(ExportTraceServiceResponse { partial_success });
        assert!(body.contains(r#""rejectedSpans":"1""#) && body.contains(r#""errorMessage":"no""#));
    }
}
