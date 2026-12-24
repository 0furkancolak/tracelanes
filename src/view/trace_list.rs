//! The list of received traces, each with a bar of the work its services did.

use std::{ops::Range, sync::Arc};

use gpui_kit::{
    component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex},
    prelude::FluentBuilder as _,
    *,
};

use super::format::{format_count, format_duration, format_time};
use crate::{
    lanes::Share,
    store::{TraceId, TraceSummary},
    theme::lane_colors,
};

const ROW_HEIGHT: Pixels = px(58.);
/// With more services than this, gaps between them would take most of the bar.
const MAX_SHARES_WITH_GAPS: usize = 40;

#[derive(Clone, Debug)]
pub struct ListedTrace {
    pub summary: TraceSummary,
    pub shares: Arc<[Share]>,
}

/// A trace was chosen from the list.
pub struct TraceChosen(pub TraceSummary);

pub struct TraceList {
    /// Newest first.
    traces: Vec<ListedTrace>,
    chosen: Option<TraceId>,
    scroll: UniformListScrollHandle,
    focus_handle: FocusHandle,
}

impl EventEmitter<TraceChosen> for TraceList {}

impl TraceList {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            traces: Vec::new(),
            chosen: None,
            scroll: UniformListScrollHandle::new(),
            focus_handle: cx.focus_handle(),
        }
    }

    pub fn traces(&self) -> &[ListedTrace] {
        &self.traces
    }

    pub fn set_traces(&mut self, traces: Vec<ListedTrace>, cx: &mut Context<Self>) {
        self.traces = traces;
        cx.notify();
    }

    pub fn find(&self, id: TraceId) -> Option<&TraceSummary> {
        self.traces.iter().map(|trace| &trace.summary).find(|summary| summary.id == id)
    }

    pub fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(trace) = self.traces.get(index) else { return };
        self.chosen = Some(trace.summary.id);
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        cx.emit(TraceChosen(trace.summary.clone()));
        cx.notify();
    }

    fn chosen_index(&self) -> Option<usize> {
        self.traces.iter().position(|trace| Some(trace.summary.id) == self.chosen)
    }

    fn key_pressed(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let last = self.traces.len().saturating_sub(1);
        let index = match (event.keystroke.key.as_str(), self.chosen_index()) {
            ("home", _) | ("down" | "up", None) => 0,
            ("end", _) => last,
            ("down", Some(index)) => (index + 1).min(last),
            ("up", Some(index)) => index.saturating_sub(1),
            _ => return,
        };
        self.choose(index, cx);
        cx.stop_propagation();
    }

    fn render_row(&self, index: usize, cx: &Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let trace = &self.traces[index].summary;
        let is_chosen = self.chosen == Some(trace.id);
        let name_and_duration = h_flex()
            .gap_2()
            .justify_between()
            .child(div().min_w_0().truncate().font_semibold().child(trace.name.clone()))
            .child(div().flex_shrink_0().child(format_duration(trace.duration)));
        let label = describe(trace);
        v_flex()
            .id(("trace", index))
            .role(Role::ListBoxOption)
            .aria_label(label.clone())
            .aria_selected(is_chosen)
            .aria_position_in_set(index + 1)
            .aria_size_of_set(self.traces.len())
            .w_full()
            .h(ROW_HEIGHT)
            .px(px(14.))
            .py(px(10.))
            .gap(px(8.))
            .cursor_pointer()
            .map(|this| {
                if is_chosen {
                    this.bg(theme.accent)
                } else {
                    this.hover(|style| style.bg(theme.accent.opacity(0.5)))
                }
            })
            .child(name_and_duration)
            .child(render_shares(&self.traces[index].shares, cx))
            .tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(label.clone()).build(window, cx)
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.focus_handle, cx);
                this.choose(index, cx);
            }))
    }
}

impl Focusable for TraceList {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TraceList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ring = cx.theme().ring;
        let rows = cx.processor(|this, range: Range<usize>, _, cx| {
            range.map(|index| this.render_row(index, cx)).collect::<Vec<_>>()
        });
        div()
            .id("traces")
            .role(Role::ListBox)
            .aria_label("Traces")
            .track_focus(&self.focus_handle)
            .tab_index(0)
            .on_key_down(cx.listener(Self::key_pressed))
            .size_full()
            .border_1()
            .border_color(transparent_black())
            .focus_visible(|style| style.border_color(ring))
            .child(uniform_list("trace-rows", self.traces.len(), rows).track_scroll(&self.scroll).size_full())
    }
}

fn describe(trace: &TraceSummary) -> String {
    let failed = match trace.error_count {
        0 => String::new(),
        count => format!(", {count} failed"),
    };
    format!(
        "{} in {}, {}, {}, {}{failed}",
        trace.name,
        trace.service,
        format_time(trace.start),
        format_duration(trace.duration),
        format_count(trace.span_count, "span"),
    )
}

/// One segment per service, as wide as its own time and in the color of its lane. The part that
/// failed is red, and taller too.
fn render_shares(shares: &[Share], cx: &App) -> Div {
    let colors = lane_colors(cx);
    let segments = shares.iter().enumerate().map(|(lane, share)| {
        let failed = share
            .failed_own_time
            .map(|failed_own_time| grow(div(), failed_own_time).h(px(10.)).min_w(px(3.)).bg(colors.failed));
        let succeeded_own_time = share.own_time - share.failed_own_time.unwrap_or(0);
        grow(h_flex(), share.own_time)
            .min_w(px(1.))
            .child(grow(div(), succeeded_own_time).h(px(6.)).bg(colors.service(lane)))
            .children(failed)
    });
    h_flex()
        .h(px(10.))
        .items_center()
        .when(shares.len() <= MAX_SHARES_WITH_GAPS, |this| this.gap(px(1.)))
        .children(segments)
}

/// Takes a part of the free width in proportion to a time.
fn grow(mut element: Div, time: u64) -> Div {
    element.style().flex_grow = Some(time as f32);
    element.flex_basis(px(0.))
}
