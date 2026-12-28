//! The window's state: what is received and which trace is open.

use std::sync::Arc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Theme, TitleBar,
        resizable::{ResizablePanel, h_resizable, resizable_panel, v_resizable},
        v_flex,
    },
    *,
};

use super::{
    details::render_details,
    empty_state::render_empty_state,
    lanes_view::{LanesView, SelectionChanged},
    refresh::{ShownTrace, lay_out, refresh_on_changes},
    status::render_status,
    trace_header::render_trace_header,
    trace_list::{ListedTrace, TraceChosen, TraceList},
    update_bar::{self, UpdateBar},
};
use crate::{
    lanes::LaneLayout,
    receiver::{Endpoints, Shared},
    store::{StoreStats, TraceId, TraceSummary},
};

/// Below this width the details go under the lanes, which would get too narrow otherwise.
const MIN_WIDTH_FOR_DETAILS_BESIDE: Pixels = px(1100.);
/// Room for the window buttons on macOS.
const TITLE_BAR_HEIGHT: Pixels = px(34.);

pub struct Viewer {
    shared: Arc<Shared>,
    listening: Result<Endpoints, String>,
    stats: StoreStats,
    trace_list: Entity<TraceList>,
    lanes: Entity<LanesView>,
    /// The last known summary, which outlives the trace's removal from the store.
    open_trace: Option<TraceSummary>,
    opening: Task<()>,
    updates: Entity<UpdateBar>,
    _refreshing: Task<()>,
    _subscriptions: [Subscription; 3],
}

impl Viewer {
    pub fn new(
        shared: Arc<Shared>,
        listening: Result<Endpoints, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let trace_list = cx.new(TraceList::new);
        let lanes = cx.new(LanesView::new);
        let subscriptions = [
            cx.subscribe(&trace_list, |this, _, chosen: &TraceChosen, cx| {
                this.open_trace(chosen.0.clone(), cx)
            }),
            cx.subscribe(&lanes, |_, _, _: &SelectionChanged, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
            }),
        ];
        let focus = trace_list.focus_handle(cx);
        let updates = cx.new(|cx| UpdateBar::new(update_look(cx), focus, cx));
        let refreshing = cx.spawn({
            let shared = shared.clone();
            async move |viewer, cx| refresh_on_changes(viewer, shared, cx).await
        });
        Self {
            shared,
            listening,
            stats: StoreStats::default(),
            trace_list,
            lanes,
            open_trace: None,
            opening: Task::ready(()),
            updates,
            _refreshing: refreshing,
            _subscriptions: subscriptions,
        }
    }

    pub fn open_trace(&mut self, trace: TraceSummary, cx: &mut Context<Self>) {
        let id = trace.id;
        if self.is_open(id) {
            return;
        }
        self.open_trace = Some(trace);
        let shared = self.shared.clone();
        // Replacing the task drops one still opening an earlier choice.
        self.opening = cx.spawn(async move |this, cx| {
            if let Some(layout) = lay_out(shared.clone(), id, cx).await {
                _ = this.update(cx, |this, cx| {
                    this.lanes.update(cx, |lanes, cx| lanes.show(layout, cx));
                    cx.notify();
                });
                // Spans that arrived while it was opening.
                shared.changed.notify_one();
            }
        });
    }

    fn is_open(&self, id: TraceId) -> bool {
        self.open_trace.as_ref().is_some_and(|open| open.id == id)
    }

    /// Shows the open trace with more spans, leaving the selection and the view.
    pub(super) fn show_grown(&mut self, id: TraceId, layout: Arc<LaneLayout>, cx: &mut Context<Self>) {
        if self.is_open(id) {
            self.lanes.update(cx, |lanes, cx| lanes.show_grown(layout, cx));
            cx.notify();
        }
    }

    pub(super) fn update_trace_list(
        &mut self,
        traces: Vec<ListedTrace>,
        stats: StoreStats,
        cx: &mut Context<Self>,
    ) {
        self.stats = stats;
        self.trace_list.update(cx, |list, cx| list.set_traces(traces, cx));
        // The first trace opens by itself; after that the choice is the user's.
        if let Some(open) = &mut self.open_trace {
            if let Some(updated) = self.trace_list.read(cx).find(open.id) {
                open.clone_from(updated);
            }
        } else {
            self.trace_list.update(cx, |list, cx| list.choose(0, cx));
        }
        cx.notify();
    }

    /// The trace in the lanes. None while it is still opening, which reads its latest spans anyway.
    pub(super) fn shown_trace(&self, cx: &App) -> Option<ShownTrace> {
        let span_count = self.shown_spans(cx);
        let id = self.open_trace.as_ref()?.id;
        (span_count > 0).then_some(ShownTrace { id, span_count })
    }

    pub fn trace_count(&self, cx: &App) -> usize {
        self.trace_list.read(cx).traces().len()
    }

    pub fn newest_trace(&self, cx: &App) -> Option<TraceSummary> {
        self.trace_list.read(cx).traces().first().map(|trace| trace.summary.clone())
    }

    pub fn lanes(&self) -> &Entity<LanesView> {
        &self.lanes
    }

    /// How many spans the lanes have.
    pub fn shown_spans(&self, cx: &App) -> usize {
        self.lanes.read(cx).layout().tree.spans.len()
    }

    fn render_trace_list_pane(&self, cx: &App) -> ResizablePanel {
        let pane = v_flex()
            .size_full()
            .pt(TITLE_BAR_HEIGHT)
            .bg(cx.theme().sidebar)
            .text_size(px(13.))
            .child(div().flex_1().min_h_0().child(self.trace_list.clone()))
            .child(render_status(&self.listening, self.stats, cx));
        resizable_panel().fixed().size(px(216.)).size_range(px(180.)..px(480.)).child(pane)
    }

    fn render_lanes_pane(&self, cx: &App) -> ResizablePanel {
        let header = self.open_trace.as_ref().map(|trace| render_trace_header(trace, &self.lanes, cx));
        resizable_panel().child(
            v_flex().size_full().children(header).child(div().flex_1().min_h_0().child(self.lanes.clone())),
        )
    }

    fn render_details_pane(&self, is_beside: bool, cx: &App) -> ResizablePanel {
        let lanes = self.lanes.read(cx);
        let details = lanes.selected().map(|span| {
            let lanes = self.lanes.clone();
            let close = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                lanes.update(cx, |lanes, cx| lanes.select(None, cx));
            };
            let details = render_details(self.lanes.read(cx).layout(), span, close, cx);
            let top = if is_beside { TITLE_BAR_HEIGHT - px(14.) } else { px(0.) };
            div().size_full().pt(top).bg(cx.theme().sidebar).child(details)
        });
        let panel = resizable_panel().visible(details.is_some()).fixed().children(details);
        if is_beside {
            panel.size(px(310.)).size_range(px(310.)..px(700.))
        } else {
            panel.size(px(220.)).size_range(px(160.)..px(600.))
        }
    }
}

