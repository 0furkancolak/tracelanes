//! OTLP trace receiver: gRPC, and HTTP with protobuf or JSON bodies. Listens on loopback only.

use std::{
    ffi::OsString,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream},
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::{Context as _, ensure};
use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode, header::CONTENT_TYPE},
    response::{IntoResponse, Response},
    routing::post,
};
use opentelemetry_proto::tonic::collector::trace::v1::{
    ExportTracePartialSuccess, ExportTraceServiceRequest, ExportTraceServiceResponse,
    trace_service_server::{TraceService, TraceServiceServer},
};
use prost::Message;
use tokio::sync::Notify;
use tonic::{codec::CompressionEncoding, transport::server::TcpIncoming};
use tower_http::decompression::RequestDecompressionLayer;

use crate::{otlp_json, store::Store};

pub const GRPC_PORT_VARIABLE: &str = "OTEL_VIEWER_GRPC_PORT";
pub const HTTP_PORT_VARIABLE: &str = "OTEL_VIEWER_HTTP_PORT";
const MAX_REQUEST_BYTES: usize = 64 * 1024 * 1024;

/// The store, and a signal that it changed.
pub struct Shared {
    pub store: Mutex<Store>,
    pub changed: Notify,
}

impl Shared {
    pub fn new(capacity: usize) -> Arc<Self> {
        Arc::new(Self { store: Mutex::new(Store::new(capacity)), changed: Notify::new() })
    }

    fn accept(&self, request: ExportTraceServiceRequest) -> ExportTraceServiceResponse {
        let rejected = self.store.lock().unwrap().insert(request.resource_spans);
        self.changed.notify_one();
        ExportTraceServiceResponse {
            partial_success: (rejected > 0).then(|| ExportTracePartialSuccess {
                rejected_spans: rejected as i64,
                error_message: "invalid span or trace id, or the trace is larger than the store".into(),
            }),
        }
    }
}

struct Grpc(Arc<Shared>);

#[tonic::async_trait]
impl TraceService for Grpc {
    async fn export(
        &self,
        request: tonic::Request<ExportTraceServiceRequest>,
    ) -> Result<tonic::Response<ExportTraceServiceResponse>, tonic::Status> {
        Ok(tonic::Response::new(self.0.accept(request.into_inner())))
    }
}

/// How a request over HTTP is written, and its response too.
#[derive(Clone, Copy)]
enum Encoding {
    Protobuf,
    Json,
}

impl Encoding {
    fn of(headers: &HeaderMap) -> Option<Self> {
        let content_type = headers.get(CONTENT_TYPE)?.to_str().ok()?;
        // Parameters, such as the charset, follow a semicolon.
        let media_type = content_type.split(';').next()?.trim();
        [Self::Protobuf, Self::Json]
            .into_iter()
            .find(|encoding| media_type.eq_ignore_ascii_case(encoding.media_type()))
    }

    fn media_type(self) -> &'static str {
        match self {
            Self::Protobuf => "application/x-protobuf",
            Self::Json => "application/json",
        }
    }
}

async fn http_export(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    // Also keeps web pages out: a browser may not send these types cross-origin without a
    // preflight, and no preflight is ever answered.
    let Some(encoding) = Encoding::of(&headers) else {
        let hint = "only application/x-protobuf and application/json are supported\n";
        return (StatusCode::UNSUPPORTED_MEDIA_TYPE, hint).into_response();
    };
    let content_type = [(CONTENT_TYPE, encoding.media_type())];
    match encoding {
        Encoding::Protobuf => match ExportTraceServiceRequest::decode(body) {
            Ok(request) => (content_type, shared.accept(request).encode_to_vec()).into_response(),
            Err(error) => (StatusCode::BAD_REQUEST, format!("{error}\n")).into_response(),
        },
        Encoding::Json => match otlp_json::decode_request(&body) {
            Ok(request) => (content_type, otlp_json::encode_response(shared.accept(request))).into_response(),
            Err(error) => {
                let status = serde_json::json!({ "message": error.to_string() });
                (StatusCode::BAD_REQUEST, content_type, status.to_string()).into_response()
            }
        },
    }
}

/// The ports to listen on. Port 0 picks a free one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ports {
    pub grpc: u16,
    pub http: u16,
}

impl Default for Ports {
    /// The ports that OpenTelemetry SDKs send to by default.
    fn default() -> Self {
        Self { grpc: 4317, http: 4318 }
    }
}

