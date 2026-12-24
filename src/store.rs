//! Bounded in-memory trace store. Plain data, no UI and no network.

use std::{
    collections::{HashMap, VecDeque},
    mem::size_of,
    sync::Arc,
};

use opentelemetry_proto::tonic::{
    common::v1::{InstrumentationScope, KeyValue, any_value::Value},
    trace::v1::{ResourceSpans, Span, status::StatusCode},
};
use prost::Message;

pub type TraceId = [u8; 16];

/// Approximate heap use, see `cost`.
pub const DEFAULT_CAPACITY_BYTES: usize = 512 * 1024 * 1024;

/// What the spans of one resource and scope share.
#[derive(Debug)]
pub struct Origin {
    pub service: Arc<str>,
    pub resource: Vec<KeyValue>,
    pub scope: Option<InstrumentationScope>,
}

#[derive(Debug)]
pub struct SpanRecord {
    pub origin: Arc<Origin>,
    pub span: Span,
}

/// Times are Unix time in nanoseconds.
impl SpanRecord {
    pub fn start(&self) -> u64 {
        self.span.start_time_unix_nano
    }

    /// Never before the start: an unfinished or skewed span counts as zero length.
    pub fn end(&self) -> u64 {
        self.span.end_time_unix_nano.max(self.start())
    }

    pub fn duration(&self) -> u64 {
        self.end() - self.start()
    }

    pub fn is_error(&self) -> bool {
        self.span.status.as_ref().is_some_and(|status| status.code == StatusCode::Error as i32)
    }

    /// Rough heap size: the payload plus the structs prost decodes it into.
    fn cost(&self) -> usize {
        let attributes = self.span.attributes.len()
            + self.span.events.iter().map(|event| 1 + event.attributes.len()).sum::<usize>()
            + self.span.links.iter().map(|link| 1 + link.attributes.len()).sum::<usize>();
        size_of::<Self>() + self.span.encoded_len() + attributes * size_of::<KeyValue>()
    }
}

#[derive(Debug)]
struct Trace {
    spans: Vec<Arc<SpanRecord>>,
    bytes: usize,
    /// Index of the span that names the trace.
    root: usize,
    start: u64,
    end: u64,
    error_count: usize,
}

impl Trace {
    fn new() -> Self {
        Self { spans: Vec::new(), bytes: 0, root: 0, start: u64::MAX, end: 0, error_count: 0 }
    }

    fn add(&mut self, record: SpanRecord, cost: usize) {
        self.start = self.start.min(record.start());
        self.end = self.end.max(record.end());
        self.error_count += usize::from(record.is_error());
        self.bytes += cost;
        if self.spans.get(self.root).is_some_and(|root| names_trace_better(&record, root)) {
            self.root = self.spans.len();
        }
        self.spans.push(Arc::new(record));
    }
}

/// A parentless span names the trace; until one arrives, the earliest span does.
fn names_trace_better(candidate: &SpanRecord, current: &SpanRecord) -> bool {
    let has_parent = |record: &SpanRecord| !record.span.parent_span_id.is_empty();
    (has_parent(candidate), candidate.start()) < (has_parent(current), current.start())
}

/// `start` is Unix time and `duration` a length, both in nanoseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct TraceSummary {
    pub id: TraceId,
    pub name: String,
    pub service: Arc<str>,
    pub start: u64,
    pub duration: u64,
    pub span_count: usize,
    pub error_count: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StoreStats {
    pub stored_spans: usize,
    /// Traces removed to stay within the capacity.
    pub evicted_traces: usize,
    /// Spans refused: invalid ids, or one trace larger than the capacity.
    pub rejected_spans: usize,
}

#[derive(Debug)]
pub struct Store {
    traces: HashMap<TraceId, Trace>,
    /// Oldest first, by arrival of the first span.
    order: VecDeque<TraceId>,
    capacity: usize,
    bytes: usize,
    stats: StoreStats,
}

