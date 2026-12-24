//! The lanes of the open trace: what is in view, selected and under the pointer.

use std::sync::Arc;

use gpui_kit::{
    component::{ActiveTheme as _, h_flex, v_flex},
    *,
};

use super::{
    format::format_duration,
    hovered_block::Hovered,
    lane_bands::LaneBands,
    lane_painting::{LaneAreas, LaneScene, PaintedBlock},
    pointer::{Drag, listen_to_pointer},
    zoom_strip::{StripPicture, render_zoom_strip},
};
use crate::{
    lanes::{Direction, LaneLayout},
    store::SpanRecord,
    theme::{LaneColors, lane_colors},
    time_window::TimeWindow,
};

const KEY_ZOOM: f64 = 1.5;
/// How much of the view a span fills after zooming to it.
const REVEALED_SHARE: f64 = 0.25;

/// The selected span changed. The view has it.
pub struct SelectionChanged;

pub struct LanesView {
    pub(super) layout: Arc<LaneLayout>,
    pub(super) first_failure: Option<usize>,
    pub(super) bands: LaneBands,
    pub(super) window: TimeWindow,
    pub(super) scroll_top: f32,
    pub(super) selected: Option<usize>,
    pub(super) expanded_lane: Option<usize>,
    pub(super) hovered: Option<Hovered>,
    pub(super) drag: Option<Drag>,
    pub(super) focus_handle: FocusHandle,
    /// Where the lanes were drawn last.
    pub(super) areas: LaneAreas,
    pub(super) strip_picture: Option<StripPicture>,
    /// Memory for the next picture.
    spare_blocks: Vec<PaintedBlock>,
}

impl EventEmitter<SelectionChanged> for LanesView {}

