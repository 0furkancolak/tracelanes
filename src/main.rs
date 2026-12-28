// Without this, a release on Windows opens a console beside its window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use gpui_kit::{component::TitleBar, *};
use tracelanes::{
    receiver::{Ports, Shared, start},
    store::DEFAULT_CAPACITY_BYTES,
    view::{CHECKS_LABEL, ChangeUpdateChecks, LOOK_LABEL, LookForUpdate, Viewer},
};

actions!(tracelanes, [Quit]);

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("tracelanes {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let shared = Shared::new(DEFAULT_CAPACITY_BYTES);
    let listening = Ports::from_env()
        .and_then(|ports| start(shared.clone(), ports))
        .map_err(|error| format!("{error:#}"));
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        tracelanes::theme::init(cx);
        set_menus(cx);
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

/// The menu bar of macOS. The window has the commands for updates below the list of traces.
fn set_menus(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.bind_keys([KeyBinding::new(if cfg!(target_os = "macos") { "cmd-q" } else { "ctrl-q" }, Quit, None)]);
    cx.set_menus([Menu::new("Tracelanes").items([
        MenuItem::action(LOOK_LABEL, LookForUpdate),
        MenuItem::action(CHECKS_LABEL, ChangeUpdateChecks),
        MenuItem::separator(),
        MenuItem::action("Quit Tracelanes", Quit),
    ])]);
}
