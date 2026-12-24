//! Colors of the app: neutral surfaces, one color per service, and red for nothing but failures.

use gpui_kit::{
    App, Hsla,
    component::{Theme, ThemeRegistry},
    rgb,
};

struct Palette {
    background: u32,
    /// The trace list and the details.
    panel: u32,
    chosen: u32,
    border: u32,
    text: u32,
    muted_text: u32,
    accent: u32,
    band: u32,
    grid: u32,
    call: u32,
    block_text: u32,
    failed: u32,
    text_on_failed: u32,
    failure_text: u32,
    selection: u32,
    /// Lanes take these in turn. None is red.
    services: [u32; 7],
}

const LIGHT: Palette = Palette {
    background: 0xFFFFFF,
    panel: 0xF5F6F8,
    chosen: 0xE4E8EF,
    border: 0xE2E5EA,
    text: 0x1A1D23,
    muted_text: 0x5F6672,
    accent: 0x2F6FDE,
    band: 0xF8F9FA,
    grid: 0xE7E9ED,
    call: 0xBCC3CE,
    block_text: 0x14181F,
    failed: 0xD92D3A,
    text_on_failed: 0xFFFFFF,
    failure_text: 0xC9202D,
    selection: 0x1A1D23,
    services: [0x9CC2FA, 0xF5CB74, 0x8EDBB8, 0xCDB2F7, 0x86D5E8, 0xD0D98A, 0xF2B1D6],
};

const DARK: Palette = Palette {
    background: 0x16181D,
    panel: 0x1C1F25,
    chosen: 0x2E333D,
    border: 0x2B2F37,
    text: 0xECEEF1,
    muted_text: 0x9AA1AD,
    accent: 0x7FB2FA,
    band: 0x1D2026,
    grid: 0x2B2F37,
    call: 0x6B7280,
    block_text: 0x14181F,
    failed: 0xE0323C,
    text_on_failed: 0xFFFFFF,
    failure_text: 0xFF7078,
    selection: 0xFFFFFF,
    services: [0x7FB2FA, 0xEDBC5C, 0x6FCFA4, 0xB99AF2, 0x67C6DD, 0xBFCB6E, 0xEB9AC8],
};

/// The colors of the lanes, which the component themes have no names for.
#[derive(Clone, Copy)]
pub struct LaneColors {
    /// The background of a lane.
    pub band: Hsla,
    pub grid: Hsla,
    pub call: Hsla,
    pub block_text: Hsla,
    pub failed: Hsla,
    pub text_on_failed: Hsla,
    /// Text about a failure, on the background of the window.
    pub failure_text: Hsla,
    pub selection: Hsla,
    services: [u32; 7],
}

impl LaneColors {
    /// The nth lane. Colors repeat after seven, where the name beside the lane tells them apart.
    pub fn service(&self, lane: usize) -> Hsla {
        rgb(self.services[lane % self.services.len()]).into()
    }

    /// For spans too close together to draw one by one.
    pub fn summary(&self, lane: usize) -> Hsla {
        self.service(lane).blend(self.band.opacity(0.35))
    }
}

pub fn lane_colors(cx: &App) -> LaneColors {
    let palette = if Theme::global(cx).is_dark() { &DARK } else { &LIGHT };
    LaneColors {
        band: rgb(palette.band).into(),
        grid: rgb(palette.grid).into(),
        call: rgb(palette.call).into(),
        block_text: rgb(palette.block_text).into(),
        failed: rgb(palette.failed).into(),
        text_on_failed: rgb(palette.text_on_failed).into(),
        failure_text: rgb(palette.failure_text).into(),
        selection: rgb(palette.selection).into(),
        services: palette.services,
    }
}

const LIGHT_NAME: &str = "OTel Viewer Light";
const DARK_NAME: &str = "OTel Viewer Dark";

pub fn init(cx: &mut App) {
    let themes = serde_json::json!({
        "name": "OTel Viewer",
        "themes": [
            { "name": LIGHT_NAME, "mode": "light", "colors": component_colors(&LIGHT) },
            { "name": DARK_NAME, "mode": "dark", "colors": component_colors(&DARK) },
        ],
    });
    let registry = ThemeRegistry::global_mut(cx);
    registry.load_themes_from_str(&themes.to_string()).expect("the bundled themes are valid");
    let (light, dark) = (registry.themes()[LIGHT_NAME].clone(), registry.themes()[DARK_NAME].clone());
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
    Theme::sync_system_appearance(None, cx);
}

fn component_colors(palette: &Palette) -> serde_json::Value {
    let hex = |color: u32| format!("#{color:06X}");
    serde_json::json!({
        "background": hex(palette.background),
        "foreground": hex(palette.text),
        "border": hex(palette.border),
        "muted.background": hex(palette.panel),
        "muted.foreground": hex(palette.muted_text),
        "sidebar.background": hex(palette.panel),
        "accent.background": hex(palette.chosen),
        "accent.foreground": hex(palette.text),
        "primary.background": hex(palette.accent),
        "ring": hex(palette.accent),
        "popover.background": hex(palette.panel),
        "popover.foreground": hex(palette.text),
        "scrollbar.thumb.background": hex(palette.call),
        "danger.background": hex(palette.failed),
    })
}
