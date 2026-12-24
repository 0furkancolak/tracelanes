//! What went wrong in a span, told once although it is recorded in several places.

use opentelemetry_proto::tonic::{common::v1::KeyValue, trace::v1::span::Event};

use super::format::format_value;
use crate::store::SpanRecord;

#[derive(Debug, PartialEq)]
pub struct Failure {
    pub message: String,
    pub stack_trace: Option<String>,
}

impl Failure {
    /// None for a span that did not fail.
    pub fn of(record: &SpanRecord) -> Option<Self> {
        if !record.is_error() {
            return None;
        }
        let exception = record.span.events.iter().rfind(|event| event.name == "exception");
        let of_exception = |key| exception.and_then(|event| attribute(event, key));
        let status = record.span.status.as_ref().map(|status| status.message.clone());
        let message = status
            .filter(|message| !message.is_empty())
            .or_else(|| of_exception("exception.message"))
            .or_else(|| of_exception("exception.type"))
            .unwrap_or_else(|| "This span failed and gave no reason".into());
        let stack_trace = of_exception("exception.stacktrace").map(|stack| without_message(&stack, &message));
        Some(Self { message, stack_trace })
    }

    /// Whether the message or the stack trace already says this.
    pub fn tells(&self, attribute: &KeyValue) -> bool {
        let value = format_value(attribute.value.as_ref());
        match attribute.key.as_str() {
            "exception.stacktrace" => self.stack_trace.is_some(),
            "exception.message" | "exception.type" => self.message.contains(&value),
            _ => false,
        }
    }
}

fn attribute(event: &Event, key: &str) -> Option<String> {
    let attribute = event.attributes.iter().find(|attribute| attribute.key == key)?;
    let value = format_value(attribute.value.as_ref());
    (!value.is_empty()).then_some(value)
}

/// Most languages repeat the message in the first or the last line.
fn without_message(stack_trace: &str, message: &str) -> String {
    let lines: Vec<_> = stack_trace.lines().filter(|line| !line.contains(message)).collect();
    lines.join("\n").trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use opentelemetry_proto::tonic::{
        common::v1::{AnyValue, any_value::Value},
        trace::v1::Span,
    };

    use super::*;
    use crate::{
        store::tests::span,
        tree::tests::{failed, tree},
    };

    fn failure(span: Span) -> Option<Failure> {
        Failure::of(&tree(vec![("web", vec![span])]).spans[0])
    }

    fn text(key: &str, value: &str) -> KeyValue {
        let value = AnyValue { value: Some(Value::StringValue(value.into())) };
        KeyValue { key: key.into(), value: Some(value), ..Default::default() }
    }

    #[test]
    fn tells_the_message_once() {
        let mut span = failed(span(1, 1, 0, 0, 10));
        span.status.as_mut().unwrap().message = "Timeout: no answer".into();
        let attributes = vec![
            text("exception.type", "Timeout"),
            text("exception.message", "no answer"),
            text("exception.stacktrace", "Traceback:\n  pay.py, line 3\nTimeout: no answer\n"),
            text("exception.escaped", "False"),
        ];
        span.events =
            vec![Event { name: "exception".into(), attributes: attributes.clone(), ..Default::default() }];
        let failure = failure(span).unwrap();
        assert_eq!(failure.message, "Timeout: no answer");
        assert_eq!(failure.stack_trace.as_deref(), Some("Traceback:\n  pay.py, line 3"));
        let left: Vec<_> = attributes.iter().filter(|attribute| !failure.tells(attribute)).collect();
        assert_eq!(left, [&attributes[3]]);
    }

    #[test]
    fn has_a_message_even_without_a_reason() {
        assert_eq!(failure(span(1, 1, 0, 0, 10)), None);
        assert!(!failure(failed(span(1, 1, 0, 0, 10))).unwrap().message.is_empty());
    }
}
