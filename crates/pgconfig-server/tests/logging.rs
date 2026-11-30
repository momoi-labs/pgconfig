//! Structured logging, W3C Trace Context propagation, and `--log-format` tests.

use std::io::{self, BufRead, BufReader};
use std::net::{Ipv4Addr, TcpListener};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use pgconfig_server::logging::{LogFormat, SERVICE_NAME, make_subscriber, parse_traceparent};
use serde_json::Value;
use tower::ServiceExt;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

#[derive(Clone, Default)]
struct Buffer(Arc<Mutex<Vec<u8>>>);

impl io::Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Buffer {
    fn capture(format: LogFormat) -> (Self, tracing::subscriber::DefaultGuard) {
        let buf = Self::default();
        let writer = buf.clone();
        let subscriber = make_subscriber(format, EnvFilter::new("info"), move || writer.clone());
        (buf, tracing::subscriber::set_default(subscriber))
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }

    fn json_lines(&self) -> Vec<Value> {
        self.text()
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).expect("valid JSON log line"))
            .collect()
    }
}

#[tokio::test(flavor = "current_thread")]
async fn json_request_log_propagates_traceparent_and_omits_query_and_secrets() {
    let (buf, _guard) = Buffer::capture(LogFormat::Json);
    let trace_id = "4bf92f3577b34da6a3ce929d0e0e4736";
    let parent_span = "00f067aa0ba902b7";
    let incoming = format!("00-{trace_id}-{parent_span}-00");

    let request = Request::builder()
        .method(Method::GET)
        .uri("/v1/version?token=super-secret-query")
        .header("traceparent", &incoming)
        .header("authorization", "Bearer super-secret-token")
        .body(Body::empty())
        .unwrap();

    let response = pgconfig_server::app().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let traceparent_hdr = response
        .headers()
        .get("traceparent")
        .expect("traceparent response header")
        .to_str()
        .unwrap()
        .to_string();
    let request_id_hdr = response
        .headers()
        .get("x-request-id")
        .expect("x-request-id response header")
        .to_str()
        .unwrap()
        .to_string();

    let parsed_uuid = Uuid::parse_str(&request_id_hdr).expect("x-request-id is UUID");
    assert_eq!(parsed_uuid.get_version_num(), 4);

    let (echoed_trace_id, echoed_flags) =
        parse_traceparent(&traceparent_hdr).expect("valid echoed traceparent");
    assert_eq!(echoed_trace_id, trace_id);
    assert_eq!(echoed_flags, "00");

    let echoed_span = traceparent_hdr.split('-').nth(2).unwrap();
    assert_ne!(echoed_span, parent_span);

    let body = response.into_body().collect().await.unwrap().to_bytes();

    let raw_log = buf.text();
    assert!(!raw_log.contains("super-secret-query"), "{raw_log}");
    assert!(!raw_log.contains("super-secret-token"), "{raw_log}");

    let lines = buf.json_lines();
    assert_eq!(lines.len(), 1, "expected one completion log: {raw_log}");
    let event = &lines[0];

    assert_eq!(event["level"], "INFO");
    assert_eq!(event["message"], "http request completed");
    assert_eq!(event["service.name"], SERVICE_NAME);
    assert_eq!(event["trace_id"], trace_id);
    assert_eq!(event["span_id"], echoed_span);
    assert_eq!(event["http.request.method"], "GET");
    assert_eq!(event["http.response.status_code"], 200);
    assert_eq!(event["url.path"], "/v1/version");
    assert_eq!(event["http.response.body.size"], body.len() as u64);
    assert!(event["duration_ms"].as_f64().is_some_and(|d| d >= 0.0));
    assert!(event["timestamp"].is_string());
    assert!(event["target"].is_string());
    // Flat event: no nested `fields` or span arrays.
    assert!(event.get("fields").is_none(), "{event}");
    assert!(event.get("span").is_none(), "{event}");
    assert!(event.get("spans").is_none(), "{event}");
}

