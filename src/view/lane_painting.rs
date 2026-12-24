//! Draws the visible part of the lanes. Works out what to draw first, then paints it.

use std::ops::Range;

use gpui_kit::*;

use super::{
    lane_bands::LaneBands,
    time_axis::{Tick, ticks},
};
use crate::{
    lanes::{Call, LaneLayout, calls_within},
    merge::{Failures, Piece, PieceContent, TimeScale, merge_row, merge_rows},
    theme::LaneColors,
    time_window::TimeWindow,
};

const FONT_SIZE: Pixels = px(13.);
const AXIS_FONT_SIZE: Pixels = px(11.);
const LABEL_PADDING: f32 = 6.;
/// Narrower blocks show no name, because a letter or two says nothing.
const MIN_NAME_WIDTH: f32 = 58.;
const MIN_FAILED_MARK_WIDTH: f32 = 16.;
const MIN_LABELED_HEIGHT: f32 = 16.;
/// Calls closer together than this on average would hide the blocks behind them.
const MIN_CALL_DISTANCE: f32 = 16.;
const FAILURE_STRIPE_SHARE: f32 = 0.2;

/// Where things are, in window coordinates.
#[derive(Clone, Copy, Default)]
pub struct LaneAreas {
    /// The time axis and the lanes, with the service names.
    pub all: Bounds<Pixels>,
    /// The blocks.
    pub plot: Bounds<Pixels>,
}

impl LaneAreas {
    pub const AXIS_HEIGHT: Pixels = px(24.);
    const RIGHT_MARGIN: Pixels = px(24.);

    pub fn new(all: Bounds<Pixels>, label_width: Pixels) -> Self {
        let origin = all.origin + point(label_width, Self::AXIS_HEIGHT);
        let width = (all.size.width - label_width - Self::RIGHT_MARGIN).max(px(1.));
        let height = (all.size.height - Self::AXIS_HEIGHT).max(px(0.));
        Self { all, plot: Bounds::new(origin, size(width, height)) }
    }

    /// The service names and the blocks, without the axis.
    fn lanes(&self) -> Bounds<Pixels> {
        Bounds::from_corners(point(self.all.left(), self.plot.top()), self.all.bottom_right())
    }
}

/// What the lanes show right now.
pub struct LaneScene<'a> {
    pub layout: &'a LaneLayout,
    pub bands: &'a LaneBands,
    pub window: TimeWindow,
    /// How far the lanes are scrolled down.
    pub scroll_top: f32,
    pub selected: Option<usize>,
    pub areas: LaneAreas,
    pub colors: LaneColors,
}

/// Everything to paint, in window coordinates.
pub struct LanePicture {
    areas: LaneAreas,
    colors: LaneColors,
    ticks: Vec<Tick>,
    bands: Vec<Bounds<Pixels>>,
    calls: Vec<PaintedCall>,
    blocks: Vec<PaintedBlock>,
    selection: Option<Bounds<Pixels>>,
    scroll_thumb: Option<Bounds<Pixels>>,
}

struct PaintedCall {
    bounds: Bounds<Pixels>,
    color: Hsla,
}

pub struct PaintedBlock {
    bounds: Bounds<Pixels>,
    color: Hsla,
    /// Marks a summary in which some spans failed.
    failure_stripe: Option<Bounds<Pixels>>,
    label: Option<ShapedLine>,
}

