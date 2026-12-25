//! How to send traces here, from an app or from a Collector.

use gpui_kit::{
    component::{ActiveTheme as _, StyledExt as _, clipboard::Clipboard, label::Label, v_flex},
    *,
};

use crate::receiver::Endpoints;

struct Setup {
    id: &'static str,
    title: &'static str,
    explanation: String,
    setting: String,
}

fn setups(endpoints: &Endpoints) -> [Setup; 3] {
    let (grpc, http) = (endpoints.grpc.port(), endpoints.http.port());
    [
        Setup {
            id: "app",
            title: "An app on this computer",
            explanation: format!("Exporters that only speak gRPC send to port {grpc} instead."),
            setting: format!(
                "export OTEL_EXPORTER_OTLP_PROTOCOL=http/protobuf\n\
                 export OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:{http}"
            ),
        },
        Setup {
            id: "container",
            title: "An app in a Docker container",
            explanation: "For the container's environment, with Docker Desktop or OrbStack.".into(),
            setting: format!(
                "OTEL_EXPORTER_OTLP_PROTOCOL=http/protobuf\n\
                 OTEL_EXPORTER_OTLP_ENDPOINT=http://host.docker.internal:{http}"
            ),
        },
        Setup {
            id: "collector",
            title: "An OpenTelemetry Collector",
            explanation: "Add otlp/tracelanes to the exporters of its traces pipeline too. \
                          Its other exporters stay as they are."
                .into(),
            setting: format!(
                "exporters:\n  otlp/tracelanes:\n    endpoint: 127.0.0.1:{grpc}\n    tls:\n      insecure: true"
            ),
        },
    ]
}

pub fn render_connection_help(endpoints: &Endpoints, cx: &App) -> Div {
    let setups = setups(endpoints).into_iter().map(|setup| {
        v_flex()
            .gap_1()
            .child(div().font_semibold().child(setup.title))
            .child(div().text_color(cx.theme().muted_foreground).child(setup.explanation))
            .child(render_setting(setup.id, setup.title, setup.setting, cx))
    });
    v_flex().w(px(500.)).gap_4().text_size(px(13.)).children(setups)
}

/// Text to paste elsewhere, with a button that copies it. `title` tells screen readers what it is.
pub fn render_setting(id: &'static str, title: &str, setting: impl Into<SharedString>, cx: &App) -> Div {
    let (theme, setting) = (cx.theme(), setting.into());
    let copy = Clipboard::new((id, 1usize))
        .value(setting.clone())
        .tooltip("Copy")
        .accessibility_label(format!("Copy: {title}"));
    div()
        .relative()
        .mt_1()
        .p(px(10.))
        // Room for the button.
        .pr(px(40.))
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .font_family(theme.mono_font_family.clone())
        .text_size(px(12.))
        .child(Label::new(setting).id(id).text_size(px(12.)).selectable(true))
        .child(div().absolute().top(px(6.)).right(px(6.)).child(copy))
}
