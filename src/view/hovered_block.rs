//! What a tooltip says about the block under the pointer.

use gpui_kit::{
    component::{ActiveTheme as _, StyledExt as _, v_flex},
    *,
};

use super::{
    format::{format_count, format_duration},
    lanes_view::LanesView,
};
use crate::{lanes::LaneRow, merge::PieceContent};

/// The block under the pointer.
#[derive(Clone, Copy, PartialEq)]
pub struct Hovered {
    pub lane: usize,
    pub line: usize,
    /// Time of the block, clipped to the view.
    pub start: f64,
    pub end: f64,
    pub content: PieceContent,
    /// Where its tooltip goes.
    pub position: Point<Pixels>,
}

impl LanesView {
    pub(super) fn render_hovered(&self, cx: &App) -> Option<impl IntoElement> {
        let hovered = self.hovered?;
        let theme = cx.theme();
        let (title, facts) = match hovered.content {
            PieceContent::Span(span) => {
                let record = &self.layout.tree.spans[span];
                let failed = if record.is_error() { ", failed" } else { "" };
                let own_time = format_duration(self.layout.tree.own_times[span]);
                let duration = format_duration(record.duration());
                (record.span.name.clone(), format!("{duration}, own time {own_time}{failed}"))
            }
            PieceContent::Summary(_) => {
                let rows = self.bands.bands[hovered.lane].rows_of_line(hovered.line);
                let rows = &self.layout.lanes[hovered.lane].rows[rows];
                let blocks = |row: &LaneRow| row.blocks_within(hovered.start, hovered.end);
                let span_count = rows.iter().map(|row| blocks(row).len()).sum();
                let failed_count: usize = rows.iter().map(|row| row.failed_count(blocks(row))).sum();
                let failed =
                    if failed_count > 0 { format!(", {failed_count} failed") } else { String::new() };
                (format!("{}{failed}", format_count(span_count, "span")), "Click to zoom in".into())
            }
        };
        let tooltip = v_flex()
            .max_w(px(420.))
            .px_3()
            .py_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_sm()
            .child(div().font_semibold().child(title))
            .child(div().text_color(theme.muted_foreground).child(facts));
        Some(deferred(
            anchored().position(hovered.position).snap_to_window_with_margin(px(8.)).child(tooltip),
        ))
    }
}
