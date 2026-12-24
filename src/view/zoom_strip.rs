//! The whole trace in miniature, with a window around the part that the lanes show.

use gpui_kit::{component::ActiveTheme as _, *};

use super::{lane_painting::LaneAreas, lanes_view::LanesView};
use crate::{
    lanes::LaneLayout,
    merge::{Failures, Piece, PieceContent, TimeScale, merge_rows},
    theme::{LaneColors, lane_colors},
    time_window::TimeWindow,
};

const HEIGHT: Pixels = px(52.);
const LINES_HEIGHT: f32 = 40.;
const MAX_LINES: usize = 10;
const MAX_LINE_HEIGHT: f32 = 8.;
/// How close to an edge of the window a press grabs that edge.
const EDGE_REACH: f32 = 6.;

/// The part of the window that is dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StripPart {
    Window,
    StartEdge,
    EndEdge,
}

impl StripPart {
    fn at(x: f32, window: &TimeWindow, scale: &TimeScale) -> Option<Self> {
        let (start, end) = (scale.x(window.start), scale.x(window.end));
        // A narrow window is all edge, so the outer half of each edge goes first.
        if (start - EDGE_REACH..=start).contains(&x)
            || (x - start).abs() <= EDGE_REACH.min((end - start) / 4.)
        {
            Some(Self::StartEdge)
        } else if (end..=end + EDGE_REACH).contains(&x)
            || (x - end).abs() <= EDGE_REACH.min((end - start) / 4.)
        {
            Some(Self::EndEdge)
        } else {
            (start..=end).contains(&x).then_some(Self::Window)
        }
    }

    /// The window after moving this part by some time.
    pub fn drag(self, mut window: TimeWindow, time: f64) -> TimeWindow {
        let (start, end) = (window.start, window.end);
        match self {
            Self::Window => window.move_by(time),
            Self::StartEdge => {
                let start = (start + time).clamp(0., end);
                window.show(start, end - start);
            }
            Self::EndEdge => window.show(start, (end + time).min(window.trace_duration()) - start),
        }
        window
    }
}

/// The lanes at the size of the strip. It takes a pass over the trace, so it is kept.
pub struct StripPicture {
    width: f32,
    line_height: f32,
    lanes_per_line: usize,
    lines: Vec<Vec<Piece>>,
}

impl StripPicture {
    pub fn new(layout: &LaneLayout, width: f32) -> Self {
        let lanes_per_line = layout.lanes.len().div_ceil(MAX_LINES).max(1);
        let scale = TimeScale::new(0. ..layout.tree.duration as f64, width);
        let is_error = |span: usize| layout.tree.spans[span].is_error();
        let lines: Vec<_> = layout
            .lanes
            .chunks(lanes_per_line)
            .map(|lanes| merge_rows(lanes.iter().flat_map(|lane| &lane.rows), &scale, is_error))
            .collect();
        let line_height = (LINES_HEIGHT / lines.len().max(1) as f32).min(MAX_LINE_HEIGHT);
        Self { width, line_height, lanes_per_line, lines }
    }

    pub fn fits(&self, width: f32) -> bool {
        self.width == width
    }

    fn paint(&self, plot: Bounds<Pixels>, colors: &LaneColors, window: &mut Window) {
        for (index, line) in self.lines.iter().enumerate() {
            let top = index as f32 * self.line_height;
            for piece in line {
                let height = self.line_height - 1.;
                let failed_height = match piece.content {
                    PieceContent::Summary(Failures::Some) => (height * 0.3).max(1.),
                    PieceContent::Summary(Failures::All) => height,
                    _ => 0.,
                };
                let part = |top: f32, height: f32| {
                    let origin = plot.origin + point(px(piece.left), px(top));
                    Bounds::new(origin, size(px(piece.right - piece.left), px(height)))
                };
                window.paint_quad(fill(part(top, height), colors.summary(index * self.lanes_per_line)));
                window.paint_quad(fill(part(top + height - failed_height, failed_height), colors.failed));
            }
        }
    }
}