impl LaneScene<'_> {
    pub fn scale(&self) -> TimeScale {
        TimeScale::new(self.window.start..self.window.end, self.areas.plot.size.width.into())
    }

    fn visible(&self) -> Range<f32> {
        self.scroll_top..self.scroll_top + f32::from(self.areas.plot.size.height)
    }

    /// From pixels in the plot and below the first lane's top to window coordinates.
    fn bounds(&self, x: Range<f32>, y: Range<f32>) -> Bounds<Pixels> {
        let origin = self.areas.plot.origin - point(px(0.), px(self.scroll_top));
        Bounds::new(origin + point(px(x.start), px(y.start)), size(px(x.end - x.start), px(y.end - y.start)))
    }

    pub fn is_error(&self, span: usize) -> bool {
        self.layout.tree.spans[span].is_error()
    }

    pub fn pieces(&self, lane: usize, line: usize, scale: &TimeScale) -> Vec<Piece> {
        let rows = &self.layout.lanes[lane].rows[self.bands.bands[lane].rows_of_line(line)];
        match rows {
            [row] => merge_row(row, scale),
            rows => merge_rows(rows, scale, |span| self.is_error(span)),
        }
    }

    /// `blocks` is the memory of the last picture. Tens of thousands of blocks take megabytes, and
    /// macOS is slow to take those back when every frame allocates new ones.
    pub fn picture(&self, mut blocks: Vec<PaintedBlock>, window: &mut Window) -> LanePicture {
        let scale = self.scale();
        let visible = self.visible();
        blocks.clear();
        let visible_lanes = self.bands.visible(&visible);
        let mut bands = Vec::new();
        for lane in visible_lanes {
            let band = &self.bands.bands[lane];
            let mut band_bounds = self.bounds(0. ..0., band.top..band.bottom());
            band_bounds.origin.x = self.areas.all.left();
            band_bounds.size.width = self.areas.all.size.width;
            bands.push(band_bounds);
            for line in band.lines_within(&visible) {
                for piece in self.pieces(lane, line, &scale) {
                    blocks.push(self.block(piece, lane, line, window));
                }
            }
        }
        LanePicture {
            areas: self.areas,
            colors: self.colors,
            ticks: ticks(&scale),
            bands,
            calls: self.calls(&scale),
            blocks,
            selection: self.selection(&scale),
            scroll_thumb: self.scroll_thumb(),
        }
    }

    fn block(&self, piece: Piece, lane: usize, line: usize, window: &mut Window) -> PaintedBlock {
        let band = &self.bands.bands[lane];
        let has_failed = match piece.content {
            PieceContent::Span(span) => self.is_error(span),
            PieceContent::Summary(failures) => failures == Failures::All,
        };
        let color = match piece.content {
            _ if has_failed => self.colors.failed,
            PieceContent::Span(_) => self.colors.service(lane),
            PieceContent::Summary(_) => self.colors.summary(lane),
        };
        let width = piece.right - piece.left;
        // A hairline between neighbours, as long as the block stays wide enough to see.
        let x = piece.left..if width > 4. { piece.right - 1. } else { piece.right };
        let top = band.line_top(line);
        let bottom = top + band.block_height();
        let is_labeled = band.block_height() >= MIN_LABELED_HEIGHT;
        // Too narrow for its mark, a failure stands out by reaching below the others.
        let is_tall = has_failed && (width < MIN_FAILED_MARK_WIDTH || !is_labeled);
        let label = match piece.content {
            PieceContent::Span(span) if is_labeled => self.label(span, has_failed, width, window),
            _ => None,
        };
        let failure_stripe = (piece.content == PieceContent::Summary(Failures::Some)).then(|| {
            let stripe_top = bottom - (band.block_height() * FAILURE_STRIPE_SHARE).max(2.);
            self.bounds(x.clone(), stripe_top..top + band.line_height)
        });
        let bottom = if is_tall { top + band.line_height } else { bottom };
        PaintedBlock { bounds: self.bounds(x, top..bottom), color, failure_stripe, label }
    }

    fn label(&self, span: usize, has_failure: bool, width: f32, window: &mut Window) -> Option<ShapedLine> {
        let name = &self.layout.tree.spans[span].span.name;
        let text = match (has_failure, width >= MIN_NAME_WIDTH) {
            (true, true) => format!("× {name}"),
            (true, false) if width >= MIN_FAILED_MARK_WIDTH => "×".into(),
            (false, true) => name.clone(),
            _ => return None,
        };
        let (color, weight) = if has_failure {
            (self.colors.text_on_failed, FontWeight::SEMIBOLD)
        } else {
            (self.colors.block_text, FontWeight::MEDIUM)
        };
        let padding = if width >= MIN_NAME_WIDTH { LABEL_PADDING } else { 0. };
        Some(shape(text, FONT_SIZE, color, weight, Some(px(width - 2. * padding)), window))
    }

    fn calls(&self, scale: &TimeScale) -> Vec<PaintedCall> {
        let max_count = (scale.width / MIN_CALL_DISTANCE) as usize;
        let mut calls = Vec::new();
        for (all, color, width) in
            [(&self.layout.calls, self.colors.call, 1.), (&self.layout.failed_calls, self.colors.failed, 2.5)]
        {
            let in_view = calls_within(all, scale.start, scale.end());
            if in_view.len() <= max_count {
                calls.extend(in_view.iter().map(|call| self.call(call, scale, color, width)));
            }
        }
        if let Some(selected) = self.selected {
            let of_selected = calls_within(&self.layout.calls, scale.start, scale.end())
                .iter()
                .filter(|call| call.callee == selected || call.caller == selected)
                .take(max_count);
            calls.extend(of_selected.map(|call| self.call(call, scale, self.colors.selection, 1.5)));
        }
        calls
    }

    /// A line from the caller's block to the callee's, which may be in a lane above it.
    fn call(&self, call: &Call, scale: &TimeScale, color: Hsla, width: f32) -> PaintedCall {
        let caller = self.bands.block_range(self.layout.places[call.caller]);
        let callee = self.bands.block_range(self.layout.places[call.callee]);
        let y = if caller.end <= callee.start { caller.end..callee.start } else { callee.end..caller.start };
        let x = scale.x(call.at as f64);
        PaintedCall { bounds: self.bounds(x..x + width, y), color }
    }

    fn selection(&self, scale: &TimeScale) -> Option<Bounds<Pixels>> {
        let place = self.layout.places[self.selected?];
        let block = self.layout.block(place);
        let left = scale.x(block.start as f64);
        let right = scale.x(block.end as f64).max(left + crate::merge::MIN_PIECE_WIDTH);
        let is_in_view = right >= 0. && left <= scale.width;
        // Ends just outside the view, so a long span shows no edge where it has none.
        let x = left.max(-20.)..right.min(scale.width + 20.);
        is_in_view.then(|| self.bounds(x, self.bands.block_range(place)))
    }

    fn scroll_thumb(&self) -> Option<Bounds<Pixels>> {
        let (view, total) = (f32::from(self.areas.plot.size.height), self.bands.height());
        (total > view).then(|| {
            let height = (view * view / total).max(24.);
            let top = (view - height) * self.scroll_top / (total - view);
            let origin = point(self.areas.all.right() - px(8.), self.areas.plot.top() + px(top));
            Bounds::new(origin, size(px(5.), px(height)))
        })
    }
}

