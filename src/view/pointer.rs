//! The pointer on the lanes: click to select, drag to move, scroll or pinch to zoom.

use gpui_kit::*;

use super::{hovered_block::Hovered, lanes_view::LanesView, zoom_strip::StripPart};
use crate::{merge::PieceContent, theme::lane_colors, time_window::TimeWindow};

/// Moves shorter than this between press and release are a click.
const CLICK_DISTANCE: f32 = 4.;
/// Points to scroll for a zoom factor of e.
const SCROLL_PER_ZOOM: f64 = 240.;

#[derive(Clone, Copy)]
pub struct Drag {
    from: Point<Pixels>,
    window: TimeWindow,
    scroll_top: f32,
    what: DragTarget,
    /// The pointer went too far for a click.
    is_moving: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum DragTarget {
    Lanes,
    Strip { part: StripPart, nanos_per_pixel: f64 },
}

impl LanesView {
    fn block_at(&self, position: Point<Pixels>, cx: &App) -> Option<Hovered> {
        if !self.areas.plot.contains(&position) {
            return None;
        }
        let scene = self.scene(lane_colors(cx));
        let scale = scene.scale();
        let in_plot = position - self.areas.plot.origin;
        let line = self.bands.line_at(f32::from(in_plot.y) + self.scroll_top)?;
        let x = f32::from(in_plot.x);
        let pieces = scene.pieces(line.lane, line.index, &scale);
        let piece = pieces.iter().find(|piece| piece.left <= x && x <= piece.right)?;
        let bottom =
            self.bands.bands[line.lane].line_top(line.index) + self.bands.bands[line.lane].line_height;
        Some(Hovered {
            lane: line.lane,
            line: line.index,
            start: scale.time(piece.left),
            end: scale.time(piece.right),
            content: piece.content,
            position: point(position.x, self.areas.plot.top() + px(bottom - self.scroll_top + 4.)),
        })
    }

    fn click(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(block) = self.block_at(position, cx) else { return };
        match block.content {
            PieceContent::Span(span) => self.select_clicked(span, cx),
            PieceContent::Summary(_) => {
                let center =
                    self.scene(lane_colors(cx)).scale().time((position - self.areas.plot.origin).x.into());
                let before = self.window;
                // Close enough to tell the spans under the pointer apart after a few clicks.
                let factor = (self.window.length() / (block.end - block.start) / 2.).clamp(4., 40.);
                self.change_window(|window| window.zoom(center, factor), cx);
                if self.window == before {
                    self.select_nearest(block, center, cx);
                }
            }
        }
    }

    /// For spans that no zoom level can tell apart.
    fn select_nearest(&mut self, block: Hovered, time: f64, cx: &mut Context<Self>) {
        let rows = self.bands.bands[block.lane].rows_of_line(block.line);
        let nearest =
            self.layout.lanes[block.lane].rows[rows].iter().find_map(|row| row.nearest(time as u64));
        if let Some(span) = nearest.map(|block| block.span) {
            self.select_clicked(span, cx);
        }
    }

    pub(super) fn start_drag(&mut self, from: Point<Pixels>, cx: &mut Context<Self>) {
        self.begin_drag(from, DragTarget::Lanes, cx);
    }

    pub(super) fn start_strip_drag(
        &mut self,
        from: Point<Pixels>,
        part: StripPart,
        nanos_per_pixel: f64,
        cx: &mut Context<Self>,
    ) {
        self.begin_drag(from, DragTarget::Strip { part, nanos_per_pixel }, cx);
    }

    fn begin_drag(&mut self, from: Point<Pixels>, what: DragTarget, cx: &mut Context<Self>) {
        let (window, scroll_top) = (self.window, self.scroll_top);
        self.drag = Some(Drag { from, window, scroll_top, what, is_moving: false });
        self.hovered = None;
        cx.notify();
    }

