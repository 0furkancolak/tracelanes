//! One lane per service: which spans go in which lane and row, and the calls between lanes.

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
    ops::Range,
    sync::Arc,
};

use crate::tree::SpanTree;

/// A span in a row. Times are nanoseconds since the trace started.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub start: u64,
    pub end: u64,
    pub span: usize,
}

/// Spans that do not overlap, in time order.
#[derive(Debug)]
pub struct LaneRow {
    pub blocks: Vec<Block>,
    /// How many blocks before each one failed, and at the end how many in all.
    failed_before: Vec<u32>,
}

impl LaneRow {
    fn new() -> Self {
        Self { blocks: Vec::new(), failed_before: vec![0] }
    }

    fn push(&mut self, block: Block, failed: bool) {
        let failed_so_far = self.failed_before[self.blocks.len()];
        self.blocks.push(block);
        self.failed_before.push(failed_so_far + u32::from(failed));
    }

    pub fn failed_count(&self, blocks: Range<usize>) -> usize {
        (self.failed_before[blocks.end] - self.failed_before[blocks.start]) as usize
    }

    /// The blocks that overlap a time range.
    pub fn blocks_within(&self, start: f64, end: f64) -> Range<usize> {
        let first = self.blocks.partition_point(|block| (block.end as f64) < start);
        let last = self.blocks.partition_point(|block| (block.start as f64) <= end);
        first..last.max(first)
    }

    /// The block nearest to a time.
    pub fn nearest(&self, time: u64) -> Option<&Block> {
        let after = self.blocks.partition_point(|block| block.start < time);
        let candidates = &self.blocks[after.saturating_sub(1)..(after + 1).min(self.blocks.len())];
        candidates.iter().min_by_key(|block| {
            let gap_before = block.start.saturating_sub(time);
            let gap_after = time.saturating_sub(block.end);
            gap_before.max(gap_after)
        })
    }
}

#[derive(Debug)]
pub struct Lane {
    pub service: Arc<str>,
    /// Without the time its spans waited for calls. Spans that ran at once all count.
    pub own_time: u64,
    pub span_count: usize,
    pub failed_count: usize,
    /// The part of `own_time` in spans that failed by themselves, not because of a call they made.
    pub failed_own_time: Option<u64>,
    pub rows: Vec<LaneRow>,
}

/// Where a span is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub lane: usize,
    pub row: usize,
    /// Position in the row.
    pub block: usize,
}

/// Where to go from a span to the next one.
#[derive(Clone, Copy, Debug)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// A call from one service to another, at the start of the span it caused.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Call {
    pub at: u64,
    pub caller: usize,
    pub callee: usize,
}

/// How much of a trace's work one service did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Share {
    pub own_time: u64,
    /// The part of it in spans that failed by themselves. None if none did.
    pub failed_own_time: Option<u64>,
}

/// Built once per trace, off the main thread. Knows nothing about pixels.
#[derive(Debug, Default)]
pub struct LaneLayout {
    pub tree: SpanTree,
    /// By first appearance.
    pub lanes: Vec<Lane>,
    /// The place of each span.
    pub places: Vec<Place>,
    /// By time.
    pub calls: Vec<Call>,
    /// Those of `calls` that connect two failed spans.
    pub failed_calls: Vec<Call>,
}

impl LaneLayout {
    pub fn new(tree: SpanTree) -> Self {
        let failure_origins = tree.failure_origins();
        let mut lanes: Vec<Lane> = Vec::new();
        let mut free_rows: Vec<FreeRows> = Vec::new();
        let mut lane_by_service: HashMap<&str, usize> = HashMap::new();
        let mut places = vec![Place::default(); tree.spans.len()];

        for &span in &tree.by_start {
            let record = &tree.spans[span];
            let service = &record.origin.service;
            let lane_index = *lane_by_service.entry(service).or_insert_with(|| {
                lanes.push(Lane::new(service.clone()));
                free_rows.push(FreeRows::default());
                lanes.len() - 1
            });
            let lane = &mut lanes[lane_index];
            let block = Block { start: record.start() - tree.start, end: record.end() - tree.start, span };
            let row = free_rows[lane_index].take(block.start, block.end);
            if row == lane.rows.len() {
                lane.rows.push(LaneRow::new());
            }
            places[span] = Place { lane: lane_index, row, block: lane.rows[row].blocks.len() };
            lane.rows[row].push(block, record.is_error());
            lane.own_time += tree.own_times[span];
            lane.span_count += 1;
            lane.failed_count += usize::from(record.is_error());
            if failure_origins[span] {
                *lane.failed_own_time.get_or_insert(0) += tree.own_times[span];
            }
        }

        let calls = calls_between_lanes(&tree, &places);
        let both_failed =
            |call: &&Call| tree.spans[call.caller].is_error() && tree.spans[call.callee].is_error();
        let failed_calls = calls.iter().filter(both_failed).copied().collect();
        Self { tree, lanes, places, calls, failed_calls }
    }

