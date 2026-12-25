//! Drives the real view in a headless window. Run with `cargo test --features driver`.
#![cfg(feature = "driver")]

use std::time::Duration;

use gpui_kit::{
    AppContext as _, Focusable as _, TestAppContext, base::Root, px, size, test::TestWindowExt as _,
};
use opentelemetry_proto::tonic::trace::v1::{ResourceSpans, ScopeSpans, Span};
use otel_viewer::{
    receiver::{Endpoints, Shared},
    view::Viewer,
};

fn spans(trace: u8, count: u8) -> Vec<ResourceSpans> {
    let spans = (1..=count)
        .map(|i| Span {
            trace_id: vec![trace; 16],
            span_id: vec![i; 8],
            parent_span_id: if i == 1 { vec![] } else { vec![1; 8] },
            name: format!("span {i}"),
            start_time_unix_nano: 1_000 + i as u64,
            end_time_unix_nano: 2_000,
            ..Default::default()
        })
        .collect();
    vec![ResourceSpans {
        scope_spans: vec![ScopeSpans { spans, ..Default::default() }],
        ..Default::default()
    }]
}

#[gpui_kit::test]
async fn opens_a_trace_selects_a_span_and_follows_new_ones(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        otel_viewer::theme::init(cx);
    });
    let shared = Shared::new(usize::MAX);
    let mut content = None;
    let window = cx.open_window(size(px(1400.), px(900.)), |window, cx| {
        let endpoints =
            Endpoints { grpc: "127.0.0.1:4317".parse().unwrap(), http: "127.0.0.1:4318".parse().unwrap() };
        let view = cx.new(|cx| Viewer::new(shared.clone(), Ok(endpoints), window, cx));
        content = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = content.unwrap();
    let receive = |batch, cx: &mut TestAppContext| {
        shared.store.lock().unwrap().insert(batch);
        shared.changed.notify_one();
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
    };

    // Before the first trace, the settings are there to copy.
    cx.update_window(window.into(), |_, window, cx| {
        window.draw(cx).clear(cx);
        window.click(("app", 1usize), cx);
        let copied = cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
        assert!(copied.ends_with("OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318"), "{copied}");
    })
    .unwrap();

    receive(spans(1, 3), cx);
    view.read_with(cx, |view, cx| assert_eq!((view.trace_count(cx), view.shown_spans(cx)), (1, 3)));

    let lanes = view.read_with(cx, |view, _| view.lanes().clone());
    lanes.update(cx, |lanes, cx| lanes.select(Some(1), cx));
    cx.run_until_parked();
    lanes.read_with(cx, |lanes, _| assert_eq!(lanes.selected_span().unwrap().span.name, "span 2"));
    cx.update_window(window.into(), |_, window, cx| {
        window.draw(cx).clear(cx);
        assert!(window.try_find("span-name").is_some());
    })
    .unwrap();

    // Another trace arrives, and more of this one: both show, and the selection stays.
    receive(spans(2, 1), cx);
    let mut more = spans(1, 5);
    more[0].scope_spans[0].spans.drain(..3);
    receive(more, cx);
    view.read_with(cx, |view, cx| {
        assert_eq!((view.trace_count(cx), view.shown_spans(cx)), (2, 5));
        assert_eq!(view.lanes().read(cx).selected_span().unwrap().span.name, "span 2");
    });

    // Zooming to a span brings it close; Escape clears the selection and leaves the zoom.
    lanes.update(cx, |lanes, cx| lanes.change_window(|window| window.show(0., 1.), cx));
    lanes.read_with(cx, |lanes, _| assert!(!lanes.window().is_whole()));
    cx.update_window(window.into(), |_, window, cx| {
        let focus = lanes.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        window.draw(cx).clear(cx);
    })
    .unwrap();
    cx.simulate_keystrokes(window.into(), "up");
    lanes.read_with(cx, |lanes, _| assert_ne!(lanes.selected(), Some(1)));
    cx.simulate_keystrokes(window.into(), "escape");
    lanes.read_with(cx, |lanes, _| assert!(lanes.selected().is_none() && !lanes.window().is_whole()));
    cx.simulate_keystrokes(window.into(), "0");
    lanes.read_with(cx, |lanes, _| assert!(lanes.window().is_whole()));
}