/// The colours for the bar about updates.
fn update_look(cx: &App) -> update_bar::Look {
    let theme = cx.theme();
    update_bar::Look {
        background: theme.background,
        border: theme.border,
        text: theme.foreground,
        accent: theme.primary,
        accent_text: theme.primary_foreground,
        hover: theme.muted,
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = update_look(cx);
        self.updates.update(cx, |bar, _| bar.set_look(look));
        let is_beside = window.viewport_size().width >= MIN_WIDTH_FOR_DETAILS_BESIDE;
        let content = if self.trace_count(cx) == 0 {
            render_empty_state(&self.listening, cx).into_any_element()
        } else if is_beside {
            h_resizable("panes-beside")
                .child(self.render_trace_list_pane(cx))
                .child(self.render_lanes_pane(cx))
                .child(self.render_details_pane(is_beside, cx))
                .into_any_element()
        } else {
            let lanes_and_details = v_resizable("panes-below")
                .child(self.render_lanes_pane(cx))
                .child(self.render_details_pane(is_beside, cx));
            h_resizable("panes")
                .child(self.render_trace_list_pane(cx))
                .child(resizable_panel().child(lanes_and_details))
                .into_any_element()
        };
        // The title bar has no surface of its own: it lets the panes reach the top of the window.
        let title_bar = div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .child(TitleBar::new().bg(transparent_black()).border_b_0());
        div()
            .id("viewer")
            // Closes the details wherever the focus is, such as on the link that opened them.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.lanes.update(cx, |lanes, cx| lanes.close_selection(cx));
                }
            }))
            .relative()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().w_full().child(content))
            .child(self.updates.clone())
            .child(title_bar)
    }
}
