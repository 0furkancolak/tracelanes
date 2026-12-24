//! Round times to label the axis with.

use crate::merge::TimeScale;

const MIN_LABEL_DISTANCE: f64 = 96.;

#[derive(Debug, PartialEq)]
pub struct Tick {
    pub x: f32,
    pub label: String,
}

pub fn ticks(scale: &TimeScale) -> Vec<Tick> {
    let step = round_step(scale.nanos_per_pixel * MIN_LABEL_DISTANCE);
    let first = (scale.start / step).ceil() as u64;
    let last = (scale.end() / step).floor() as u64;
    let tick = |index: u64| {
        let time = index as f64 * step;
        Tick { x: scale.x(time), label: format_tick(time, step, scale.end()) }
    };
    (first..=last).map(tick).collect()
}

/// The smallest of 1, 2, 5, 10, 20, 50... that is at least this long.
fn round_step(min: f64) -> f64 {
    let magnitude = 10_f64.powf(min.max(1.).log10().floor());
    let factor = [1., 2., 5.].into_iter().find(|factor| factor * magnitude >= min).unwrap_or(10.);
    factor * magnitude
}

/// `last_time` picks the unit, so that all labels in view have the same.
fn format_tick(time: f64, step: f64, last_time: f64) -> String {
    if time == 0. {
        return "0".into();
    }
    let (unit, name) = match last_time {
        ..1e3 => (1., "ns"),
        1e3..1e6 => (1e3, "µs"),
        1e6..1e9 => (1e6, "ms"),
        _ => (1e9, "s"),
    };
    let decimals = (unit / step).log10().ceil().max(0.) as usize;
    format!("{:.decimals$} {name}", time / unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(time: std::ops::Range<f64>) -> Vec<String> {
        ticks(&TimeScale::new(time, 500.)).into_iter().map(|tick| tick.label).collect()
    }

    #[test]
    fn labels_round_times_with_the_decimals_they_need() {
        assert_eq!(labels(0. ..412e6), ["0", "100 ms", "200 ms", "300 ms", "400 ms"]);
        assert_eq!(labels(100.05e6..100.45e6), ["100.1 ms", "100.2 ms", "100.3 ms", "100.4 ms"]);
        assert_eq!(labels(0. ..5e9), ["0", "1 s", "2 s", "3 s", "4 s", "5 s"]);
    }
}