    /// Left and right stay in the row; up and down go to the nearest span in the next row or lane.
    pub fn neighbor(&self, span: usize, direction: Direction) -> Option<usize> {
        let place = self.places[span];
        let rows = &self.lanes[place.lane].rows;
        let blocks = &rows[place.row].blocks;
        let start = self.block(place).start;
        let neighbor = match direction {
            Direction::Left => place.block.checked_sub(1).map(|block| &blocks[block]),
            Direction::Right => blocks.get(place.block + 1),
            Direction::Up => {
                let row_above = match place.row.checked_sub(1) {
                    Some(row) => &rows[row],
                    None => self.lanes[place.lane.checked_sub(1)?].rows.last()?,
                };
                row_above.nearest(start)
            }
            Direction::Down => {
                let first_of_next_lane = || self.lanes.get(place.lane + 1)?.rows.first();
                rows.get(place.row + 1).or_else(first_of_next_lane)?.nearest(start)
            }
        };
        neighbor.map(|block| block.span)
    }

    /// The first span that failed by itself, not because of a call it made.
    pub fn first_failure(&self) -> Option<usize> {
        let origins = self.tree.failure_origins();
        self.tree.by_start.iter().copied().find(|span| origins[*span])
    }

    pub fn shares(&self) -> Arc<[Share]> {
        let share = |lane: &Lane| Share { own_time: lane.own_time, failed_own_time: lane.failed_own_time };
        self.lanes.iter().map(share).collect()
    }

    pub fn block(&self, place: Place) -> &Block {
        &self.lanes[place.lane].rows[place.row].blocks[place.block]
    }
}

impl Lane {
    fn new(service: Arc<str>) -> Self {
        Self { service, own_time: 0, span_count: 0, failed_count: 0, failed_own_time: None, rows: Vec::new() }
    }
}

fn calls_between_lanes(tree: &SpanTree, places: &[Place]) -> Vec<Call> {
    let mut calls = Vec::new();
    for &callee in &tree.by_start {
        if let Some(caller) = tree.parents[callee]
            && places[caller].lane != places[callee].lane
        {
            calls.push(Call { at: tree.spans[callee].start() - tree.start, caller, callee });
        }
    }
    calls
}

/// The calls whose start lies in a time range.
pub fn calls_within(calls: &[Call], start: f64, end: f64) -> &[Call] {
    let first = calls.partition_point(|call| (call.at as f64) < start);
    let last = calls.partition_point(|call| (call.at as f64) <= end);
    &calls[first..last.max(first)]
}

/// Hands out the topmost row that is free, for spans that come by start time. A caller starts before
/// what it calls and still holds its row then, so nested spans end up below it.
#[derive(Default)]
struct FreeRows {
    row_count: usize,
    /// (end of its last span, row)
    busy: BinaryHeap<Reverse<(u64, usize)>>,
    free: BinaryHeap<Reverse<usize>>,
}