#[tokio::test(flavor = "current_thread")]
async fn missing_or_invalid_traceparent_generates_fresh_context() {
    for header in [None, Some("01-bad-traceparent")] {
        let (buf, _guard) = Buffer::capture(LogFormat::Json);
        let mut builder = Request::builder().method(Method::GET).uri("/v1/version");
        if let Some(value) = header {
            builder = builder.header("traceparent", value);
        }
        let response = pgconfig_server::app()
            .oneshot(builder.body(Body::empty()).unwrap())
            .await
            .unwrap();

        let traceparent = response
            .headers()
            .get("traceparent")
            .unwrap()
            .to_str()
            .unwrap();
        let (trace_id, flags) = parse_traceparent(traceparent).expect("generated traceparent");
        assert_eq!(flags, "01");
        let span_id = traceparent.split('-').nth(2).unwrap();

        let lines = buf.json_lines();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0]["trace_id"], trace_id);
        assert_eq!(lines[0]["span_id"], span_id);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn status_codes_map_to_expected_log_levels() {
    let (buf, _guard) = Buffer::capture(LogFormat::Json);

    // 4xx -> WARN
    let resp_404 = pgconfig_server::app()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/v1/nope")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_404.status(), StatusCode::NOT_FOUND);

    // 5xx -> ERROR (v1 returns 500 on invalid input)
    let resp_500 = pgconfig_server::app()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/v1/tuning/get-config?os_type=bsd")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_500.status(), StatusCode::INTERNAL_SERVER_ERROR);

    let lines = buf.json_lines();
    assert_eq!(lines.len(), 2);

    assert_eq!(lines[0]["level"], "WARN");
    assert_eq!(lines[0]["http.response.status_code"], 404);
    assert_eq!(lines[0]["url.path"], "/v1/nope");

    assert_eq!(lines[1]["level"], "ERROR");
    assert_eq!(lines[1]["http.response.status_code"], 500);
    assert_eq!(lines[1]["url.path"], "/v1/tuning/get-config");
    assert!(!buf.text().contains("os_type=bsd"));
}

#[tokio::test(flavor = "current_thread")]
async fn head_request_logs_zero_response_body_size() {
    let (buf, _guard) = Buffer::capture(LogFormat::Json);

    let response = pgconfig_server::app()
        .oneshot(
            Request::builder()
                .method(Method::HEAD)
                .uri("/v1/version")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let lines = buf.json_lines();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["http.request.method"], "HEAD");
    assert_eq!(lines[0]["http.response.body.size"], 0);
}

#[tokio::test(flavor = "current_thread")]
async fn pretty_mode_emits_single_line_human_readable_output() {
    let (buf, _guard) = Buffer::capture(LogFormat::Pretty);

    let response = pgconfig_server::app()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/v1/version")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let text = buf.text();
    let non_empty: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    assert_eq!(non_empty.len(), 1, "expected single line: {text}");
    let plain = strip_ansi(non_empty[0]);
    assert!(
        serde_json::from_str::<Value>(&plain).is_err(),
        "pretty output must not be JSON: {plain}"
    );
    assert!(plain.contains("http request completed"), "{plain}");
    assert!(
        plain.contains("service.name=\"pgconfig-server\""),
        "{plain}"
    );
    assert!(plain.contains("http.request.method=GET"), "{plain}");
    assert!(plain.contains("http.response.status_code=200"), "{plain}");
    assert!(plain.contains("url.path=/v1/version"), "{plain}");
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            for next in chars.by_ref() {
                if next == 'm' {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

struct SpawnedServer(Child);

impl Drop for SpawnedServer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_and_read_first_stdout_line(args: &[&str], env: &[(&str, &str)]) -> String {
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pgconfig-server"));
    cmd.args(["--port", &port.to_string()])
        .args(args)
        .env_remove("PGCONFIG_LOG_FORMAT")
        .env_remove("RUST_LOG")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = SpawnedServer(cmd.spawn().expect("spawn pgconfig-server"));
    let stdout = child.0.stdout.take().expect("piped stdout");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while line.is_empty() && Instant::now() < deadline {
        let read = reader.read_line(&mut line).expect("read stdout line");
        assert!(read > 0, "pgconfig-server exited without logging to stdout");
    }
    line.trim_end_matches(['\r', '\n']).to_string()
}

#[test]
fn binary_defaults_to_json_on_stdout() {
    let line = spawn_and_read_first_stdout_line(&[], &[]);
    let parsed: Value = serde_json::from_str(&line)
        .unwrap_or_else(|err| panic!("default output should be JSON ({err}): {line}"));
    assert_eq!(parsed["level"], "INFO");
    assert_eq!(parsed["service.name"], SERVICE_NAME);
    assert_eq!(parsed["log_format"], "json");
    assert_eq!(parsed["message"], "pgconfig-server started");
}

#[test]
fn binary_supports_pretty_via_cli_flag_and_env_var() {
    for (args, env) in [
        (&["--log-format=pretty"][..], &[][..]),
        (&[][..], &[("PGCONFIG_LOG_FORMAT", "pretty")][..]),
    ] {
        let line = strip_ansi(&spawn_and_read_first_stdout_line(args, env));
        assert!(
            serde_json::from_str::<Value>(&line).is_err(),
            "pretty output should not be JSON: {line}"
        );
        assert!(line.contains("pgconfig-server started"), "{line}");
        assert!(line.contains("log_format=\"pretty\""), "{line}");
    }
}