/// The strip above the lanes, on the same horizontal scale as the lanes when they show everything.
pub fn render_zoom_strip(label_width: Pixels, cx: &Context<LanesView>) -> impl IntoElement {
    let (prepaint_view, paint_view) = (cx.entity(), cx.entity());
    canvas(
        move |bounds, window, cx| {
            let plot = Bounds::new(
                LaneAreas::new(bounds, label_width).plot.origin
                    - point(px(0.), LaneAreas::AXIS_HEIGHT - px(4.)),
                size(LaneAreas::new(bounds, label_width).plot.size.width, px(LINES_HEIGHT)),
            );
            prepaint_view.update(cx, |this, _| this.prepare_strip(plot.size.width.into()));
            // Reaches over the edges, which can be at the ends of the strip.
            let hitbox = window.insert_hitbox(plot.dilate(px(EDGE_REACH)), HitboxBehavior::Normal);
            (plot, hitbox)
        },
        move |_, (plot, hitbox), window, cx| paint_strip(&paint_view, plot, hitbox, window, cx),
    )
    .w_full()
    .h(HEIGHT)
    .flex_shrink_0()
}

fn paint_strip(
    view: &Entity<LanesView>,
    plot: Bounds<Pixels>,
    hitbox: Hitbox,
    window: &mut Window,
    cx: &mut App,
) {
    let colors = lane_colors(cx);
    let (background, accent) = (cx.theme().background, cx.theme().ring);
    let this = view.read(cx);
    let shown = this.window();
    let scale = TimeScale::new(0. ..shown.trace_duration(), plot.size.width.into());
    let (start, end) = (plot.left() + px(scale.x(shown.start)), plot.left() + px(scale.x(shown.end)));
    window.paint_layer(|window| {
        if let Some(picture) = this.strip_picture() {
            picture.paint(plot, &colors, window);
        }
    });
    window.paint_layer(|window| {
        for (left, right) in [(plot.left(), start), (end, plot.right())] {
            let outside = Bounds::from_corners(point(left, plot.top()), point(right, plot.bottom()));
            window.paint_quad(fill(outside, background.opacity(0.65)));
        }
        let frame = Bounds::from_corners(point(start, plot.top()), point(end, plot.bottom()));
        let frame = frame.dilate(px(3.));
        window.paint_quad(
            outline(frame, accent, BorderStyle::Solid).border_widths(px(1.5)).corner_radii(px(4.)),
        );
    });

    let x = f32::from(window.mouse_position().x - plot.left());
    let cursor = match StripPart::at(x, &shown, &scale) {
        Some(StripPart::Window) => CursorStyle::OpenHand,
        Some(_) => CursorStyle::ResizeLeftRight,
        None => CursorStyle::PointingHand,
    };
    window.set_cursor_style(cursor, &hitbox);
    window.on_mouse_event({
        let view = view.clone();
        move |event: &MouseDownEvent, phase, window, cx| {
            if !phase.bubble() || event.button != MouseButton::Left || !hitbox.is_hovered(window) {
                return;
            }
            let x = f32::from(event.position.x - plot.left());
            view.update(cx, |this, cx| {
                let part = StripPart::at(x, &this.window(), &scale).unwrap_or_else(|| {
                    // A press outside the window brings it there.
                    let center = scale.time(x);
                    this.change_window(
                        |window| window.show(center - window.length() / 2., window.length()),
                        cx,
                    );
                    StripPart::Window
                });
                this.start_strip_drag(event.position, part, scale.nanos_per_pixel, cx);
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{StripPart, TimeScale, TimeWindow};

    fn window(start: f64, length: f64) -> TimeWindow {
        let mut window = TimeWindow::whole(10_000);
        window.show(start, length);
        window
    }

    #[test]
    fn finds_the_part_of_the_window_under_the_pointer() {
        let scale = TimeScale::new(0. ..10_000., 1_000.);
        let part = |x| StripPart::at(x, &window(2_000., 4_000.), &scale);
        assert_eq!([part(198.), part(602.)], [Some(StripPart::StartEdge), Some(StripPart::EndEdge)]);
        assert_eq!([part(400.), part(100.)], [Some(StripPart::Window), None]);
        // A window of a few pixels can still be moved and resized.
        let narrow = |x| StripPart::at(x, &window(2_000., 200.), &scale);
        assert_eq!(
            [narrow(197.), narrow(210.), narrow(224.)],
            [Some(StripPart::StartEdge), Some(StripPart::Window), Some(StripPart::EndEdge)]
        );
    }

    #[test]
    fn drags_the_window_or_one_edge() {
        let bounds = |window: TimeWindow| (window.start, window.end);
        assert_eq!(bounds(StripPart::Window.drag(window(2_000., 4_000.), 1_000.)), (3_000., 7_000.));
        assert_eq!(bounds(StripPart::StartEdge.drag(window(2_000., 4_000.), -500.)), (1_500., 6_000.));
        assert_eq!(bounds(StripPart::EndEdge.drag(window(2_000., 4_000.), 90_000.)), (2_000., 10_000.));
    }
}