impl Store {
    pub fn new(capacity: usize) -> Self {
        Self {
            traces: HashMap::new(),
            order: VecDeque::new(),
            capacity,
            bytes: 0,
            stats: StoreStats::default(),
        }
    }

    /// Adds spans and returns how many were rejected.
    pub fn insert(&mut self, batch: Vec<ResourceSpans>) -> usize {
        let rejected_before = self.stats.rejected_spans;
        for resource_spans in batch {
            let resource = resource_spans.resource.map(|r| r.attributes).unwrap_or_default();
            let service: Arc<str> = service_name(&resource).into();
            for scope_spans in resource_spans.scope_spans {
                let origin = Arc::new(Origin {
                    service: service.clone(),
                    resource: resource.clone(),
                    scope: scope_spans.scope,
                });
                for span in scope_spans.spans {
                    self.insert_span(SpanRecord { origin: origin.clone(), span });
                }
            }
        }
        self.stats.rejected_spans - rejected_before
    }

    fn insert_span(&mut self, record: SpanRecord) {
        let Some(trace_id) = valid_trace_id(&record.span) else {
            self.stats.rejected_spans += 1;
            return;
        };
        let cost = record.cost();
        if !self.make_room(cost, trace_id) {
            self.stats.rejected_spans += 1;
            return;
        }

        let trace = self.traces.entry(trace_id).or_insert_with(|| {
            self.order.push_back(trace_id);
            Trace::new()
        });
        trace.add(record, cost);
        self.bytes += cost;
        self.stats.stored_spans += 1;
    }

    /// Evicts the oldest traces until `cost` more bytes fit. Never evicts `growing`, the trace
    /// that needs the room, and returns false when only that one is left.
    fn make_room(&mut self, cost: usize, growing: TraceId) -> bool {
        while self.bytes + cost > self.capacity {
            let Some(oldest_other) = self.order.iter().position(|id| *id != growing) else {
                return false;
            };
            self.evict(oldest_other);
        }
        true
    }

    fn evict(&mut self, position: usize) {
        let trace = self.order.remove(position).and_then(|id| self.traces.remove(&id));
        let trace = trace.expect("order and traces hold the same ids");
        self.bytes -= trace.bytes;
        self.stats.stored_spans -= trace.spans.len();
        self.stats.evicted_traces += 1;
    }

    /// Newest trace first.
    pub fn summaries(&self) -> Vec<TraceSummary> {
        self.order
            .iter()
            .rev()
            .map(|id| {
                let trace = &self.traces[id];
                let root = &trace.spans[trace.root];
                TraceSummary {
                    id: *id,
                    name: root.span.name.clone(),
                    service: root.origin.service.clone(),
                    start: trace.start,
                    duration: trace.end - trace.start,
                    span_count: trace.spans.len(),
                    error_count: trace.error_count,
                }
            })
            .collect()
    }

    pub fn spans(&self, id: &TraceId) -> Option<Vec<Arc<SpanRecord>>> {
        self.traces.get(id).map(|trace| trace.spans.clone())
    }

    pub fn stats(&self) -> StoreStats {
        self.stats
    }
}

fn service_name(resource: &[KeyValue]) -> &str {
    resource
        .iter()
        .find(|attribute| attribute.key == "service.name")
        .and_then(|attribute| match attribute.value.as_ref()?.value.as_ref()? {
            Value::StringValue(name) => Some(name.as_str()),
            _ => None,
        })
        .unwrap_or("unknown_service")
}

/// The trace id, if both ids are as OTLP requires: 16 and 8 bytes, and not all zero.
fn valid_trace_id(span: &Span) -> Option<TraceId> {
    let is_zero = |id: &[u8]| id.iter().all(|byte| *byte == 0);
    let trace_id = TraceId::try_from(span.trace_id.as_slice()).ok()?;
    let valid = !is_zero(&trace_id) && span.span_id.len() == 8 && !is_zero(&span.span_id);
    valid.then_some(trace_id)
}

