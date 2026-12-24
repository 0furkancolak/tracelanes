//! Turns the blocks of a row into the few pieces a screen can show.

use std::ops::Range;

use crate::lanes::LaneRow;

/// Spans narrower than this many pixels share a piece with their neighbours.
pub const MIN_PIECE_WIDTH: f32 = 3.;

/// Maps time to pixels: `start` nanoseconds is at the left edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeScale {
    pub start: f64,
    pub nanos_per_pixel: f64,
    pub width: f32,
}

impl TimeScale {
    pub fn new(time: Range<f64>, width: f32) -> Self {
        let nanos_per_pixel = (time.end - time.start).max(1.) / f64::from(width.max(1.));
        Self { start: time.start, nanos_per_pixel, width }
    }

    pub fn end(&self) -> f64 {
        self.start + self.nanos_per_pixel * f64::from(self.width)
    }

    pub fn x(&self, time: f64) -> f32 {
        ((time - self.start) / self.nanos_per_pixel) as f32
    }

    pub fn time(&self, x: f32) -> f64 {
        self.start + f64::from(x) * self.nanos_per_pixel
    }

    /// Cells are as wide as the narrowest piece and fixed in time, so that pieces do not flicker
    /// while the view moves.
    fn cell_nanos(&self) -> f64 {
        self.nanos_per_pixel * f64::from(MIN_PIECE_WIDTH)
    }
}

/// Something to draw in a row, in pixels from the left edge. Never wider than the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub left: f32,
    pub right: f32,
    pub content: PieceContent,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PieceContent {
    Span(usize),
    /// Spans too close together to draw one by one.
    Summary(Failures),
}

/// How many of the spans in a summary failed. Neighbours only join when they agree on this, so a
/// failure stays where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failures {
    None,
    Some,
    All,
}

impl Failures {
    fn new(failed_count: usize, span_count: usize) -> Self {
        match failed_count {
            0 => Self::None,
            count if count == span_count => Self::All,
            _ => Self::Some,
        }
    }

    fn and(self, other: Self) -> Self {
        if self == other { self } else { Self::Some }
    }
}

/// The pieces of one row. The work depends on the width of the view, not on the number of spans.
pub fn merge_row(row: &LaneRow, scale: &TimeScale) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let visible = row.blocks_within(scale.start, scale.end());
    let mut next = visible.start;
    while next < visible.end {
        let group = narrow_group(row, next..visible.end, scale);
        if group.len() <= 1 {
            let block = &row.blocks[next];
            pieces.push(piece(scale, block.start, block.end, PieceContent::Span(block.span)));
            next += 1;
        } else {
            let failures = Failures::new(row.failed_count(group.clone()), group.len());
            let (start, end) = (row.blocks[group.start].start, row.blocks[group.end - 1].end);
            push_summary(&mut pieces, piece(scale, start, end, PieceContent::Summary(failures)));
            next = group.end;
        }
    }
    pieces
}

/// The narrow blocks that start in the same cell as the first one.
fn narrow_group(row: &LaneRow, blocks: Range<usize>, scale: &TimeScale) -> Range<usize> {
    let cell = scale.cell_nanos();
    let is_wide = |index: usize| (row.blocks[index].end - row.blocks[index].start) as f64 >= cell;
    let first = blocks.start;
    if is_wide(first) {
        return first..first + 1;
    }
    let cell_end = ((row.blocks[first].start as f64 / cell).floor() + 1.) * cell;
    let in_cell = row.blocks[blocks].partition_point(|block| (block.start as f64) < cell_end);
    let end = first + in_cell.max(1);
    // Blocks of a row do not overlap, so only the last one can be wide.
    let end = if end - first > 1 && is_wide(end - 1) { end - 1 } else { end };
    first..end
}

fn piece(scale: &TimeScale, start: u64, end: u64, content: PieceContent) -> Piece {
    let left = scale.x(start as f64);
    let right = scale.x(end as f64).max(left + MIN_PIECE_WIDTH);
    Piece { left: left.max(0.), right: right.min(scale.width), content }
}

/// Joins a summary with the one it touches, if their failures agree.
fn push_summary(pieces: &mut Vec<Piece>, piece: Piece) {
    match pieces.last_mut() {
        Some(last) if last.content == piece.content && piece.left - last.right <= 1. => {
            last.right = piece.right;
        }
        _ => pieces.push(piece),
    }
}

