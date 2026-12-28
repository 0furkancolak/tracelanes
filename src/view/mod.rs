//! The window: trace list, service lanes and span details.

mod connection_help;
mod details;
mod empty_state;
mod failure;
mod format;
mod hovered_block;
mod lane_bands;
mod lane_labels;
mod lane_painting;
mod lanes_view;
mod pointer;
mod refresh;
mod status;
mod time_axis;
mod trace_header;
mod trace_list;
mod update_bar;
mod viewer;
mod zoom_strip;

pub use lanes_view::LanesView;
pub use update_bar::{CHECKS_LABEL, ChangeUpdateChecks, LOOK_LABEL, LookForUpdate};
pub use viewer::Viewer;