#[cfg(test)]
pub mod tests {
    use opentelemetry_proto::tonic::{
        common::v1::AnyValue, resource::v1::Resource, trace::v1::ScopeSpans, trace::v1::Status,
    };

    use super::*;

    pub fn span(trace: u8, id: u8, parent: u8, start: u64, end: u64) -> Span {
        Span {
            trace_id: vec![trace; 16],
            span_id: vec![id; 8],
            parent_span_id: if parent == 0 { vec![] } else { vec![parent; 8] },
            name: format!("span {id}"),
            start_time_unix_nano: start,
            end_time_unix_nano: end,
            ..Default::default()
        }
    }

    pub fn batch(service: &str, spans: Vec<Span>) -> Vec<ResourceSpans> {
        let value = Some(AnyValue { value: Some(Value::StringValue(service.into())) });
        let name = KeyValue { key: "service.name".into(), value, ..Default::default() };
        vec![ResourceSpans {
            resource: Some(Resource { attributes: vec![name], ..Default::default() }),
            scope_spans: vec![ScopeSpans { spans, ..Default::default() }],
            ..Default::default()
        }]
    }

    #[test]
    fn summarizes_a_trace_that_arrives_child_first() {
        let mut store = Store::new(DEFAULT_CAPACITY_BYTES);
        let mut child = span(1, 2, 1, 120, 180);
        child.status = Some(Status { code: 2, message: String::new() });
        store.insert(batch("db", vec![child]));
        assert_eq!(store.summaries()[0].name, "span 2");
        store.insert(batch("web", vec![span(1, 1, 0, 130, 200)]));

        let list = store.summaries();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].name.as_str(), &*list[0].service), ("span 1", "web"));
        assert_eq!((list[0].start, list[0].duration), (120, 80));
        assert_eq!((list[0].span_count, list[0].error_count), (2, 1));
    }

    #[test]
    fn lists_newest_trace_first_and_clamps_backwards_spans() {
        let mut store = Store::new(DEFAULT_CAPACITY_BYTES);
        store.insert(batch("web", vec![span(1, 1, 0, 100, 0), span(2, 1, 0, 50, 60)]));
        let list = store.summaries();
        assert_eq!([list[0].id[0], list[1].id[0]], [2, 1]);
        assert_eq!(list[1].duration, 0);
    }

    #[test]
    fn rejects_invalid_ids() {
        let mut store = Store::new(DEFAULT_CAPACITY_BYTES);
        let mut short = span(1, 1, 0, 1, 2);
        short.trace_id = vec![1; 4];
        let rejected = store.insert(batch("web", vec![short, span(0, 1, 0, 1, 2), span(1, 0, 0, 1, 2)]));
        assert_eq!((rejected, store.stats().rejected_spans, store.stats().stored_spans), (3, 3, 0));
        assert!(store.summaries().is_empty());
    }

    #[test]
    fn evicts_the_oldest_trace_but_never_the_one_being_written() {
        let origin = Arc::new(Origin { service: "web".into(), resource: vec![], scope: None });
        // A child costs a little more than a root, for its parent id.
        let cost = SpanRecord { origin, span: span(1, 2, 1, 1, 2) }.cost();
        let mut store = Store::new(cost * 3);
        store.insert(batch("web", vec![span(1, 1, 0, 1, 2), span(2, 1, 0, 1, 2), span(3, 1, 0, 1, 2)]));
        assert_eq!(store.stats().evicted_traces, 0);

        // Trace 1 is the oldest and still growing, so 2 and then 3 make room.
        let rejected = store.insert(batch("web", (2..=4).map(|i| span(1, i, 1, 1, 2)).collect()));
        assert_eq!(store.summaries().iter().map(|t| t.id[0]).collect::<Vec<_>>(), [1]);
        assert_eq!(rejected, 1);
        assert_eq!(store.stats(), StoreStats { stored_spans: 3, evicted_traces: 2, rejected_spans: 1 });
        assert!(store.bytes <= store.capacity);
    }
}
