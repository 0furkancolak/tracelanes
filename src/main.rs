use gpui_kit::{component::TitleBar, *};
use otel_viewer::{
    receiver::{Ports, Shared, start},
    store::DEFAULT_CAPACITY_BYTES,
    view::Viewer,
};

fn main() {
    let shared = Shared::new(DEFAULT_CAPACITY_BYTES);
    let listening = Ports::from_env()
        .and_then(|ports| start(shared.clone(), ports))
        .map_err(|error| format!("{error:#}"));
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        otel_viewer::theme::init(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(1400.), px(900.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(760.), px(480.))),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| Viewer::new(shared, listening, window, cx))
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
