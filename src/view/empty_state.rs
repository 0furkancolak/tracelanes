//! What the window shows before the first trace.

use gpui_kit::{
    component::{ActiveTheme as _, StyledExt as _, label::Label, v_flex},
    *,
};

use crate::receiver::Endpoints;

pub fn render_empty_state(listening: &Result<Endpoints, String>, cx: &App) -> Div {
    let page = v_flex().size_full().items_center().justify_center().gap_4().text_sm();
    match listening {
        Ok(endpoints) => page
            .child(title("Waiting for the first trace"))
            .child(hint("Start your app with one of these settings, and its traces appear here.", cx))
            .child(render_exporter_settings(endpoints, cx)),
        Err(error) => page.child(title("Not receiving traces")).child(hint(
            format!("{error}. Quit the other collector or viewer, then open this app again."),
            cx,
        )),
    }
}

fn render_exporter_settings(endpoints: &Endpoints, cx: &App) -> Div {
    let theme = cx.theme();
    let http = format!("OTEL_EXPORTER_OTLP_ENDPOINT=http://localhost:{}", endpoints.http.port());
    let grpc = format!(
        "OTEL_EXPORTER_OTLP_PROTOCOL=grpc OTEL_EXPORTER_OTLP_ENDPOINT=http://localhost:{}",
        endpoints.grpc.port()
    );
    v_flex()
        .gap_2()
        .p_4()
        .rounded(theme.radius)
        .bg(theme.muted)
        .font_family(theme.mono_font_family.clone())
        .child(Label::new(http).id("http-setting").text_sm().selectable(true))
        .child(Label::new(grpc).id("grpc-setting").text_sm().selectable(true))
}

fn title(text: &'static str) -> Div {
    div().text_xl().font_semibold().child(text)
}

fn hint(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_color(cx.theme().muted_foreground).child(text.into())
}