/// The pieces of several rows drawn on one line, where only summaries make sense.
pub fn merge_rows<'a>(
    rows: impl IntoIterator<Item = &'a LaneRow>,
    scale: &TimeScale,
    is_error: impl Fn(usize) -> bool,
) -> Vec<Piece> {
    let cell_count = (scale.width / MIN_PIECE_WIDTH).ceil() as usize;
    let mut cells: Vec<Option<Failures>> = vec![None; cell_count];
    for piece in rows.into_iter().flat_map(|row| merge_row(row, scale)) {
        let failures = match piece.content {
            PieceContent::Summary(failures) => failures,
            PieceContent::Span(span) => Failures::new(usize::from(is_error(span)), 1),
        };
        let first = (piece.left / MIN_PIECE_WIDTH) as usize;
        let last = ((piece.right / MIN_PIECE_WIDTH).ceil() as usize).min(cell_count);
        for cell in cells.iter_mut().take(last).skip(first) {
            *cell = Some(cell.map_or(failures, |so_far| so_far.and(failures)));
        }
    }

    let mut pieces = Vec::new();
    for (index, cell) in cells.into_iter().enumerate() {
        if let Some(failures) = cell {
            let left = index as f32 * MIN_PIECE_WIDTH;
            let right = (left + MIN_PIECE_WIDTH).min(scale.width);
            push_summary(&mut pieces, Piece { left, right, content: PieceContent::Summary(failures) });
        }
    }
    pieces
}

#[cfg(test)]
mod tests {
    use opentelemetry_proto::tonic::trace::v1::Span;

    use super::*;
    use crate::{
        lanes::LaneLayout,
        store::tests::span,
        tree::tests::{failed, tree},
    };

    fn layout(spans: Vec<Span>) -> LaneLayout {
        LaneLayout::new(tree(vec![("web", spans)]))
    }

    /// `count` spans of 1 ns, one every 2 ns.
    fn dense(count: u8) -> Vec<Span> {
        (1..=count).map(|id| span(1, id, 0, u64::from(id) * 2, u64::from(id) * 2 + 1)).collect()
    }

    /// The failures of pieces that must all be summaries.
    fn failures(pieces: &[Piece]) -> Vec<Failures> {
        let failures = |piece: &Piece| match piece.content {
            PieceContent::Summary(failures) => failures,
            PieceContent::Span(span) => panic!("span {span} is not in a summary"),
        };
        pieces.iter().map(failures).collect()
    }

    #[test]
    fn draws_spans_one_by_one_when_they_fit() {
        let layout = layout(dense(5));
        let pieces = merge_row(&layout.lanes[0].rows[0], &TimeScale::new(0. ..10., 100.));
        assert_eq!(pieces.len(), 5);
        assert_eq!((pieces[1].left, pieces[1].right), (20., 30.));
        assert_eq!(pieces[1].content, PieceContent::Span(1));
    }

    #[test]
    fn merges_dense_spans_but_keeps_a_failure_apart() {
        let mut spans = dense(200);
        spans[100] = failed(spans[100].clone());
        let layout = layout(spans);
        let pieces = merge_row(&layout.lanes[0].rows[0], &TimeScale::new(0. ..400., 100.));
        assert_eq!(failures(&pieces), [Failures::None, Failures::Some, Failures::None]);
        // The failure takes one narrow piece, so it stays visible without coloring its neighbours.
        assert!(pieces[1].right - pieces[1].left <= MIN_PIECE_WIDTH + 1.);
    }

    #[test]
    fn keeps_a_wide_span_out_of_the_narrow_ones_before_it() {
        let layout = layout(vec![
            span(1, 1, 0, 0, 1),
            span(1, 2, 0, 2, 3),
            span(1, 3, 0, 4, 800),
            span(1, 4, 0, 900, 1000),
        ]);
        let pieces = merge_row(&layout.lanes[0].rows[0], &TimeScale::new(0. ..1000., 100.));
        let contents: Vec<_> = pieces.iter().map(|piece| piece.content).collect();
        assert_eq!(
            contents,
            [PieceContent::Summary(Failures::None), PieceContent::Span(2), PieceContent::Span(3)]
        );
    }

    #[test]
    fn clips_to_the_view() {
        let layout = layout(vec![span(1, 1, 0, 0, 1000), span(1, 2, 0, 2000, 3000)]);
        let pieces = merge_row(&layout.lanes[0].rows[0], &TimeScale::new(400. ..600., 100.));
        assert_eq!(pieces, [Piece { left: 0., right: 100., content: PieceContent::Span(0) }]);
    }

    #[test]
    fn puts_rows_on_one_line_with_every_failure() {
        let layout =
            layout(vec![span(1, 1, 0, 0, 1000), failed(span(1, 2, 1, 500, 501)), span(1, 3, 1, 100, 200)]);
        assert_eq!(layout.lanes[0].rows.len(), 2);
        let is_error = |span: usize| layout.tree.spans[span].is_error();
        let pieces = merge_rows(&layout.lanes[0].rows, &TimeScale::new(0. ..1000., 300.), is_error);
        assert_eq!(failures(&pieces), [Failures::None, Failures::Some, Failures::None]);
    }
}