impl Focusable for LanesView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl LanesView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            layout: Arc::default(),
            first_failure: None,
            bands: LaneBands::default(),
            window: TimeWindow::default(),
            scroll_top: 0.,
            selected: None,
            expanded_lane: None,
            hovered: None,
            drag: None,
            focus_handle: cx.focus_handle(),
            areas: LaneAreas::default(),
            strip_picture: None,
            spare_blocks: Vec::new(),
        }
    }

    pub fn layout(&self) -> &Arc<LaneLayout> {
        &self.layout
    }

    pub fn window(&self) -> TimeWindow {
        self.window
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// The first span that failed by itself.
    pub fn first_failure(&self) -> Option<usize> {
        self.first_failure
    }

    pub fn selected_span(&self) -> Option<&Arc<SpanRecord>> {
        self.selected.map(|span| &self.layout.tree.spans[span])
    }

    /// Shows another trace, whole and with nothing selected.
    pub fn show(&mut self, layout: Arc<LaneLayout>, cx: &mut Context<Self>) {
        self.window = TimeWindow::whole(layout.tree.duration);
        self.scroll_top = 0.;
        self.expanded_lane = None;
        self.drag = None;
        self.set_layout(layout, cx);
        self.select(None, cx);
    }

    /// Shows the same trace with more spans, leaving the view and the selection.
    pub fn show_grown(&mut self, layout: Arc<LaneLayout>, cx: &mut Context<Self>) {
        let starts_earlier_by = self.layout.tree.start.saturating_sub(layout.tree.start);
        self.window.follow_growth(starts_earlier_by, layout.tree.duration);
        // A trace that was removed and came back has other spans at the same indices.
        let selected = self.selected_span().cloned();
        let is_kept = |span: &usize| {
            let now = layout.tree.spans.get(*span);
            selected.as_ref().zip(now).is_some_and(|(before, now)| Arc::ptr_eq(before, now))
        };
        let kept = self.selected.filter(is_kept);
        // Lanes keep their order unless an earlier span arrives, so the service finds its lane.
        let expanded = self.expanded_lane.map(|lane| self.layout.lanes[lane].service.clone());
        self.expanded_lane =
            expanded.and_then(|service| layout.lanes.iter().position(|lane| lane.service == service));
        self.drag = None;
        self.set_layout(layout, cx);
        self.selected = kept;
        cx.emit(SelectionChanged);
    }

    fn set_layout(&mut self, layout: Arc<LaneLayout>, cx: &mut Context<Self>) {
        self.selected = None;
        self.hovered = None;
        self.strip_picture = None;
        self.first_failure = layout.first_failure();
        self.layout = layout;
        self.update_bands(cx);
    }

    pub(super) fn update_bands(&mut self, cx: &mut Context<Self>) {
        self.bands = LaneBands::new(&self.layout, self.expanded_lane);
        self.scroll_to(self.scroll_top, cx);
    }

    pub(super) fn scroll_to(&mut self, top: f32, cx: &mut Context<Self>) {
        let max = (self.bands.height() - f32::from(self.areas.plot.size.height)).max(0.);
        self.scroll_top = top.clamp(0., max);
        self.hovered = None;
        cx.notify();
    }

    pub fn change_window(&mut self, change: impl FnOnce(&mut TimeWindow), cx: &mut Context<Self>) {
        change(&mut self.window);
        self.hovered = None;
        cx.notify();
    }

    pub fn select(&mut self, span: Option<usize>, cx: &mut Context<Self>) {
        self.selected = span;
        cx.emit(SelectionChanged);
        cx.notify();
    }

    /// Selects a span and zooms until it is wide enough to read.
    pub fn select_and_zoom(&mut self, span: usize, cx: &mut Context<Self>) {
        let place = self.layout.places[span];
        if self.bands.bands[place.lane].is_shortened() {
            self.expanded_lane = Some(place.lane);
            self.update_bands(cx);
        }
        self.select(Some(span), cx);
        let block = *self.layout.block(place);
        let duration = (block.end - block.start) as f64;
        if duration < self.window.length() * REVEALED_SHARE / 2. {
            let length = duration / REVEALED_SHARE;
            self.change_window(
                |window| window.show(block.start as f64 - length * REVEALED_SHARE, length),
                cx,
            );
        }
        self.scroll_into_view(span, cx);
    }

    /// Opens or closes a lane whose rows do not fit.
    pub(super) fn toggle_lane(&mut self, lane: usize, cx: &mut Context<Self>) {
        self.expanded_lane = (self.expanded_lane != Some(lane)).then_some(lane);
        self.update_bands(cx);
    }

    pub(super) fn close_selection(&mut self, cx: &mut Context<Self>) {
        self.expanded_lane = None;
        self.update_bands(cx);
        self.select(None, cx);
    }

    /// Selects a span that was clicked, and opens its lane without moving it from the pointer.
    pub(super) fn select_clicked(&mut self, span: usize, cx: &mut Context<Self>) {
        let place = self.layout.places[span];
        if self.bands.bands[place.lane].is_shortened() {
            let y_before = self.bands.block_range(place).start - self.scroll_top;
            self.expanded_lane = Some(place.lane);
            self.update_bands(cx);
            self.scroll_to(self.bands.block_range(place).start - y_before, cx);
        }
        self.select(Some(span), cx);
    }

    fn scroll_to_row(&mut self, span: usize, cx: &mut Context<Self>) {
        const MARGIN: f32 = 12.;
        let y = self.bands.block_range(self.layout.places[span]);
        let height = f32::from(self.areas.plot.size.height);
        let lowest = y.start - MARGIN;
        let highest = (y.end + MARGIN - height).min(lowest);
        self.scroll_to(self.scroll_top.clamp(highest, lowest), cx);
    }

    fn scroll_into_view(&mut self, span: usize, cx: &mut Context<Self>) {
        self.scroll_to_row(span, cx);
        let block = *self.layout.block(self.layout.places[span]);
        let (start, end) = (block.start as f64, block.end as f64);
        let is_in_view = start < self.window.end && end > self.window.start;
        if !is_in_view {
            self.change_window(|window| window.show(start - window.length() / 4., window.length()), cx);
        }
    }

    pub(super) fn prepare_strip(&mut self, width: f32) {
        if !self.strip_picture.as_ref().is_some_and(|picture| picture.fits(width)) {
            self.strip_picture = Some(StripPicture::new(&self.layout, width));
        }
    }

    pub(super) fn strip_picture(&self) -> Option<&StripPicture> {
        self.strip_picture.as_ref()
    }

    pub(super) fn scene(&self, colors: LaneColors) -> LaneScene<'_> {
        LaneScene {
            layout: &self.layout,
            bands: &self.bands,
            window: self.window,
            scroll_top: self.scroll_top,
            selected: self.selected,
            areas: self.areas,
            colors,
        }
    }

    fn key_pressed(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() && !event.keystroke.modifiers.shift {
            return;
        }
        let middle = (self.window.start + self.window.end) / 2.;
        match event.keystroke.key.as_str() {
            "escape" => self.close_selection(cx),
            "left" => self.select_neighbor(Direction::Left, cx),
            "right" => self.select_neighbor(Direction::Right, cx),
            "up" => self.select_neighbor(Direction::Up, cx),
            "down" => self.select_neighbor(Direction::Down, cx),
            "+" | "=" => self.change_window(|window| window.zoom(middle, KEY_ZOOM), cx),
            "-" => self.change_window(|window| window.zoom(middle, 1. / KEY_ZOOM), cx),
            "0" => self.change_window(|window| window.show(0., f64::INFINITY), cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn select_neighbor(&mut self, direction: Direction, cx: &mut Context<Self>) {
        if self.layout.lanes.is_empty() {
            return;
        }
        let next = match self.selected {
            None => Some(self.layout.lanes[0].rows[0].blocks[0].span),
            Some(selected) => self.layout.neighbor(selected, direction),
        };
        if let Some(span) = next {
            self.select(Some(span), cx);
            self.scroll_into_view(span, cx);
        }
    }

    fn render_lanes(&self, label_width: Pixels, cx: &Context<Self>) -> Stateful<Div> {
        let (prepaint_view, paint_view) = (cx.entity(), cx.entity());
        let colors = lane_colors(cx);
        let canvas = canvas(
            move |bounds, window, cx| {
                let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                prepaint_view.update(cx, |this, cx| {
                    let areas = LaneAreas::new(bounds, label_width);
                    if areas.plot != this.areas.plot {
                        this.areas = areas;
                        this.scroll_to(this.scroll_top, cx);
                        // The details, which open with the selection, may take the room it was in.
                        if let Some(selected) = this.selected {
                            this.scroll_to_row(selected, cx);
                        }
                    }
                    let blocks = std::mem::take(&mut this.spare_blocks);
                    (hitbox, this.scene(colors).picture(blocks, window))
                })
            },
            move |_, (hitbox, picture), window, cx| {
                window.with_text_style(
                    Some(TextStyleRefinement {
                        color: Some(cx.theme().muted_foreground),
                        ..Default::default()
                    }),
                    |window| picture.paint(window, cx),
                );
                paint_view.update(cx, |this, _| this.spare_blocks = picture.into_blocks());
                listen_to_pointer(&paint_view, hitbox, window, cx);
            },
        );
        div()
            .id("lanes")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(canvas.absolute().size_full())
            .child(self.render_labels(label_width, cx))
    }

    fn accessible_value(&self) -> String {
        match self.selected {
            None => "No span selected".into(),
            Some(span) => {
                let record = &self.layout.tree.spans[span];
                let failed = if record.is_error() { ", failed" } else { "" };
                let duration = format_duration(record.duration());
                format!("{}, {}, {duration}{failed}", record.span.name, record.origin.service)
            }
        }
    }
}

impl Render for LanesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let label_width = self.label_width(window, cx);
        let has_more_lanes = self.bands.height() > f32::from(self.areas.plot.size.height);
        let expand_hint = if self.expanded_lane.is_some() {
            "Escape closes the open service."
        } else if self.bands.bands.iter().any(|band| band.is_shortened()) {
            "Click a service to see all its rows."
        } else {
            ""
        };
        let ring = cx.theme().ring;
        v_flex()
            .id("lanes-and-strip")
            .role(Role::Group)
            .aria_label("Spans by service")
            .aria_value(self.accessible_value())
            .aria_keyshortcuts("ArrowLeft ArrowRight ArrowUp ArrowDown Plus Minus 0 Escape")
            .track_focus(&self.focus_handle)
            .tab_index(0)
            .on_key_down(cx.listener(Self::key_pressed))
            .size_full()
            .border_1()
            .border_color(transparent_black())
            .focus_visible(|style| style.border_color(ring))
            .text_size(px(13.))
            .line_height(px(17.))
            .child(render_zoom_strip(label_width, cx))
            .child(self.render_lanes(label_width, cx))
            .child(render_hint(expand_hint, has_more_lanes, cx))
            .children(self.render_hovered(cx))
    }
}

fn render_hint(expand_hint: &str, has_more_lanes: bool, cx: &App) -> Div {
    let scroll = if has_more_lanes { "Scroll over the services to see more of them." } else { "" };
    h_flex()
        .flex_shrink_0()
        .h(px(34.))
        .px(px(14.))
        .gap_2()
        .overflow_hidden()
        .text_color(cx.theme().muted_foreground)
        .child(div().truncate().child(format!("Scroll to zoom, drag to move. {expand_hint} {scroll}")))
}