    fn pointer_moved(&mut self, position: Point<Pixels>, is_over_lanes: bool, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.drag else {
            let hovered = if is_over_lanes { self.block_at(position, cx) } else { None };
            let is_same = match (&self.hovered, &hovered) {
                // The tooltip stays where it opened.
                (Some(before), Some(now)) => Hovered { position: before.position, ..*now } == *before,
                (before, now) => before.is_none() && now.is_none(),
            };
            if !is_same {
                self.hovered = hovered;
                cx.notify();
            }
            return;
        };
        let moved = position - drag.from;
        drag.is_moving |= moved.magnitude() as f32 > CLICK_DISTANCE;
        if !drag.is_moving {
            return;
        }
        let drag = *drag;
        let moved_x = f64::from(f32::from(moved.x));
        match drag.what {
            DragTarget::Lanes => {
                let nanos_per_pixel = self.scene(lane_colors(cx)).scale().nanos_per_pixel;
                self.window = drag.window;
                self.window.move_by(-moved_x * nanos_per_pixel);
                self.scroll_to(drag.scroll_top - f32::from(moved.y), cx);
            }
            DragTarget::Strip { part, nanos_per_pixel } => {
                self.window = part.drag(drag.window, moved_x * nanos_per_pixel);
                cx.notify();
            }
        }
    }

    fn pointer_released(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else { return };
        if drag.what == DragTarget::Lanes && !drag.is_moving {
            self.click(position, cx);
        }
        cx.notify();
    }

    fn time_at(&self, x: Pixels, cx: &App) -> f64 {
        self.scene(lane_colors(cx)).scale().time((x - self.areas.plot.left()).into())
    }

    fn scrolled(&mut self, event: &ScrollEvent, line_height: Pixels, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(line_height);
        let (dx, dy) = (f64::from(f32::from(delta.x)), f64::from(f32::from(delta.y)));
        if event.position.x < self.areas.plot.left() {
            self.scroll_to(self.scroll_top - dy as f32, cx);
        } else if dx.abs() > dy.abs() {
            let nanos_per_pixel = self.scene(lane_colors(cx)).scale().nanos_per_pixel;
            self.change_window(|window| window.move_by(-dx * nanos_per_pixel), cx);
        } else {
            self.zoom_at(event.position.x, (dy / SCROLL_PER_ZOOM).exp(), cx);
        }
    }

    fn zoom_at(&mut self, x: Pixels, factor: f64, cx: &mut Context<Self>) {
        let center = self.time_at(x, cx);
        self.change_window(|window| window.zoom(center, factor), cx);
    }
}

/// Listens on the window, so that a drag goes on outside the lanes.
pub fn listen_to_pointer(view: &Entity<LanesView>, hitbox: Hitbox, window: &mut Window, cx: &App) {
    let is_dragging = view.read(cx).drag.is_some_and(|drag| drag.is_moving);
    if is_dragging {
        window.set_cursor_style(CursorStyle::ClosedHand, &hitbox);
    } else if view.read(cx).hovered.is_some() {
        window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
    }
    window.on_mouse_event({
        let (view, hitbox) = (view.clone(), hitbox.clone());
        move |event: &MouseDownEvent, phase, window, cx| {
            let is_over_plot =
                view.read(cx).areas.plot.contains(&event.position) && hitbox.is_hovered(window);
            if phase.bubble() && event.button == MouseButton::Left && is_over_plot {
                view.update(cx, |this, cx| {
                    window.focus(&this.focus_handle, cx);
                    this.start_drag(event.position, cx);
                });
            }
        }
    });
    window.on_mouse_event({
        let (view, hitbox) = (view.clone(), hitbox.clone());
        move |event: &MouseMoveEvent, phase, window, cx| {
            if phase.bubble() {
                let is_over_lanes = hitbox.is_hovered(window);
                view.update(cx, |this, cx| this.pointer_moved(event.position, is_over_lanes, cx));
            }
        }
    });
    window.on_mouse_event({
        let view = view.clone();
        move |event: &MouseUpEvent, phase, _, cx| {
            if phase.bubble() && event.button == MouseButton::Left {
                view.update(cx, |this, cx| this.pointer_released(event.position, cx));
            }
        }
    });
    window.on_mouse_event({
        let (view, hitbox) = (view.clone(), hitbox.clone());
        move |event: &ScrollEvent, phase, window, cx| {
            if phase.bubble() && hitbox.should_handle_scroll(window) {
                let line_height = window.line_height();
                view.update(cx, |this, cx| this.scrolled(event, line_height, cx));
            }
        }
    });
    window.on_mouse_event({
        let view = view.clone();
        move |event: &PinchEvent, phase, window, cx| {
            if phase.bubble() && hitbox.is_hovered(window) {
                let factor = f64::from(1. + event.delta).max(0.1);
                view.update(cx, |this, cx| this.zoom_at(event.position.x, factor, cx));
            }
        }
    });
}