impl FreeRows {
    fn take(&mut self, start: u64, end: u64) -> usize {
        while let Some(&Reverse((busy_until, row))) = self.busy.peek()
            && busy_until <= start
        {
            self.busy.pop();
            self.free.push(Reverse(row));
        }
        let row = self.free.pop().map_or(self.row_count, |Reverse(row)| row);
        self.row_count = self.row_count.max(row + 1);
        self.busy.push(Reverse((end, row)));
        row
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{
        store::tests::span,
        tree::tests::{failed, tree},
    };

    /// The start of every block, per row.
    fn starts(lane: &Lane) -> Vec<Vec<u64>> {
        lane.rows.iter().map(|row| row.blocks.iter().map(|block| block.start).collect()).collect()
    }

    #[test]
    fn gives_each_service_a_lane_by_first_appearance_with_its_own_time() {
        let layout = LaneLayout::new(tree(vec![
            ("db", vec![span(1, 3, 2, 20, 30), span(1, 4, 2, 25, 45)]),
            ("cart", vec![span(1, 2, 1, 10, 50)]),
            ("web", vec![span(1, 1, 0, 5, 105)]),
        ]));
        let lanes: Vec<_> = layout.lanes.iter().map(|lane| (&*lane.service, lane.own_time)).collect();
        // The two db spans overlap: cart waited 25 for them, not 30.
        assert_eq!(lanes, [("web", 60), ("cart", 15), ("db", 30)]);
    }

    #[test]
    fn stacks_nested_and_overlapping_spans_and_reuses_free_rows() {
        let layout = LaneLayout::new(tree(vec![(
            "web",
            vec![
                span(1, 1, 0, 0, 100),
                span(1, 2, 1, 0, 40),  // starts with its parent
                span(1, 3, 2, 10, 20), // nested twice
                span(1, 4, 1, 40, 60), // starts when 2 ends
                span(1, 5, 1, 50, 70), // overlaps 4
            ],
        )]));
        assert_eq!(starts(&layout.lanes[0]), [vec![0], vec![0, 40], vec![10, 50]]);
        for (span, place) in layout.places.iter().enumerate() {
            assert_eq!(layout.block(*place).span, span);
        }
    }

    #[test]
    fn connects_only_different_services_and_marks_the_failed_way() {
        let layout = LaneLayout::new(tree(vec![
            ("web", vec![failed(span(1, 1, 0, 0, 100)), span(1, 2, 1, 5, 9)]),
            ("pay", vec![failed(span(1, 3, 1, 10, 50))]),
            ("db", vec![span(1, 4, 3, 20, 30)]),
        ]));
        let ends = |calls: &[Call]| calls.iter().map(|call| (call.caller, call.callee)).collect::<Vec<_>>();
        assert_eq!(ends(&layout.calls), [(0, 2), (2, 3)]);
        assert_eq!(ends(&layout.failed_calls), [(0, 2)]);
        let origins: Vec<_> = layout.lanes.iter().map(|lane| lane.failed_own_time).collect();
        assert_eq!(origins, [None, Some(30), None]);
        assert_eq!(layout.first_failure(), Some(2));
    }

    #[test]
    fn finds_the_nearest_block_in_a_row() {
        let layout = LaneLayout::new(tree(vec![("web", vec![span(1, 1, 0, 0, 10), span(1, 2, 0, 50, 60)])]));
        let row = &layout.lanes[0].rows[0];
        let nearest = |time| row.nearest(time).unwrap().span;
        assert_eq!([nearest(5), nearest(20), nearest(45), nearest(99)], [0, 0, 1, 1]);
    }

    #[test]
    fn walks_through_rows_and_lanes() {
        let layout = LaneLayout::new(tree(vec![
            ("web", vec![span(1, 1, 0, 0, 100), span(1, 2, 1, 10, 20), span(1, 3, 1, 60, 70)]),
            ("db", vec![span(1, 4, 3, 62, 65)]),
        ]));
        assert_eq!(layout.neighbor(0, Direction::Down), Some(1));
        assert_eq!(layout.neighbor(1, Direction::Right), Some(2));
        assert_eq!(layout.neighbor(2, Direction::Left), Some(1));
        assert_eq!(layout.neighbor(2, Direction::Down), Some(3));
        assert_eq!(layout.neighbor(3, Direction::Up), Some(2));
        let outside = [(0, Direction::Up), (3, Direction::Down), (3, Direction::Right)];
        assert!(outside.iter().all(|(span, direction)| layout.neighbor(*span, *direction).is_none()));
    }
}
