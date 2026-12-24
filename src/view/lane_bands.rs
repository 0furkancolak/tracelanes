//! Where each lane is and how tall its rows are, in pixels from the top of the first lane.

use std::ops::Range;

use crate::lanes::{LaneLayout, Place};

const ROW_HEIGHT: f32 = 30.;
const BLOCK_SHARE: f32 = 0.8;
const PADDING_TOP: f32 = 12.;
const PADDING_BOTTOM: f32 = 12.;
const GAP: f32 = 6.;
/// A lane with more rows than fit in this height gets lower rows, until it is expanded.
const MAX_ROWS_HEIGHT: f32 = 4. * ROW_HEIGHT;
/// Below this, several rows share a line.
const MIN_LINE_HEIGHT: f32 = 8.;

/// The background of a lane, and the lines inside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaneBand {
    pub top: f32,
    pub height: f32,
    pub line_height: f32,
    row_count: usize,
    rows_per_line: usize,
}

/// A line of blocks inside a lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub lane: usize,
    pub index: usize,
}

impl LaneBand {
    fn new(top: f32, row_count: usize, is_expanded: bool) -> Self {
        let full_height = row_count as f32 * ROW_HEIGHT;
        let (line_height, rows_per_line) = if is_expanded || full_height <= MAX_ROWS_HEIGHT {
            (ROW_HEIGHT, 1)
        } else {
            let max_lines = (MAX_ROWS_HEIGHT / MIN_LINE_HEIGHT) as usize;
            let rows_per_line = row_count.div_ceil(max_lines);
            (MAX_ROWS_HEIGHT / row_count.div_ceil(rows_per_line) as f32, rows_per_line)
        };
        let lines_height = row_count.div_ceil(rows_per_line) as f32 * line_height;
        let height = PADDING_TOP + lines_height + PADDING_BOTTOM;
        Self { top, height, line_height, row_count, rows_per_line }
    }

    pub fn bottom(&self) -> f32 {
        self.top + self.height
    }

    /// Whether expanding shows more than there is now.
    pub fn is_shortened(&self) -> bool {
        self.line_height < ROW_HEIGHT
    }

    pub fn line_of_row(&self, row: usize) -> usize {
        row / self.rows_per_line
    }

    pub fn rows_of_line(&self, line: usize) -> Range<usize> {
        let first = line * self.rows_per_line;
        first..(first + self.rows_per_line).min(self.row_count)
    }

    /// The top of the blocks in a line.
    pub fn line_top(&self, line: usize) -> f32 {
        self.top + PADDING_TOP + line as f32 * self.line_height
    }

    pub fn block_height(&self) -> f32 {
        (self.line_height * BLOCK_SHARE).floor()
    }

    pub fn lines_within(&self, visible: &Range<f32>) -> Range<usize> {
        let line_count = self.row_count.div_ceil(self.rows_per_line);
        let line_at = |y: f32| ((y - self.line_top(0)) / self.line_height).max(0.);
        let first = line_at(visible.start) as usize;
        let last = (line_at(visible.end).ceil() as usize).min(line_count);
        first.min(last)..last
    }
}

#[derive(Debug, Default)]
pub struct LaneBands {
    pub bands: Vec<LaneBand>,
}

impl LaneBands {
    pub fn new(layout: &LaneLayout, expanded_lane: Option<usize>) -> Self {
        let mut top = 0.;
        let mut bands = Vec::with_capacity(layout.lanes.len());
        for (index, lane) in layout.lanes.iter().enumerate() {
            let band = LaneBand::new(top, lane.rows.len(), expanded_lane == Some(index));
            top = band.bottom() + GAP;
            bands.push(band);
        }
        Self { bands }
    }

    pub fn height(&self) -> f32 {
        self.bands.last().map_or(0., |band| band.bottom())
    }

    /// The lanes that overlap a vertical range.
    pub fn visible(&self, visible: &Range<f32>) -> Range<usize> {
        let first = self.bands.partition_point(|band| band.bottom() < visible.start);
        let last = self.bands.partition_point(|band| band.top < visible.end);
        first..last.max(first)
    }

    /// The line under a vertical position. None between blocks.
    pub fn line_at(&self, y: f32) -> Option<Line> {
        let lane = self.bands.partition_point(|band| band.bottom() < y);
        let band = self.bands.get(lane)?;
        let index = ((y - band.line_top(0)) / band.line_height).floor();
        let is_block = index >= 0. && y - band.line_top(index as usize) <= band.block_height();
        let index = index.max(0.) as usize;
        (is_block && index * band.rows_per_line < band.row_count).then_some(Line { lane, index })
    }

    /// Top and bottom of a span's block.
    pub fn block_range(&self, place: Place) -> Range<f32> {
        let band = &self.bands[place.lane];
        let top = band.line_top(band.line_of_row(place.row));
        top..top + band.block_height()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_full_rows_while_they_fit_and_caps_the_height_after_that() {
        let full = LaneBand::new(0., 4, false);
        assert_eq!((full.line_height, full.height, full.is_shortened()), (30., 144., false));
        let many = LaneBand::new(0., 10, false);
        assert_eq!((many.line_height, many.height, many.is_shortened()), (12., 144., true));
        let expanded = LaneBand::new(0., 10, true);
        assert_eq!((expanded.line_height, expanded.height), (30., 324.));
    }

    #[test]
    fn puts_every_row_of_a_crowded_lane_on_some_line() {
        let band = LaneBand::new(0., 500, false);
        assert!(band.height <= 144. && band.line_height >= MIN_LINE_HEIGHT);
        let mut rows = Vec::new();
        for line in band.lines_within(&(0. ..1_000.)) {
            for row in band.rows_of_line(line) {
                assert_eq!(band.line_of_row(row), line);
                rows.push(row);
            }
        }
        assert_eq!(rows, (0..500).collect::<Vec<_>>());
    }

    #[test]
    fn finds_lanes_and_lines_by_position() {
        let first = LaneBand::new(0., 2, false);
        let bands = LaneBands { bands: vec![first, LaneBand::new(first.bottom() + GAP, 1, false)] };
        assert_eq!(bands.line_at(50.), Some(Line { lane: 0, index: 1 }));
        assert_eq!(bands.line_at(first.bottom() + GAP + 20.), Some(Line { lane: 1, index: 0 }));
        assert_eq!([bands.line_at(5.), bands.line_at(80.), bands.line_at(999.)], [None; 3]);
        assert_eq!(bands.visible(&(0. ..50.)), 0..1);
        assert_eq!(bands.visible(&(100. ..900.)), 1..2);
        assert_eq!(bands.block_range(Place { lane: 0, row: 1, block: 0 }), 42. ..66.);
    }
}
