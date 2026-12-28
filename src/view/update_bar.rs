//! A bar that offers a new version and leads through its installation. Nothing is downloaded or
//! installed before the user clicked.

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::{prelude::FluentBuilder as _, *};

use crate::update::choice::{self, Checks};
use crate::update::{self, Version, Way};

actions!(updates, [LookForUpdate, ChangeUpdateChecks]);

pub const LOOK_LABEL: &str = "Check for updates";
pub const CHECKS_LABEL: &str = "Turn automatic update checks on or off";

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// The colours of the window around the bar.
#[derive(Clone, Copy)]
pub struct Look {
    pub background: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub accent: Hsla,
    pub accent_text: Hsla,
    pub hover: Hsla,
}

pub struct UpdateBar {
    step: Step,
    checks: Checks,
    look: Look,
    /// Gets the keys back after a click, because the buttons go away.
    focus_of_window: FocusHandle,
}

enum Step {
    Nothing,
    Looking,
    Found(Version),
    Downloading(Version),
    Downloaded(Version, PathBuf),
    Installing(Version),
    /// The result of a search or the reason of a failure.
    Message(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    ByUser,
    /// Only a new version is worth a message.
    Automatically,
}

impl UpdateBar {
    /// Looks once after the start and then every day. Also answers the two actions of the menus.
    pub fn new(look: Look, focus_of_window: FocusHandle, cx: &mut Context<Self>) -> Self {
        let bar = cx.weak_entity();
        App::on_action(cx, move |_: &LookForUpdate, cx| {
            let _ = bar.update(cx, |bar, cx| bar.look(Asked::ByUser, cx));
        });
        let bar = cx.weak_entity();
        App::on_action(cx, move |_: &ChangeUpdateChecks, cx| {
            let _ = bar.update(cx, Self::change_checks);
        });
        // Builds of developers are never the released version.
        if !cfg!(debug_assertions) {
            Self::watch(cx);
        }
        Self { step: Step::Nothing, checks: choice::read(), look, focus_of_window }
    }

    fn watch(cx: &Context<Self>) {
        cx.spawn(async move |bar, cx| {
            let look = |bar: &mut Self, cx: &mut Context<Self>| {
                if bar.checks == Checks::On {
                    bar.look(Asked::Automatically, cx);
                }
            };
            while bar.update(cx, look).is_ok() {
                cx.background_executor().timer(DAY).await;
            }
        })
        .detach();
    }

    /// Before every drawing of the window, because its colours can change.
    pub fn set_look(&mut self, look: Look) {
        self.look = look;
    }

    fn look(&mut self, asked: Asked, cx: &mut Context<Self>) {
        // A running or finished download must not get lost.
        if !matches!(self.step, Step::Nothing | Step::Found(_) | Step::Message(_)) {
            return;
        }
        if asked == Asked::ByUser {
            self.show(Step::Looking, cx);
        }
        let found = cx.background_executor().spawn(async { update::find_newer() });
        cx.spawn(async move |bar, cx| {
            let found = found.await;
            let _ = bar.update(cx, |bar, cx| match (found, asked) {
                (Ok(Some(version)), _) => bar.show(Step::Found(version), cx),
                (Ok(None), Asked::ByUser) => {
                    let text = concat!("You have the newest version, ", env!("CARGO_PKG_VERSION"));
                    bar.show(Step::Message(text.to_string()), cx);
                }
                (Err(error), Asked::ByUser) => {
                    bar.show(Step::Message(format!("Could not look for updates: {error}")), cx);
                }
                (_, Asked::Automatically) => {}
            });
        })
        .detach();
    }

    fn change_checks(&mut self, cx: &mut Context<Self>) {
        let checks = self.checks.other();
        let text = match choice::write(checks) {
            Ok(()) => {
                self.checks = checks;
                format!("Automatic update checks are {}", checks.label())
            }
            Err(error) => format!("Could not save this choice: {error}"),
        };
        // An update on its way matters more than this message.
        if matches!(self.step, Step::Nothing | Step::Message(_)) {
            self.show(Step::Message(text), cx);
        }
    }

