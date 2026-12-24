//! The name of the open trace, and whether and where it failed.

use gpui_kit::{
    component::{ActiveTheme as _, StyledExt as _, h_flex, tooltip::Tooltip, v_flex},
    *,
};

use super::{format::format_duration, lanes_view::LanesView};
use crate::{store::TraceSummary, theme::lane_colors};

pub fn render_trace_header(trace: &TraceSummary, lanes: &Entity<LanesView>, cx: &App) -> Div {
    let title = h_flex()
        .gap_3()
        .text_size(px(22.))
        .line_height(px(30.))
        .child(shortened("trace-name", trace.name.clone()).font_semibold())
        .child(div().flex_shrink_0().child(format_duration(trace.duration)));
    let explanation = "Time beside each service is its own work, without calls it waited for";
    let facts = h_flex()
        .gap_3()
        .children(render_failure_link(lanes, cx))
        .child(shortened("explanation", explanation).text_color(cx.theme().muted_foreground));
    v_flex()
        .flex_shrink_0()
        .px(px(14.))
        .pt(px(18.))
        .pb(px(14.))
        .gap_1()
        .text_size(px(13.))
        .child(title)
        .child(facts)
}

/// Text that ends in an ellipsis where the room does, with all of it in a tooltip.
fn shortened(id: &'static str, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    let tooltip = text.clone();
    let element = div().id(id).min_w_0().truncate().child(text);
    element.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
}

/// Names the service where the first failure started, and leads there.
fn render_failure_link(lanes: &Entity<LanesView>, cx: &App) -> Option<impl IntoElement + use<>> {
    let layout = lanes.read(cx).layout();
    let failure = lanes.read(cx).first_failure()?;
    let service = &layout.tree.spans[failure].origin.service;
    let (lanes, color, ring) = (lanes.clone(), lane_colors(cx).failure_text, cx.theme().ring);
    let link = div()
        .id("first-failure")
        .role(Role::Button)
        .aria_label(format!("Failed in {service}. Shows the first failed span"))
        .tab_index(0)
        .flex_shrink_0()
        .rounded(px(3.))
        .text_color(color)
        .cursor_pointer()
        .hover(|style| style.underline())
        .focus_visible(|style| style.bg(ring.opacity(0.3)))
        .child(format!("Failed in {service}"))
        .on_click(move |_, window, cx| {
            // The arrow keys go on from the failed span.
            let focus = lanes.focus_handle(cx);
            window.focus(&focus, cx);
            lanes.update(cx, |lanes, cx| lanes.select_and_zoom(failure, cx));
        });
    Some(link)
}
