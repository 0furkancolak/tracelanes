//! The part of a trace that is in view.

/// The shortest time the view can show, in nanoseconds.
const MIN_LENGTH: f64 = 200.;

/// Nanoseconds since the trace started. Always inside the trace.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TimeWindow {
    pub start: f64,
    pub end: f64,
    trace_duration: f64,
}

impl TimeWindow {
    pub fn whole(trace_duration: u64) -> Self {
        let trace_duration = trace_duration.max(1) as f64;
        Self { start: 0., end: trace_duration, trace_duration }
    }

    pub fn length(&self) -> f64 {
        self.end - self.start
    }

    pub fn trace_duration(&self) -> f64 {
        self.trace_duration
    }

    pub fn is_whole(&self) -> bool {
        self.length() >= self.trace_duration
    }

    /// Shows `length` nanoseconds from `start`, or the nearest part of the trace.
    pub fn show(&mut self, start: f64, length: f64) {
        let length = length.max(MIN_LENGTH).min(self.trace_duration);
        self.start = start.clamp(0., self.trace_duration - length);
        self.end = self.start + length;
    }

    pub fn move_by(&mut self, time: f64) {
        self.show(self.start + time, self.length());
    }

    /// A factor above 1 shows less time. What is at `center` stays where it is.
    pub fn zoom(&mut self, center: f64, factor: f64) {
        let length = (self.length() / factor).max(MIN_LENGTH).min(self.trace_duration);
        let share_before_center = (center - self.start) / self.length();
        self.show(center - share_before_center * length, length);
    }

    /// Follows a trace that got more spans, some of which may start before the earlier ones.
    pub fn follow_growth(&mut self, starts_earlier_by: u64, trace_duration: u64) {
        let before = *self;
        *self = Self::whole(trace_duration);
        if !before.is_whole() {
            self.show(before.start + starts_earlier_by as f64, before.length());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooms_around_a_point_and_stays_inside_the_trace() {
        let mut window = TimeWindow::whole(100_000);
        window.zoom(25_000., 2.);
        assert_eq!((window.start, window.end), (12_500., 62_500.));
        window.move_by(90_000.);
        assert_eq!((window.start, window.end), (50_000., 100_000.));
        window.zoom(60_000., 0.1);
        assert!(window.is_whole());
        window.zoom(0., 1e9);
        assert_eq!(window.length(), MIN_LENGTH);
    }

    #[test]
    fn keeps_its_place_when_the_trace_grows() {
        let mut window = TimeWindow::whole(1_000);
        window.follow_growth(0, 5_000);
        assert!(window.is_whole());
        window.show(1_000., 500.);
        window.follow_growth(200, 9_000);
        assert_eq!((window.start, window.end), (1_200., 1_700.));
    }

    #[test]
    fn accepts_a_trace_without_duration() {
        let mut window = TimeWindow::whole(0);
        window.zoom(0., 2.);
        assert_eq!((window.start, window.end), (0., 1.));
    }
}