    fn show(&mut self, step: Step, cx: &mut Context<Self>) {
        self.step = step;
        cx.notify();
    }

    /// Opens the page or downloads, and then installs.
    fn go_on(&mut self, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.step, Step::Nothing) {
            Step::Found(version) if update::way() == Way::Page => cx.open_url(&version.page()),
            Step::Found(version) => self.download(version, cx),
            Step::Downloaded(version, installer) => self.install(version, installer, cx),
            step => self.step = step,
        }
        cx.notify();
    }

    fn download(&mut self, version: Version, cx: &mut Context<Self>) {
        self.step = Step::Downloading(version);
        let downloaded = cx.background_executor().spawn(async move { update::download(version) });
        cx.spawn(async move |bar, cx| {
            let step = match downloaded.await {
                Ok(installer) => Step::Downloaded(version, installer),
                Err(error) => Step::Message(format!("Could not download version {version}: {error}")),
            };
            let _ = bar.update(cx, |bar, cx| bar.show(step, cx));
        })
        .detach();
    }

    fn install(&mut self, version: Version, installer: PathBuf, cx: &mut Context<Self>) {
        self.step = Step::Installing(version);
        let installed = cx.background_executor().spawn(async move { update::install(&installer, version) });
        cx.spawn(async move |bar, cx| {
            let installed = installed.await;
            let _ = bar.update(cx, |bar, cx| match installed {
                Ok(()) => cx.quit(),
                Err(error) => {
                    let text = format!("Could not install version {version}: {error}");
                    bar.show(Step::Message(text), cx);
                }
            });
        })
        .detach();
    }

    /// The text and the label of the main button.
    fn contents(&self) -> Option<(String, Option<&'static str>)> {
        Some(match &self.step {
            Step::Nothing => return None,
            Step::Looking => ("Looking for a new version".to_string(), None),
            Step::Found(version) => {
                let label = match update::way() {
                    Way::Install => "Download",
                    Way::Page => "Open the download page",
                };
                (format!("Version {version} is available"), Some(label))
            }
            Step::Downloading(version) => (format!("Downloading version {version}"), None),
            Step::Downloaded(version, _) => {
                (format!("Version {version} is ready"), Some("Install and restart"))
            }
            Step::Installing(version) => (format!("Installing version {version}"), None),
            Step::Message(text) => (text.clone(), None),
        })
    }

    fn is_busy(&self) -> bool {
        matches!(self.step, Step::Looking | Step::Downloading(_) | Step::Installing(_))
    }

    fn button(
        &self,
        label: &'static str,
        cx: &Context<Self>,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let Look { hover, text, .. } = self.look;
        div()
            .id(label)
            .role(Role::Button)
            .aria_label(label)
            .tab_index(0)
            .flex_none()
            .h(px(26.))
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(px(4.))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .focus_visible(move |style| style.border_color(text))
            .child(label)
            .on_click(cx.listener(move |bar, _, window, cx| {
                bar.focus_of_window.focus(window, cx);
                on_click(bar, cx);
            }))
    }
}

impl Render for UpdateBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((text, action)) = self.contents() else { return div().id("no-update") };
        let Look { background, border, text: text_color, accent, accent_text, .. } = self.look;
        let close = if action.is_some() { "Later" } else { "Close" };
        let action = action.map(|label| {
            let button = self.button(label, cx, Self::go_on).bg(accent).text_color(accent_text);
            button.hover(|style| style.opacity(0.85))
        });
        let close = (!self.is_busy()).then(|| {
            self.button(close, cx, |bar: &mut Self, cx: &mut Context<Self>| bar.show(Step::Nothing, cx))
        });
        div()
            .id("update")
            .role(Role::Status)
            .aria_label(text.clone())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex_none()
            .w_full()
            .h(px(40.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .border_t_1()
            .border_color(border)
            .bg(background)
            .text_color(text_color)
            .text_size(px(13.))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(text))
            .children(action)
            .children(close)
    }
}