impl LanePicture {
    pub fn into_blocks(self) -> Vec<PaintedBlock> {
        self.blocks
    }

    pub fn paint(&self, window: &mut Window, cx: &mut App) {
        let lanes = self.areas.lanes();
        window.with_content_mask(Some(ContentMask { bounds: self.areas.all }), |window| {
            window.paint_layer(|window| self.paint_background(window, cx));
        });
        let plot = Bounds::from_corners(self.areas.plot.origin, lanes.bottom_right());
        window.with_content_mask(Some(ContentMask { bounds: plot }), |window| {
            window.paint_layer(|window| self.paint_blocks(window, cx));
            window.paint_layer(|window| self.paint_foreground(window));
        });
    }

    fn paint_background(&self, window: &mut Window, cx: &mut App) {
        let lanes = self.areas.lanes();
        window.with_content_mask(Some(ContentMask { bounds: lanes }), |window| {
            for band in &self.bands {
                window.paint_quad(fill(*band, self.colors.band));
            }
        });
        for tick in &self.ticks {
            let x = self.areas.plot.left() + px(tick.x);
            let line =
                Bounds::from_corners(point(x, lanes.top() - px(6.)), point(x + px(1.), lanes.bottom()));
            window.paint_quad(fill(line, self.colors.grid));
            let color = window.text_style().color;
            let label = shape(tick.label.clone(), AXIS_FONT_SIZE, color, FontWeight::NORMAL, None, window);
            // A label that would leave the window is dropped rather than cut.
            if x + px(4.) + label.width() <= self.areas.all.right() {
                let origin = point(x + px(4.), self.areas.all.top());
                _ = label.paint(origin, px(16.), TextAlign::Left, None, window, cx);
            }
        }
    }

    fn paint_blocks(&self, window: &mut Window, cx: &mut App) {
        for call in &self.calls {
            window.paint_quad(fill(call.bounds, call.color));
        }
        for block in &self.blocks {
            let size = block.bounds.size;
            let radius = (size.width.min(size.height) / 4.).min(px(3.));
            window.paint_quad(fill(block.bounds, block.color).corner_radii(radius));
            if let Some(stripe) = block.failure_stripe {
                window.paint_quad(fill(stripe, self.colors.failed));
            }
        }
        for block in &self.blocks {
            if let Some(label) = &block.label {
                let padding = ((block.bounds.size.width - label.width()) / 2.).min(px(LABEL_PADDING));
                let origin = block.bounds.origin + point(padding, px(0.));
                _ = label.paint(origin, block.bounds.size.height, TextAlign::Left, None, window, cx);
            }
        }
    }

    fn paint_foreground(&self, window: &mut Window) {
        if let Some(selected) = self.selection {
            let ring = |distance: f32, color: Hsla| {
                outline(selected.dilate(px(distance)), color, BorderStyle::Solid)
                    .border_widths(px(2.))
                    .corner_radii(px(3. + distance))
            };
            window.paint_quad(ring(2., self.colors.band));
            window.paint_quad(ring(4., self.colors.selection));
        }
        if let Some(thumb) = self.scroll_thumb {
            window.paint_quad(fill(thumb, self.colors.call).corner_radii(px(2.5)));
        }
    }
}

/// Text on one line, ending in an ellipsis if it is wider than `max_width`.
pub fn shape(
    text: impl Into<SharedString>,
    font_size: Pixels,
    color: Hsla,
    weight: FontWeight,
    max_width: Option<Pixels>,
    window: &mut Window,
) -> ShapedLine {
    let mut text: SharedString = text.into();
    // Names come from other programs, and a line cannot hold a line break.
    if text.contains('\n') {
        text = text.replace('\n', " ").into();
    }
    let mut style = window.text_style();
    style.color = color;
    style.font_weight = weight;
    let mut run = style.to_run(text.len());
    if let Some(max_width) = max_width {
        let mut wrapper = window.text_system().line_wrapper(run.font.clone(), font_size);
        let (truncated, _) =
            wrapper.truncate_line(text, max_width, "…", std::slice::from_ref(&run), TruncateFrom::End);
        text = truncated;
        run.len = text.len();
    }
    window.text_system().shape_line(text, font_size, &[run], None)
}
