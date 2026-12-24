//! OTLP trace receiver: gRPC, and HTTP with protobuf bodies. Listens on loopback only.

use std::{
    net::{Ipv4Addr, SocketAddr, TcpListener},
    sync::{Arc, Mutex},
};

use anyhow::Context as _;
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

use crate::store::Store;

pub const GRPC_PORT: u16 = 4317;
pub const HTTP_PORT: u16 = 4318;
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

async fn http_export(State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes) -> Response {
    // Also keeps web pages out: a browser may not send this type cross-origin without a
    // preflight, and no preflight is ever answered.
    if headers.get(CONTENT_TYPE).is_none_or(|content_type| content_type != "application/x-protobuf") {
        let hint =
            "only application/x-protobuf is supported; set OTEL_EXPORTER_OTLP_PROTOCOL=http/protobuf\n";
        return (StatusCode::UNSUPPORTED_MEDIA_TYPE, hint).into_response();
    }
    match ExportTraceServiceRequest::decode(body) {
        Ok(request) => {
            let response = shared.accept(request).encode_to_vec();
            ([(CONTENT_TYPE, "application/x-protobuf")], response).into_response()
        }
        Err(error) => (StatusCode::BAD_REQUEST, format!("{error}\n")).into_response(),
    }
}

/// The addresses the receiver listens on.
#[derive(Clone, Copy, Debug)]
pub struct Endpoints {
    pub grpc: SocketAddr,
    pub http: SocketAddr,
}

/// Binds both ports, then serves on a background thread. Port 0 picks a free one.
pub fn start(shared: Arc<Shared>, grpc_port: u16, http_port: u16) -> anyhow::Result<Endpoints> {
    let grpc_listener = bind_loopback(grpc_port)?;
    let http_listener = bind_loopback(http_port)?;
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
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .with_context(|| format!("Cannot listen on 127.0.0.1:{port}"))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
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
        let Endpoints { grpc, .. } = start(shared.clone(), 0, 0).unwrap();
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
        let Endpoints { grpc, .. } = start(shared, 0, 0).unwrap();
        let mut client = TraceServiceClient::connect(format!("http://{grpc}")).await.unwrap();
        let response = client.export(request(0)).await.unwrap().into_inner();
        assert_eq!(response.partial_success.unwrap().rejected_spans, 1);
    }

    #[test]
    fn receives_spans_over_http_and_refuses_other_bodies() {
        let shared = Shared::new(usize::MAX);
        let Endpoints { http, .. } = start(shared.clone(), 0, 0).unwrap();
        let body = request(1).encode_to_vec();
        assert!(post(http, "application/x-protobuf", &body).starts_with("HTTP/1.1 200"));
        assert!(post(http, "text/plain", &body).starts_with("HTTP/1.1 415"));
        assert!(post(http, "application/x-protobuf", b"nonsense").starts_with("HTTP/1.1 400"));
        assert_eq!(shared.store.lock().unwrap().stats().stored_spans, 1);
    }

    #[test]
    fn names_the_port_that_is_taken() {
        let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        let error = start(Shared::new(1), port, 0).unwrap_err();
        assert!(error.to_string().contains(&port.to_string()), "{error}");
    }
}
