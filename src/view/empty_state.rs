//! What the window shows before the first trace.

use gpui_kit::{
    component::{ActiveTheme as _, StyledExt as _, v_flex},
    *,
};

use super::connection_help::{render_connection_help, render_setting};
use crate::receiver::{Endpoints, GRPC_PORT_VARIABLE, HTTP_PORT_VARIABLE};

pub fn render_empty_state(listening: &Result<Endpoints, String>, cx: &App) -> Stateful<Div> {
    let content = v_flex().m_auto().py(px(34.)).items_center().text_sm();
    let content = match listening {
        Ok(endpoints) => content
            .child(title("Waiting for the first trace"))
            .child(hint("Start your app with one of these settings, and its traces appear here.", cx))
            .child(render_connection_help(endpoints, cx).mt_6()),
        Err(error) => content
            .child(title("Not receiving traces"))
            .child(hint(format!("{error}."), cx))
            .child(hint("Quit the other collector or viewer, or start this app with other ports:", cx))
            .child(render_setting("ports", "Other ports", other_ports(), cx).mt_4()),
    };
    // Scrolls in a small window.
    div().id("empty-state").size_full().flex().flex_col().overflow_y_scroll().child(content)
}

fn other_ports() -> String {
    format!("export {GRPC_PORT_VARIABLE}=14317\nexport {HTTP_PORT_VARIABLE}=14318")
}

fn title(text: &'static str) -> Div {
    div().text_xl().font_semibold().child(text)
}

fn hint(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_color(cx.theme().muted_foreground).child(text.into())
}
