//! Who called whom in one trace, and how long each span worked itself.

use std::{collections::HashMap, sync::Arc};

use crate::store::SpanRecord;

/// The spans of one trace. Spans are indices into `spans`, which only grows as more arrive.
#[derive(Debug, Default)]
pub struct SpanTree {
    pub spans: Vec<Arc<SpanRecord>>,
    /// Every span once, by start time. Of two that start together, the longer comes first.
    pub by_start: Vec<usize>,
    /// The caller of each span. None for a root, and for a span whose parent has not arrived.
    pub parents: Vec<Option<usize>>,
    /// The time of each span that no child covers, in nanoseconds.
    pub own_times: Vec<u64>,
    /// Unix time in nanoseconds.
    pub start: u64,
    pub duration: u64,
}

impl SpanTree {
    pub fn new(spans: Vec<Arc<SpanRecord>>) -> Self {
        let mut by_start: Vec<usize> = (0..spans.len()).collect();
        by_start.sort_by_key(|&span| (spans[span].start(), u64::MAX - spans[span].end()));
        let parents = find_parents(&spans);
        let own_times = own_times(&spans, &by_start, &parents);
        let start = by_start.first().map_or(0, |&first| spans[first].start());
        let end = spans.iter().map(|record| record.end()).max().unwrap_or(0);
        Self { spans, by_start, parents, own_times, start, duration: end - start }
    }

    /// Whether each span failed by itself: it is an error, and none of its children is.
    pub fn failure_origins(&self) -> Vec<bool> {
        let mut origins: Vec<bool> = self.spans.iter().map(|record| record.is_error()).collect();
        for (span, parent) in self.parents.iter().enumerate() {
            if let Some(parent) = *parent
                && self.spans[span].is_error()
            {
                origins[parent] = false;
            }
        }
        origins
    }
}

fn find_parents(spans: &[Arc<SpanRecord>]) -> Vec<Option<usize>> {
    let mut index_by_id: HashMap<&[u8], usize> = HashMap::with_capacity(spans.len());
    for (index, record) in spans.iter().enumerate() {
        index_by_id.entry(&record.span.span_id).or_insert(index);
    }
    spans
        .iter()
        .enumerate()
        .map(|(index, record)| {
            let parent = index_by_id.get(record.span.parent_span_id.as_slice()).copied();
            parent.filter(|parent| *parent != index)
        })
        .collect()
}

/// Children that overlap each other are not counted twice, because children are met by start time
/// and each only covers what lies after the ones before it.
fn own_times(spans: &[Arc<SpanRecord>], by_start: &[usize], parents: &[Option<usize>]) -> Vec<u64> {
    let mut own_times: Vec<u64> = spans.iter().map(|record| record.duration()).collect();
    let mut covered_until: Vec<u64> = spans.iter().map(|record| record.start()).collect();
    for &span in by_start {
        let Some(parent) = parents[span] else { continue };
        let covered_from = spans[span].start().max(covered_until[parent]);
        let covered_to = spans[span].end().min(spans[parent].end());
        if covered_to > covered_from {
            own_times[parent] -= covered_to - covered_from;
            covered_until[parent] = covered_to;
        }
    }
    own_times
}

#[cfg(test)]
pub mod tests {
    use opentelemetry_proto::tonic::trace::v1::{Span, Status};

    use super::*;
    use crate::store::{
        DEFAULT_CAPACITY_BYTES, Store,
        tests::{batch, span},
    };

    /// A tree of trace 1, from the spans of each service.
    pub fn tree(services: Vec<(&str, Vec<Span>)>) -> SpanTree {
        let mut store = Store::new(DEFAULT_CAPACITY_BYTES);
        for (service, spans) in services {
            store.insert(batch(service, spans));
        }
        SpanTree::new(store.spans(&[1; 16]).unwrap())
    }

    pub fn failed(mut span: Span) -> Span {
        span.status = Some(Status { code: 2, message: String::new() });
        span
    }

    #[test]
    fn counts_overlapping_children_once_and_clips_them_to_the_parent() {
        let tree = tree(vec![(
            "web",
            vec![
                span(1, 1, 0, 0, 100),
                span(1, 2, 1, 10, 40),
                span(1, 3, 1, 20, 50),  // overlaps the one before
                span(1, 4, 1, 25, 30),  // inside both
                span(1, 5, 1, 90, 130), // outlives its parent
            ],
        )]);
        assert_eq!(tree.own_times, [50, 30, 30, 5, 40]);
        assert_eq!((tree.start, tree.duration), (0, 130));
    }

    #[test]
    fn finds_callers_despite_orphans_cycles_self_parents_and_duplicates() {
        let tree = tree(vec![(
            "web",
            vec![
                span(1, 1, 0, 0, 100),
                span(1, 2, 99, 5, 10), // parent never arrived
                span(1, 3, 4, 20, 30), // 3 and 4 are each other's parent
                span(1, 4, 3, 21, 30),
                span(1, 5, 5, 40, 50), // its own parent
                span(1, 1, 0, 0, 100), // sent twice
                span(1, 6, 1, 60, 70),
            ],
        )]);
        assert_eq!(tree.parents, [None, None, Some(3), Some(2), None, None, Some(0)]);
        assert_eq!(tree.own_times[4], 10);
    }

    #[test]
    fn a_failure_starts_where_no_child_failed() {
        let tree = tree(vec![(
            "web",
            vec![
                failed(span(1, 1, 0, 0, 100)),
                failed(span(1, 2, 1, 10, 40)),
                span(1, 3, 2, 20, 30),
                failed(span(1, 4, 3, 21, 22)),
            ],
        )]);
        assert_eq!(tree.failure_origins(), [false, true, false, true]);
    }

    #[test]
    fn accepts_an_empty_trace() {
        let empty = SpanTree::new(Vec::new());
        assert_eq!((empty.by_start.len(), empty.duration), (0, 0));
    }
}
