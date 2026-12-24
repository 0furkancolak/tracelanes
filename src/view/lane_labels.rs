//! The service names beside the lanes. Those of shortened lanes are buttons that expand them.

use gpui_kit::{
    component::{ActiveTheme as _, StyledExt as _, tooltip::Tooltip, v_flex},
    prelude::FluentBuilder as _,
    *,
};

use super::{
    format::{format_count, format_duration},
    lane_painting::{LaneAreas, shape},
    lanes_view::LanesView,
};
use crate::{lanes::Lane, theme::lane_colors};

impl LanesView {
    /// Wide enough for the names, within reason.
    pub(super) fn label_width(&self, window: &mut Window, cx: &App) -> Pixels {
        const PADDING: Pixels = px(14. + 12.);
        let color = cx.theme().foreground;
        let widest = self
            .layout
            .lanes
            .iter()
            .map(|lane| {
                shape(lane.service.to_string(), px(13.), color, FontWeight::SEMIBOLD, None, window).width()
            })
            .fold(px(0.), Pixels::max);
        (widest + PADDING).clamp(px(116.), px(190.))
    }

    pub(super) fn render_labels(&self, width: Pixels, cx: &Context<Self>) -> Div {
        let height = f32::from(self.areas.plot.size.height).max(1.);
        let visible = self.bands.visible(&(self.scroll_top..self.scroll_top + height));
        let labels = visible.map(|index| self.render_label(index, cx));
        div()
            .absolute()
            .top(LaneAreas::AXIS_HEIGHT)
            .bottom_0()
            .left_0()
            .w(width)
            .overflow_hidden()
            .children(labels)
    }

    fn render_label(&self, index: usize, cx: &Context<Self>) -> Stateful<Div> {
        let lane = &self.layout.lanes[index];
        let band = &self.bands.bands[index];
        let is_expanded = self.expanded_lane == Some(index);
        let colors = lane_colors(cx);
        let own_time = format_duration(lane.own_time);
        // The name of a tall lane stays in view while its rows scroll by.
        const NAME_HEIGHT: f32 = 72.;
        let scrolled_past = (self.scroll_top - band.top).min(band.height - NAME_HEIGHT).max(0.);
        let label = v_flex()
            .id(("lane", index))
            .role(Role::Group)
            .aria_label(lane_description(lane))
            .absolute()
            .top(px(band.top - self.scroll_top))
            .left_0()
            .w_full()
            .h(px(band.height))
            .pl(px(14.))
            .pr(px(12.))
            .pt(px(9. + scrolled_past))
            .child(div().truncate().font_semibold().child(lane.service.to_string()))
            .child(div().truncate().text_color(cx.theme().muted_foreground).child(own_time))
            .when(lane.failed_count > 0, |this| {
                this.child(
                    div()
                        .truncate()
                        .text_color(colors.failure_text)
                        .child(format!("× {} failed", lane.failed_count)),
                )
            })
            .tooltip({
                let description = lane_description(lane);
                move |window, cx| Tooltip::new(description.clone()).build(window, cx)
            });
        if !band.is_shortened() && !is_expanded {
            return label;
        }
        let focus_color = cx.theme().ring;
        label
            .role(Role::Button)
            .aria_expanded(is_expanded)
            .tab_index(0)
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().accent))
            .focus_visible(|style| style.border_2().border_color(focus_color))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_lane(index, cx)))
    }
}

/// Reads as a sentence, for the tooltip and for screen readers.
fn lane_description(lane: &Lane) -> String {
    let failed = match lane.failed_count {
        0 => String::new(),
        count => format!(", {count} failed"),
    };
    let spans = format_count(lane.span_count, "span");
    format!("{}, own time {}, {spans}{failed}", lane.service, format_duration(lane.own_time))
}
