//! Sends synthetic traces over OTLP/gRPC.
//! usage: loadgen [endpoint] [spans per trace] [traces] [workers that run at once]

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use opentelemetry_proto::tonic::{
    collector::trace::v1::{ExportTraceServiceRequest, trace_service_client::TraceServiceClient},
    common::v1::{AnyValue, KeyValue, any_value::Value},
    resource::v1::Resource,
    trace::v1::{ResourceSpans, ScopeSpans, Span, Status, span::Event},
};

const SERVICES: [&str; 6] = ["gateway", "checkout", "inventory", "payments", "postgres", "redis"];
const OPS: [&str; 6] = ["GET /cart", "place_order", "reserve_items", "authorize", "SELECT items", "HGETALL"];
const MAX_DEPTH: usize = 24;
const BATCH: usize = 512;

/// xorshift, so every run and every viewer gets the same trace shape.
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn attr(key: &str, value: Value) -> KeyValue {
    KeyValue { key: key.into(), value: Some(AnyValue { value: Some(value) }), ..Default::default() }
}

/// One trace as a depth-first walk: a span ends when the walk leaves it, so children always nest.
fn trace(rng: &mut Rng, trace_id: [u8; 16], count: usize, start: u64) -> Vec<(usize, Span)> {
    let mut now = start;
    let mut spans: Vec<(usize, Span)> = Vec::with_capacity(count);
    let mut stack: Vec<usize> = Vec::new();
    for i in 0..count {
        // The root stays open; elsewhere the walk usually goes deeper or closes a few levels.
        while stack.len() > 1 && (stack.len() >= MAX_DEPTH || rng.below(100) < 45) {
            now += 1_000 + rng.below(20_000);
            let done = stack.pop().unwrap();
            spans[done].1.end_time_unix_nano = now;
        }
        now += 1_000 + rng.below(50_000);
        let kind = rng.below(SERVICES.len() as u64) as usize;
        let failed = i > 0 && rng.below(50) == 0;
        let mut span = Span {
            trace_id: trace_id.to_vec(),
            span_id: (rng.0 ^ i as u64).to_be_bytes().to_vec(),
            parent_span_id: stack.last().map(|&p| spans[p].1.span_id.clone()).unwrap_or_default(),
            name: if i == 0 { format!("load test {count} spans") } else { OPS[kind].into() },
            kind: 2,
            start_time_unix_nano: now,
            attributes: vec![
                attr("http.request.method", Value::StringValue("GET".into())),
                attr("url.path", Value::StringValue(format!("/items/{i}"))),
                attr("http.response.status_code", Value::IntValue(if failed { 500 } else { 200 })),
                attr("server.address", Value::StringValue(format!("{}.internal", SERVICES[kind]))),
                attr("db.query.text", Value::StringValue("SELECT * FROM items WHERE id = $1".into())),
                attr("cache.hit", Value::BoolValue(rng.below(2) == 0)),
                attr("queue.wait_ms", Value::DoubleValue(rng.below(1000) as f64 / 10.0)),
                attr("thread.id", Value::IntValue(rng.below(64) as i64)),
            ],
            status: Some(Status {
                code: if failed { 2 } else { 0 },
                message: if failed { "upstream returned 500".into() } else { String::new() },
            }),
            ..Default::default()
        };
        if failed {
            span.events.push(Event {
                time_unix_nano: now + 500,
                name: "exception".into(),
                attributes: vec![attr("exception.type", Value::StringValue("UpstreamError".into()))],
                ..Default::default()
            });
        }
        spans.push((kind, span));
        stack.push(i);
    }
    for open in stack.into_iter().rev() {
        now += 1_000;
        spans[open].1.end_time_unix_nano = now;
    }
    spans
}

/// A root that starts many workers at once, each a trace of its own shape.
fn concurrent_trace(
    rng: &mut Rng,
    trace_id: [u8; 16],
    count: usize,
    start: u64,
    workers: usize,
) -> Vec<(usize, Span)> {
    let mut spans = trace(rng, trace_id, 1, start);
    let root_id = spans[0].1.span_id.clone();
    spans[0].1.name = format!("load test {workers} workers");
    for worker in 0..workers {
        let worker_start = start + 1_000 * worker as u64;
        let mut work = trace(rng, trace_id, count / workers, worker_start);
        work[0].1.name = format!("worker {worker}");
        work[0].1.parent_span_id = root_id.clone();
        spans.extend(work);
    }
    spans[0].1.end_time_unix_nano = spans.iter().map(|(_, span)| span.end_time_unix_nano).max().unwrap();
    spans
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let endpoint = args.next().unwrap_or("http://127.0.0.1:4317".into());
    let count: usize = args.next().map_or(Ok(10_000), |a| a.parse())?;
    let traces: usize = args.next().map_or(Ok(1), |a| a.parse())?;
    let workers: usize = args.next().map_or(Ok(1), |a| a.parse())?;

    let mut client = TraceServiceClient::connect(endpoint).await?;
    let clock = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos() as u64;
    let mut sending = std::time::Duration::ZERO;
    for t in 0..traces {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (t as u64 + 1) ^ ((count as u64) << 20));
        let mut trace_id = [0u8; 16];
        trace_id[..8].copy_from_slice(&clock.to_be_bytes());
        trace_id[8..].copy_from_slice(&(t as u64 + 1).to_be_bytes());
        // Starts a minute back so "last N minutes" filters in other viewers include it.
        let start = clock - 60_000_000_000 + t as u64 * 1_000_000;
        let spans = match workers {
            1 => trace(&mut rng, trace_id, count, start),
            _ => concurrent_trace(&mut rng, trace_id, count, start, workers),
        };
        for batch in spans.chunks(BATCH) {
            let resource_spans = (0..SERVICES.len())
                .map(|s| ResourceSpans {
                    resource: Some(Resource {
                        attributes: vec![attr("service.name", Value::StringValue(SERVICES[s].into()))],
                        ..Default::default()
                    }),
                    scope_spans: vec![ScopeSpans {
                        spans: batch.iter().filter(|(k, _)| *k == s).map(|(_, span)| span.clone()).collect(),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .collect();
            let sent = Instant::now();
            client.export(ExportTraceServiceRequest { resource_spans }).await?;
            sending += sent.elapsed();
        }
    }
    println!("sent {traces} x {count} spans, {:.2} s in export calls", sending.as_secs_f64());
    Ok(())
}