impl Ports {
    pub fn from_env() -> anyhow::Result<Self> {
        let default = Self::default();
        let port = |name, default| parse_port(name, std::env::var_os(name), default);
        Ok(Self {
            grpc: port(GRPC_PORT_VARIABLE, default.grpc)?,
            http: port(HTTP_PORT_VARIABLE, default.http)?,
        })
    }
}

fn parse_port(name: &str, value: Option<OsString>, default: u16) -> anyhow::Result<u16> {
    let Some(value) = value else { return Ok(default) };
    let value = value.to_string_lossy();
    value.parse().with_context(|| format!("{name} is \"{value}\", which is not a port number"))
}

/// The addresses the receiver listens on.
#[derive(Clone, Copy, Debug)]
pub struct Endpoints {
    pub grpc: SocketAddr,
    pub http: SocketAddr,
}

/// Binds both ports, then serves on a background thread.
pub fn start(shared: Arc<Shared>, ports: Ports) -> anyhow::Result<Endpoints> {
    let grpc_listener = bind_loopback(ports.grpc)?;
    let http_listener = bind_loopback(ports.http)?;
    let endpoints = Endpoints { grpc: grpc_listener.local_addr()?, http: http_listener.local_addr()? };

    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    std::thread::Builder::new().name("otlp-receiver".into()).spawn(move || {
        runtime.block_on(async {
            let (grpc, http) =
                tokio::join!(serve_grpc(grpc_listener, shared.clone()), serve_http(http_listener, shared));
            if let Err(error) = grpc {
                eprintln!("OTLP/gRPC receiver stopped: {error:#}");
            }
            if let Err(error) = http {
                eprintln!("OTLP/HTTP receiver stopped: {error:#}");
            }
        })
    })?;
    Ok(endpoints)
}

