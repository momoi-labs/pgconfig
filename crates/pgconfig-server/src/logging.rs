//! Structured OpenTelemetry-aligned logging and W3C Trace Context propagation.

use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Instant;

use axum::body::{Body, Bytes};
use axum::extract::Request;
use axum::http::Method;
use axum::http::header::{HeaderName, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;
use clap::ValueEnum;
use http_body::{Body as HttpBody, Frame, SizeHint};
use tracing::Subscriber;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;
use uuid::Uuid;

/// Logical service name emitted in `service.name`.
pub const SERVICE_NAME: &str = "pgconfig-server";

const TRACEPARENT: HeaderName = HeaderName::from_static("traceparent");
const X_REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

/// Output format for server logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LogFormat {
    /// Flat single-line NDJSON objects (default).
    Json,
    /// Single-line compact human-readable terminal output.
    Pretty,
}

impl LogFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Pretty => "pretty",
        }
    }
}

/// Builds a tracing subscriber writing to the provided sink with the given
/// format and filter. Kept separate from [`init_logging`] so tests can capture
/// log output without mutating global state.
pub fn make_subscriber<W>(
    format: LogFormat,
    filter: EnvFilter,
    writer: W,
) -> Box<dyn Subscriber + Send + Sync>
where
    W: for<'writer> MakeWriter<'writer> + Send + Sync + 'static,
{
    match format {
        LogFormat::Json => Box::new(
            tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_writer(writer)
                .json()
                .flatten_event(true)
                .with_current_span(false)
                .with_span_list(false)
                .finish(),
        ),
        LogFormat::Pretty => Box::new(
            tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_writer(writer)
                .finish(),
        ),
    }
}

/// Installs the global tracing subscriber writing to `stdout`, honoring
/// `RUST_LOG` with a default fallback of `info`.
pub fn init_logging(format: LogFormat) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let subscriber = make_subscriber(format, filter, std::io::stdout);
    let _ = tracing::subscriber::set_global_default(subscriber);
}

/// Parsed or freshly generated W3C Trace Context (`traceparent` version `00`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceContext {
    pub trace_id: String,
    pub span_id: String,
    pub trace_flags: String,
}

impl TraceContext {
    /// Propagates a valid incoming `traceparent` header with a fresh 64-bit
    /// `span_id`, or starts a fresh trace with `trace_flags = "01"`.
    pub fn from_header(raw: Option<&str>) -> Self {
        let span_id = generate_span_id();
        if let Some((trace_id, trace_flags)) = raw.and_then(parse_traceparent) {
            return Self {
                trace_id: trace_id.to_string(),
                span_id,
                trace_flags: trace_flags.to_string(),
            };
        }
        Self {
            trace_id: generate_trace_id(),
            span_id,
            trace_flags: "01".to_string(),
        }
    }

    /// Formats the W3C `traceparent` header value for outbound responses.
    pub fn traceparent_header(&self) -> String {
        format!("00-{}-{}-{}", self.trace_id, self.span_id, self.trace_flags)
    }
}

/// Strictly validates a W3C `traceparent` version `00` header value, returning
/// `(trace_id, trace_flags)` when valid.
pub fn parse_traceparent(raw: &str) -> Option<(&str, &str)> {
    let trimmed = raw.trim();
    let mut parts = trimmed.split('-');
    let version = parts.next()?;
    let trace_id = parts.next()?;
    let parent_id = parts.next()?;
    let flags = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if version != "00" {
        return None;
    }
    if trace_id.len() != 32 || !is_lower_hex(trace_id) || is_all_zeros(trace_id) {
        return None;
    }
    if parent_id.len() != 16 || !is_lower_hex(parent_id) || is_all_zeros(parent_id) {
        return None;
    }
    if flags.len() != 2 || !is_lower_hex(flags) {
        return None;
    }
    Some((trace_id, flags))
}

