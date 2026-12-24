//! Measures the real window with one large trace.
//! usage: bench <spans>, one more than asked of loadgen if that one has workers; then send a small trace, which opens by itself, and one of that size with loadgen.
//! Keep the window visible.

use std::time::{Duration, Instant};

use gpui_kit::*;
use otel_viewer::{
    receiver::{GRPC_PORT, HTTP_PORT, Shared, start},
    store::DEFAULT_CAPACITY_BYTES,
    time_window::TimeWindow,
    view::Viewer,
};

async fn next_frame(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<Instant> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    window.update(cx, |_, window, _| window.on_next_frame(move |_, _| _ = tx.send(Instant::now())))?;
    // macOS stops sending frames to a covered window.
    tokio::select! {
        at = rx => Ok(at?),
        _ = cx.background_executor().timer(Duration::from_secs(3)) => {
            let active = window.update(cx, |_, window, _| window.is_window_active())?;
            anyhow::bail!("no frame for 3 s, window active: {active}")
        }
    }
}

fn report_memory() -> Result<()> {
    let pid = std::process::id().to_string();
    let rss = std::process::Command::new("ps").args(["-o", "rss=", "-p", &pid]).output()?;
    println!("memory: {} MB", String::from_utf8(rss.stdout)?.trim().parse::<usize>()? / 1024);
    Ok(())
}

fn draw(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<Duration> {
    let start = Instant::now();
    window.update(cx, |_, window, cx| window.draw(cx).clear(cx))?;
    Ok(start.elapsed())
}

fn report(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let ms = |at: f64| times[((times.len() - 1) as f64 * at) as usize].as_secs_f64() * 1e3;
    println!(
        "{name}: {} samples, median {:.1} ms, p95 {:.1} ms, max {:.1} ms",
        times.len(),
        ms(0.5),
        ms(0.95),
        ms(1.)
    );
}

/// What the view does in each measured frame.
#[derive(Clone, Copy, Debug)]
enum Motion {
    /// Half of the trace in view, where most spans are merged.
    Pan,
    /// From the whole trace to a ten-thousandth of it.
    Zoom,
    /// A thousandth of the trace in view, where spans have names.
    PanZoomedIn,
}

impl Motion {
    fn apply(self, window: &mut TimeWindow, step: usize) {
        let total = window.trace_duration();
        let progress = step as f64 / 240.;
        match self {
            Self::Pan => window.show(total * progress / 2., total / 2.),
            Self::Zoom => {
                window.show(0., total);
                window.zoom(total * 0.6, 10_f64.powf(4. * progress));
            }
            Self::PanZoomedIn => window.show(total * (0.3 + progress / 100.), total / 1_000.),
        }
    }
}

async fn run(window: AnyWindowHandle, view: Entity<Viewer>, spans: usize, cx: &mut AsyncApp) -> Result<()> {
    let tick = Duration::from_millis(1);
    let trace = loop {
        cx.background_executor().timer(Duration::from_millis(50)).await;
        if let Some(trace) =
            view.read_with(cx, |view, cx| view.newest_trace(cx)).filter(|trace| trace.span_count == spans)
        {
            break trace;
        }
    };
    cx.background_executor().timer(Duration::from_secs(1)).await;
    println!("received {spans} spans");

    let clicked = Instant::now();
    view.update(cx, |view, cx| view.open_trace(trace, cx));
    while view.read_with(cx, |view, cx| view.shown_spans(cx)) != spans {
        cx.background_executor().timer(tick).await;
    }
    println!("laid out: {:.1} ms", clicked.elapsed().as_secs_f64() * 1e3);
    draw(window, cx)?;
    println!("open, until drawn: {:.1} ms", clicked.elapsed().as_secs_f64() * 1e3);

    report_memory()?;
    let lanes = view.read_with(cx, |view, _| view.lanes().clone());
    let mut covered = None;
    for motion in [Motion::Pan, Motion::Zoom, Motion::PanZoomedIn] {
        let (mut frames, mut draws) = (Vec::new(), Vec::new());
        let mut last = Instant::now();
        for step in 0..240 {
            lanes.update(cx, |lanes, cx| lanes.change_window(|window| motion.apply(window, step), cx));
            draws.push(draw(window, cx)?);
            if covered.is_none() {
                match next_frame(window, cx).await {
                    Ok(now) => frames.push(now - std::mem::replace(&mut last, now)),
                    Err(error) => covered = Some(error),
                }
            }
        }
        report(&format!("{motion:?}, main thread draw"), draws);
        match &covered {
            None => report(&format!("{motion:?}, frame interval"), frames),
            Some(error) => println!("{motion:?}, frame interval: not measured, {error}"),
        }
        report_memory()?;
    }
    Ok(())
}

fn main() {
    let spans = std::env::args().nth(1).and_then(|a| a.parse().ok()).expect("usage: bench <spans>");
    let shared = Shared::new(DEFAULT_CAPACITY_BYTES);
    let listening = Ok(start(shared.clone(), GRPC_PORT, HTTP_PORT).unwrap());
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        otel_viewer::theme::init(cx);
        let bounds = Bounds::centered(None, size(px(1400.), px(900.)), cx);
        let options =
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
        let opening = gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| Viewer::new(shared, listening, window, cx))
        });
        cx.activate(true);
        cx.spawn(async move |cx| {
            let result = match opening.await {
                Ok((window, view)) => run(window, view, spans, cx).await,
                Err(error) => Err(error),
            };
            if let Err(error) = result {
                eprintln!("{error:#}");
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
