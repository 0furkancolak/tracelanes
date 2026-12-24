//! The state of the receiver and the store, below the trace list.

use gpui_kit::{
    component::{ActiveTheme as _, v_flex},
    prelude::FluentBuilder as _,
    *,
};

use super::format::format_count;
use crate::{receiver::Endpoints, store::StoreStats, theme::lane_colors};

pub fn render_status(listening: &Result<Endpoints, String>, stats: StoreStats, cx: &App) -> Div {
    let receiving = match listening {
        Ok(Endpoints { grpc, http }) => {
            div().child(format!("Receiving on {} and {}", grpc.port(), http.port()))
        }
        Err(error) => div().text_color(lane_colors(cx).failure_text).child(format!("Not receiving. {error}")),
    };
    v_flex()
        .flex_shrink_0()
        .p(px(14.))
        .gap_1()
        .text_size(px(12.))
        .text_color(cx.theme().muted_foreground)
        .when(stats.rejected_spans > 0, |this| {
            this.child(format!("{} rejected", format_count(stats.rejected_spans, "span")))
        })
        .when(stats.evicted_traces > 0, |this| {
            this.child(format!("{} removed to free memory", format_count(stats.evicted_traces, "old trace")))
        })
        .child(format!("{} in memory", format_count(stats.stored_spans, "span")))
        .child(receiving)
}
