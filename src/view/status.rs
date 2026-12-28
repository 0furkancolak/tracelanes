//! The state of the receiver and the store, below the trace list.

use gpui_kit::{
    component::{
        ActiveTheme as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::DropdownMenu as _,
        popover::Popover,
        v_flex,
    },
    prelude::FluentBuilder as _,
    *,
};

use super::{
    connection_help::render_connection_help,
    format::format_count,
    update_bar::{CHECKS_LABEL, ChangeUpdateChecks, LOOK_LABEL, LookForUpdate},
};
use crate::{receiver::Endpoints, store::StoreStats, theme::lane_colors};

pub fn render_status(listening: &Result<Endpoints, String>, stats: StoreStats, cx: &App) -> Div {
    let receiving = match listening {
        Ok(Endpoints { grpc, http }) => {
            let ports = format!("Receiving on {} and {}", grpc.port(), http.port());
            div().child(ports).child(render_connect_button(Endpoints { grpc: *grpc, http: *http }))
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
        .child(render_updates_button())
}

fn render_updates_button() -> Div {
    let button = Button::new("updates").link().px_0().text_size(px(12.)).label("Updates");
    h_flex().child(button.dropdown_menu_with_anchor(Anchor::BottomLeft, |menu, _, _| {
        menu.menu(LOOK_LABEL, Box::new(LookForUpdate)).menu(CHECKS_LABEL, Box::new(ChangeUpdateChecks))
    }))
}

/// Opens the connection help, which the first trace takes off the screen.
fn render_connect_button(endpoints: Endpoints) -> Div {
    let help = Popover::new("connection-help")
        .anchor(Anchor::BottomLeft)
        .trigger(Button::new("connect").link().px_0().text_size(px(12.)).label("Connect an app"))
        .content(move |_, window, cx| {
            let help = render_connection_help(&endpoints, cx);
            // Leaves room for the button and the margins in a small window.
            let height = window.viewport_size().height - px(100.);
            div().id("connection-help-content").max_h(height).overflow_y_scroll().child(help)
        });
    h_flex().child(help)
}