fn bind_loopback(port: u16) -> anyhow::Result<TcpListener> {
    ensure!(!is_answered(port), "Port {port} is used by another program");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .with_context(|| format!("Cannot listen on 127.0.0.1:{port}"))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// Whether a program listens there already. Binding does not always tell: macOS allows it next to a
/// program that listens on all addresses, and the spans would go to either of the two.
fn is_answered(port: u16) -> bool {
    [IpAddr::from(Ipv4Addr::LOCALHOST), IpAddr::from(Ipv6Addr::LOCALHOST)].into_iter().any(|address| {
        TcpStream::connect_timeout(&SocketAddr::new(address, port), Duration::from_millis(200)).is_ok()
    })
}

async fn serve_grpc(listener: TcpListener, shared: Arc<Shared>) -> anyhow::Result<()> {
    let service = TraceServiceServer::new(Grpc(shared))
        .accept_compressed(CompressionEncoding::Gzip)
        .max_decoding_message_size(MAX_REQUEST_BYTES);
    let incoming = TcpIncoming::from(tokio::net::TcpListener::from_std(listener)?);
    tonic::transport::Server::builder().add_service(service).serve_with_incoming(incoming).await?;
    Ok(())
}

async fn serve_http(listener: TcpListener, shared: Arc<Shared>) -> anyhow::Result<()> {
    // The body limit is inside the decompression layer, so it applies to the unpacked size.
    let routes = Router::new()
        .route("/v1/traces", post(http_export))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BYTES))
        .layer(RequestDecompressionLayer::new())
        .with_state(shared);
    axum::serve(tokio::net::TcpListener::from_std(listener)?, routes).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use opentelemetry_proto::tonic::collector::trace::v1::trace_service_client::TraceServiceClient;

    use super::*;
    use crate::store::tests::{batch, span};

    const FREE_PORTS: Ports = Ports { grpc: 0, http: 0 };

    fn request(trace: u8) -> ExportTraceServiceRequest {
        ExportTraceServiceRequest { resource_spans: batch("web", vec![span(trace, 1, 0, 10, 20)]) }
    }

    fn post(address: SocketAddr, content_type: &str, body: &[u8]) -> String {
        let mut stream = std::net::TcpStream::connect(address).unwrap();
        let length = body.len();
        write!(
            stream,
            "POST /v1/traces HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
             Content-Type: {content_type}\r\nContent-Length: {length}\r\n\r\n"
        )
        .unwrap();
        stream.write_all(body).unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        String::from_utf8_lossy(&response).into_owned()
    }

    #[tokio::test]
    async fn receives_spans_over_grpc_with_and_without_gzip() {
        let shared = Shared::new(usize::MAX);
        let Endpoints { grpc, .. } = start(shared.clone(), FREE_PORTS).unwrap();
        assert!(grpc.ip().is_loopback());
        let client = TraceServiceClient::connect(format!("http://{grpc}")).await.unwrap();
        let response = client.clone().export(request(1)).await.unwrap().into_inner();
        assert_eq!(response.partial_success, None);
        client.send_compressed(CompressionEncoding::Gzip).export(request(2)).await.unwrap();
        assert_eq!(shared.store.lock().unwrap().summaries().len(), 2);
        shared.changed.notified().await;
    }

    #[tokio::test]
    async fn reports_rejected_spans_to_the_exporter() {
        let shared = Shared::new(usize::MAX);
        let Endpoints { grpc, .. } = start(shared, FREE_PORTS).unwrap();
        let mut client = TraceServiceClient::connect(format!("http://{grpc}")).await.unwrap();
        let response = client.export(request(0)).await.unwrap().into_inner();
        assert_eq!(response.partial_success.unwrap().rejected_spans, 1);
    }

    #[test]
    fn receives_spans_over_http_and_refuses_other_bodies() {
        let shared = Shared::new(usize::MAX);
        let Endpoints { http, .. } = start(shared.clone(), FREE_PORTS).unwrap();
        let body = request(1).encode_to_vec();
        assert!(post(http, "application/x-protobuf", &body).starts_with("HTTP/1.1 200"));
        assert!(post(http, "text/plain", &body).starts_with("HTTP/1.1 415"));
        assert!(post(http, "application/x-protobuf", b"nonsense").starts_with("HTTP/1.1 400"));
        assert_eq!(shared.store.lock().unwrap().stats().stored_spans, 1);
    }

    #[test]
    fn receives_json_over_http_and_answers_in_json() {
        let shared = Shared::new(usize::MAX);
        let Endpoints { http, .. } = start(shared.clone(), FREE_PORTS).unwrap();
        let body = serde_json::to_vec(&request(1)).unwrap();
        for content_type in ["application/json", "Application/JSON; charset=utf-8"] {
            let response = post(http, content_type, &body);
            assert!(response.starts_with("HTTP/1.1 200"), "{response}");
            assert!(response.contains("content-type: application/json") && response.ends_with("{}"));
        }
        // What a web page can send without a preflight stays out.
        for content_type in ["text/plain; application/json", "application/x-www-form-urlencoded"] {
            assert!(post(http, content_type, &body).starts_with("HTTP/1.1 415"));
        }
        let refused = post(http, "application/json", b"nonsense");
        assert!(refused.starts_with("HTTP/1.1 400") && refused.contains(r#"{"message":"#), "{refused}");
        let rejected = post(http, "application/json", &serde_json::to_vec(&request(0)).unwrap());
        assert!(rejected.contains(r#""rejectedSpans":"1""#), "{rejected}");
        assert_eq!(shared.store.lock().unwrap().summaries().len(), 1);
    }

    #[test]
    fn leaves_preflights_unanswered() {
        let Endpoints { http, .. } = start(Shared::new(1), FREE_PORTS).unwrap();
        let mut stream = TcpStream::connect(http).unwrap();
        stream
            .write_all(
                b"OPTIONS /v1/traces HTTP/1.1\r\nHost: localhost\r\nOrigin: http://example.com\r\n\
                  Access-Control-Request-Method: POST\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 405"), "{response}");
        assert!(!response.to_lowercase().contains("access-control-allow"), "{response}");
    }

    #[test]
    fn reads_ports_from_variables() {
        assert_eq!(parse_port("PORT", None, 4317).unwrap(), 4317);
        assert_eq!(parse_port("PORT", Some("14317".into()), 4317).unwrap(), 14317);
        let error = parse_port("PORT", Some("70000".into()), 4317).unwrap_err();
        assert!(error.to_string().contains("PORT is \"70000\""), "{error}");
    }

    #[test]
    fn notices_a_program_that_listens_on_all_addresses() {
        let other = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
        let port = other.local_addr().unwrap().port();
        assert!(start(Shared::new(1), Ports { grpc: 0, http: port }).is_err());
    }

    #[test]
    fn names_the_port_that_is_taken() {
        let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        let error = start(Shared::new(1), Ports { grpc: port, http: 0 }).unwrap_err();
        assert!(error.to_string().contains(&port.to_string()), "{error}");
    }
}