fn is_lower_hex(s: &str) -> bool {
    s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_all_zeros(s: &str) -> bool {
    s.bytes().all(|b| b == b'0')
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn generate_trace_id() -> String {
    loop {
        let bytes = *Uuid::new_v4().as_bytes();
        if bytes.iter().any(|&b| b != 0) {
            return encode_hex(&bytes);
        }
    }
}

fn generate_span_id() -> String {
    loop {
        let bytes = *Uuid::new_v4().as_bytes();
        let span = &bytes[..8];
        if span.iter().any(|&b| b != 0) {
            return encode_hex(span);
        }
    }
}

/// Axum middleware that propagates W3C `traceparent`, echoes `traceparent` and
/// `x-request-id` on responses, and emits one flat OTel-aligned completion log
/// per HTTP request.
pub(crate) async fn http_trace_middleware(mut request: Request, next: Next) -> Response {
    let started = Instant::now();
    let trace_ctx = TraceContext::from_header(
        request
            .headers()
            .get(&TRACEPARENT)
            .and_then(|value| value.to_str().ok()),
    );
    let request_id = Uuid::new_v4().to_string();
    let method = request.method().clone();
    // Never log raw query strings; log only the path component.
    let path = request.uri().path().to_string();

    request.extensions_mut().insert(trace_ctx.clone());

    let mut response = next.run(request).await;
    let status = response.status().as_u16();

    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(&trace_ctx.traceparent_header()) {
        headers.insert(TRACEPARENT, value);
    }
    if let Ok(value) = HeaderValue::from_str(&request_id) {
        headers.insert(X_REQUEST_ID, value);
    }

    let record = RequestLogRecord {
        started,
        trace_id: trace_ctx.trace_id,
        span_id: trace_ctx.span_id,
        method: method.as_str().to_string(),
        status,
        path,
    };

    if method == Method::HEAD {
        record.emit(0);
        return response;
    }

    if let Some(exact_size) = response.body().size_hint().exact() {
        record.emit(exact_size);
        return response;
    }

    let (parts, body) = response.into_parts();
    let wrapped = Body::new(LoggedBody {
        inner: body,
        record: Some(record),
        bytes_sent: 0,
    });
    Response::from_parts(parts, wrapped)
}

struct RequestLogRecord {
    started: Instant,
    trace_id: String,
    span_id: String,
    method: String,
    status: u16,
    path: String,
}

impl RequestLogRecord {
    fn emit(&self, body_size: u64) {
        let duration_ms = ((self.started.elapsed().as_secs_f64() * 1_000_000.0).round()) / 1000.0;
        macro_rules! emit_http_event {
            ($macro:ident) => {
                tracing::$macro!(
                    "service.name" = SERVICE_NAME,
                    trace_id = %self.trace_id,
                    span_id = %self.span_id,
                    "http.request.method" = %self.method,
                    "http.response.status_code" = self.status,
                    "url.path" = %self.path,
                    duration_ms = duration_ms,
                    "http.response.body.size" = body_size,
                    "http request completed"
                );
            };
        }
        if self.status >= 500 {
            emit_http_event!(error);
        } else if self.status >= 400 {
            emit_http_event!(warn);
        } else {
            emit_http_event!(info);
        }
    }
}

/// Defers completion logging for streaming bodies until the stream finishes or
/// is dropped so `duration_ms` and `http.response.body.size` reflect the full
/// transfer.
struct LoggedBody {
    inner: Body,
    record: Option<RequestLogRecord>,
    bytes_sent: u64,
}

impl HttpBody for LoggedBody {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let poll = Pin::new(&mut self.inner).poll_frame(cx);
        match &poll {
            Poll::Ready(Some(Ok(frame))) => {
                if let Some(data) = frame.data_ref() {
                    self.bytes_sent = self.bytes_sent.saturating_add(data.len() as u64);
                }
            }
            Poll::Ready(Some(Err(_))) | Poll::Ready(None) => {
                if let Some(record) = self.record.take() {
                    record.emit(self.bytes_sent);
                }
            }
            Poll::Pending => {}
        }
        poll
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

impl Drop for LoggedBody {
    fn drop(&mut self) {
        if let Some(record) = self.record.take() {
            record.emit(self.bytes_sent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_traceparent_accepts_valid_v00_header() {
        let parsed = parse_traceparent("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01");
        assert_eq!(parsed, Some(("4bf92f3577b34da6a3ce929d0e0e4736", "01")));

        let trimmed =
            parse_traceparent("  00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-00  ");
        assert_eq!(trimmed, Some(("4bf92f3577b34da6a3ce929d0e0e4736", "00")));
    }

    #[test]
    fn parse_traceparent_rejects_invalid_headers() {
        for invalid in [
            "",
            "01-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
            "00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00F067AA0BA902B7-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-0A",
            "00-00000000000000000000000000000000-00f067aa0ba902b7-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01",
            "00-4bf92f3577b34da6a3ce929d0e0e473-00f067aa0ba902b7-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-1",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01-extra",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7",
            "not-a-traceparent",
        ] {
            assert_eq!(
                parse_traceparent(invalid),
                None,
                "should reject {invalid:?}"
            );
        }
    }

    #[test]
    fn trace_context_propagates_trace_id_and_flags_with_fresh_span_id() {
        let parent_span = "00f067aa0ba902b7";
        let raw = format!("00-4bf92f3577b34da6a3ce929d0e0e4736-{parent_span}-00");
        let ctx = TraceContext::from_header(Some(&raw));

        assert_eq!(ctx.trace_id, "4bf92f3577b34da6a3ce929d0e0e4736");
        assert_eq!(ctx.trace_flags, "00");
        assert_eq!(ctx.span_id.len(), 16);
        assert!(is_lower_hex(&ctx.span_id));
        assert!(!is_all_zeros(&ctx.span_id));
        assert_ne!(ctx.span_id, parent_span);
        assert_eq!(
            ctx.traceparent_header(),
            format!("00-4bf92f3577b34da6a3ce929d0e0e4736-{}-00", ctx.span_id)
        );
    }

    #[test]
    fn trace_context_generates_fresh_ids_when_missing_or_invalid() {
        for header in [None, Some("invalid")] {
            let ctx = TraceContext::from_header(header);
            assert_eq!(ctx.trace_id.len(), 32);
            assert!(is_lower_hex(&ctx.trace_id));
            assert!(!is_all_zeros(&ctx.trace_id));
            assert_eq!(ctx.span_id.len(), 16);
            assert!(is_lower_hex(&ctx.span_id));
            assert!(!is_all_zeros(&ctx.span_id));
            assert_eq!(ctx.trace_flags, "01");
            assert!(parse_traceparent(&ctx.traceparent_header()).is_some());
        }
    }
}
