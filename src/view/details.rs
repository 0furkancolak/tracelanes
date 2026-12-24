//! Everything about the selected span.

use gpui_kit::{
    component::{
        ActiveTheme as _, IconName, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        label::Label,
        scroll::ScrollableElement as _,
        v_flex,
    },
    prelude::FluentBuilder as _,
    *,
};
use opentelemetry_proto::tonic::{
    common::v1::KeyValue,
    trace::v1::span::{Event, SpanKind},
};

use super::{
    failure::Failure,
    format::{format_duration, format_hex, format_value, shorten},
};
use crate::{lanes::LaneLayout, store::SpanRecord, theme::lane_colors, tree::SpanTree};

const FACT_NAME_WIDTH: Pixels = px(92.);

pub fn render_details(
    layout: &LaneLayout,
    span: usize,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let tree = &layout.tree;
    let record = &tree.spans[span];
    let failure = Failure::of(record);
    let stack_trace = failure.as_ref().and_then(|failure| failure.stack_trace.clone());
    let span_attributes = &record.span.attributes;
    let resource = &record.origin.resource;
    let events = record.span.events.iter().enumerate();
    let events = events.map(|(index, event)| render_event(index, event, failure.as_ref(), tree.start, cx));
    v_flex()
        .id("span-details")
        .size_full()
        .overflow_y_scrollbar()
        .p(px(18.))
        .gap_6()
        .text_size(px(13.))
        .child(
            v_flex()
                .gap_4()
                .child(render_heading(record, on_close, cx))
                .children(failure.as_ref().map(|failure| render_message(failure, cx)))
                .child(render_facts(facts(tree, span), cx)),
        )
        .children(stack_trace.map(|stack| section("Stack trace").child(monospace("stack-trace", stack, cx))))
        .when(!span_attributes.is_empty(), |this| {
            this.child(section("Attributes").child(render_attributes("attribute", span_attributes, cx)))
        })
        .when(!record.span.events.is_empty(), |this| this.child(section("Events").children(events)))
        .when(!resource.is_empty(), |this| {
            this.child(section("Resource").child(render_attributes("resource", resource, cx)))
        })
        .child(section("IDs").child(render_ids(record, cx)))
}

fn render_heading(
    record: &SpanRecord,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let name = Label::new(record.span.name.clone()).id("span-name").selectable(true);
    let close_button = Button::new("close-details")
        .icon(IconName::Close)
        .ghost()
        .xsmall()
        .tooltip("Close details")
        .on_click(on_close);
    let name_and_close = h_flex()
        .items_start()
        .justify_between()
        .gap_2()
        .child(div().min_w_0().text_size(px(19.)).line_height(px(25.)).font_semibold().child(name))
        .child(close_button);
    let service = format!("{}, {}", record.origin.service, format_duration(record.duration()));
    v_flex().gap_1().child(name_and_close).child(muted(service, cx))
}

fn render_message(failure: &Failure, cx: &App) -> Div {
    let colors = lane_colors(cx);
    div()
        .pl_3()
        .border_l_3()
        .border_color(colors.failed)
        .text_color(colors.failure_text)
        .child(selectable("failure", failure.message.clone()))
}

struct Fact {
    name: &'static str,
    value: String,
}

fn facts(tree: &SpanTree, span: usize) -> Vec<Fact> {
    let record = &tree.spans[span];
    let fact = |name, value| Fact { name, value };
    let mut facts = vec![
        fact("Starts at", format_offset(record.start(), tree.start)),
        fact("Own time", format_duration(tree.own_times[span])),
    ];
    if let Some(caller) = tree.parents[span] {
        facts.push(fact("Called by", tree.spans[caller].span.name.clone()));
    } else if !record.span.parent_span_id.is_empty() {
        facts.push(fact("Called by", "A span that has not arrived".into()));
    }
    if let Some(kind) = kind_name(record.span.kind) {
        facts.push(fact("Kind", kind.into()));
    }
    if let Some(scope) = record.origin.scope.as_ref().filter(|scope| !scope.name.is_empty()) {
        facts.push(fact("Scope", format!("{} {}", scope.name, scope.version)));
    }
    facts
}

fn kind_name(kind: i32) -> Option<&'static str> {
    match SpanKind::try_from(kind).ok()? {
        SpanKind::Unspecified => None,
        SpanKind::Internal => Some("Internal"),
        SpanKind::Server => Some("Server"),
        SpanKind::Client => Some("Client"),
        SpanKind::Producer => Some("Producer"),
        SpanKind::Consumer => Some("Consumer"),
    }
}

fn render_facts(facts: Vec<Fact>, cx: &App) -> Div {
    v_flex().gap(px(7.)).children(facts.into_iter().enumerate().map(|(index, fact)| {
        h_flex()
            .items_start()
            .gap_2()
            .child(muted(fact.name, cx).w(FACT_NAME_WIDTH).flex_shrink_0())
            .child(div().min_w_0().flex_1().child(selectable(("fact", index), fact.value)))
    }))
}

fn render_event(
    index: usize,
    event: &Event,
    failure: Option<&Failure>,
    trace_start: u64,
    cx: &App,
) -> Stateful<Div> {
    let is_told = |attribute: &&KeyValue| failure.is_some_and(|failure| failure.tells(attribute));
    let attributes = event.attributes.iter().filter(|attribute| !is_told(attribute));
    let time = format_offset(event.time_unix_nano, trace_start);
    v_flex()
        .id(("event", index))
        .gap_2()
        .child(
            h_flex()
                .justify_between()
                .gap_2()
                .child(div().min_w_0().child(event.name.clone()))
                .child(muted(time, cx).flex_shrink_0()),
        )
        .child(render_attributes("event-attribute", attributes, cx))
}

/// Keys above values, so neither long keys nor long values break in a narrow panel.
fn render_attributes<'a>(
    id: &'static str,
    attributes: impl IntoIterator<Item = &'a KeyValue>,
    cx: &App,
) -> Div {
    v_flex().gap_2p5().children(attributes.into_iter().enumerate().map(|(index, attribute)| {
        v_flex()
            .child(muted(attribute.key.clone(), cx).text_size(px(12.)))
            .child(selectable((id, index), format_value(attribute.value.as_ref())))
    }))
}

fn render_ids(record: &SpanRecord, cx: &App) -> Div {
    let span = &record.span;
    let ids = [
        ("span-id", "Span", &span.span_id),
        ("parent-id", "Parent span", &span.parent_span_id),
        ("trace-id", "Trace", &span.trace_id),
    ];
    let present = ids.into_iter().filter(|(_, _, bytes)| !bytes.is_empty());
    v_flex().gap_2p5().children(present.map(|(id, name, bytes)| {
        v_flex().child(muted(name, cx).text_size(px(12.))).child(monospace(id, format_hex(bytes), cx))
    }))
}

fn section(title: &'static str) -> Div {
    v_flex().gap_2().child(div().font_semibold().child(title))
}

fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_color(cx.theme().muted_foreground).child(text.into())
}

fn monospace(id: &'static str, text: String, cx: &App) -> Div {
    div()
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(px(11.5))
        .line_height(px(18.))
        .child(selectable(id, text))
}

fn selectable(id: impl Into<ElementId>, text: String) -> Label {
    Label::new(shorten(text)).id(id).selectable(true)
}

/// Time since the trace started.
fn format_offset(time: u64, trace_start: u64) -> String {
    format_duration(time.saturating_sub(trace_start))
}
