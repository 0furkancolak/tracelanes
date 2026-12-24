//! Sends the traces of a small made-up shop, one of them with a failed payment.
//! usage: demo [endpoint]

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use opentelemetry_proto::tonic::{
    collector::trace::v1::{ExportTraceServiceRequest, trace_service_client::TraceServiceClient},
    common::v1::{AnyValue, KeyValue, any_value::Value},
    resource::v1::Resource,
    trace::v1::{
        ResourceSpans, ScopeSpans, Span, Status,
        span::{Event, SpanKind},
    },
};

const TIMED_OUT: &str = "PaymentTimeout: api.payments.example did not answer in 80 ms";
const STACK_TRACE: &str = "\
Traceback (most recent call last):
  File \"/app/payments/charge.py\", line 48, in charge
    response = client.post(\"/v1/charges\", json=charge)
  File \"/app/payments/client.py\", line 21, in post
    raise PaymentTimeout(self.host, timeout_ms)
PaymentTimeout: api.payments.example did not answer in 80 ms";

/// A span with its calls. Times are milliseconds since the trace started.
struct Work {
    service: &'static str,
    name: &'static str,
    start: u64,
    end: u64,
    attributes: Vec<(&'static str, &'static str)>,
    failure: Option<&'static str>,
    calls: Vec<Work>,
}

fn work(service: &'static str, name: &'static str, start: u64, end: u64) -> Work {
    Work { service, name, start, end, attributes: Vec::new(), failure: None, calls: Vec::new() }
}

impl Work {
    fn failed(mut self, message: &'static str) -> Self {
        self.failure = Some(message);
        self
    }

    fn with(mut self, key: &'static str, value: &'static str) -> Self {
        self.attributes.push((key, value));
        self
    }

    fn calls(mut self, calls: Vec<Work>) -> Self {
        self.calls = calls;
        self
    }
}

fn failed_checkout() -> Work {
    let charge = |start, end, attempt| {
        work("payments", "POST /v1/charges", start, end)
            .failed(TIMED_OUT)
            .with("http.request.method", "POST")
            .with("server.address", "api.payments.example")
            .with("url.path", "/v1/charges")
            .with("http.request.resend_count", attempt)
    };
    work("storefront", "POST /checkout", 0, 412)
        .failed("The payment did not go through")
        .with("http.request.method", "POST")
        .with("http.response.status_code", "502")
        .calls(vec![
            work("auth", "validate session", 4, 26).calls(vec![work("redis", "GET session", 8, 14)]),
            work("cart", "load cart", 28, 102).calls(vec![
                work("postgres", "SELECT cart_items", 32, 70),
                work("cart", "price items", 72, 100).calls(vec![work("redis", "GET prices", 74, 83)]),
            ]),
            work("inventory", "reserve stock", 104, 162).calls(vec![
                work("postgres", "SELECT stock", 108, 139),
                work("postgres", "UPDATE stock", 141, 158),
            ]),
            work("payments", "charge card", 164, 384).failed("Gave up after 2 attempts").calls(vec![
                work("payments", "load customer", 167, 186).calls(vec![work(
                    "postgres",
                    "SELECT customers",
                    169,
                    183,
                )]),
                charge(188, 270, "0"),
                work("payments", "wait before retry", 270, 294),
                charge(294, 376, "1"),
                work("postgres", "INSERT payment_attempts", 377, 383),
            ]),
            work("inventory", "release stock", 386, 400).calls(vec![work(
                "postgres",
                "UPDATE stock",
                388,
                398,
            )]),
            work("storefront", "render error page", 401, 411),
        ])
}

fn product_page() -> Work {
    work("storefront", "GET /products/{id}", 0, 63).calls(vec![
        work("catalog", "load product", 3, 41).calls(vec![work("postgres", "SELECT products", 6, 37)]),
        work("inventory", "count stock", 3, 28).calls(vec![work("redis", "GET stock", 5, 9)]),
        work("storefront", "render page", 42, 61),
    ])
}

fn search() -> Work {
    work("storefront", "GET /search", 0, 148).calls(vec![
        work("catalog", "search products", 4, 126).calls(vec![work("postgres", "SELECT products", 9, 112)]),
        work("storefront", "render page", 127, 146),
    ])
}

fn add_to_cart() -> Work {
    work("storefront", "POST /cart/items", 0, 37).calls(vec![
        work("auth", "validate session", 2, 8).calls(vec![work("redis", "GET session", 3, 6)]),
        work("cart", "add item", 9, 34).calls(vec![work("postgres", "INSERT cart_items", 13, 31)]),
    ])
}

fn text(key: &str, value: &str) -> KeyValue {
    let value = AnyValue { value: Some(Value::StringValue(value.into())) };
    KeyValue { key: key.into(), value: Some(value), ..Default::default() }
}

/// Turns the work of one trace into spans, each in the resource of its service.
struct Exporter {
    trace_id: [u8; 16],
    trace_start: u64,
    span_count: u64,
    spans: Vec<ResourceSpans>,
}

impl Exporter {
    fn add(&mut self, work: &Work, parent_span_id: Vec<u8>) {
        self.span_count += 1;
        let span_id = self.span_count.to_be_bytes().to_vec();
        let kind = if parent_span_id.is_empty() { SpanKind::Server } else { SpanKind::Client };
        let time = |milliseconds: u64| self.trace_start + milliseconds * 1_000_000;
        let mut span = Span {
            trace_id: self.trace_id.to_vec(),
            span_id: span_id.clone(),
            parent_span_id,
            name: work.name.into(),
            kind: kind.into(),
            start_time_unix_nano: time(work.start),
            end_time_unix_nano: time(work.end),
            attributes: work.attributes.iter().map(|(key, value)| text(key, value)).collect(),
            ..Default::default()
        };
        if let Some(message) = work.failure {
            span.status = Some(Status { code: 2, message: message.into() });
        }
        if work.failure == Some(TIMED_OUT) {
            span.events = vec![Event {
                name: "exception".into(),
                time_unix_nano: time(work.end),
                attributes: vec![text("exception.stacktrace", STACK_TRACE)],
                ..Default::default()
            }];
        }
        self.spans.push(ResourceSpans {
            resource: Some(Resource {
                attributes: vec![text("service.name", work.service)],
                ..Default::default()
            }),
            scope_spans: vec![ScopeSpans { spans: vec![span], ..Default::default() }],
            ..Default::default()
        });
        for call in &work.calls {
            self.add(call, span_id.clone());
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let endpoint = std::env::args().nth(1).unwrap_or("http://127.0.0.1:4317".into());
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
    // The viewer opens the newest trace first, which is the last one here.
    let traces = [product_page(), search(), add_to_cart(), product_page(), failed_checkout()];
    let mut resource_spans = Vec::new();
    for (index, work) in traces.iter().enumerate() {
        let start = now - Duration::from_secs(2 * (traces.len() - index) as u64);
        let trace_id = (now.as_nanos() + index as u128).to_be_bytes();
        let trace_start = start.as_nanos() as u64;
        let mut exporter = Exporter { trace_id, trace_start, span_count: 0, spans: Vec::new() };
        exporter.add(work, Vec::new());
        resource_spans.append(&mut exporter.spans);
    }
    TraceServiceClient::connect(endpoint).await?.export(ExportTraceServiceRequest { resource_spans }).await?;
    println!("sent {} traces", traces.len());
    Ok(())
}
