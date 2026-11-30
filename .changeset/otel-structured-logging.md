---
"pgconfig-api": minor
---

`pgconfig-server` now emits flat OpenTelemetry-aligned JSON logs to stdout by
default, with `--log-format=pretty` (or `PGCONFIG_LOG_FORMAT=pretty`) for
single-line compact terminal output.

- HTTP requests propagate W3C `traceparent` version `00` and echo `traceparent`
  and `x-request-id` (UUID v4) on responses.
- Each request emits one structured completion log carrying `service.name`,
  `trace_id`, `span_id`, `http.request.method`, `http.response.status_code`,
  `url.path` (without query strings), `duration_ms`, and
  `http.response.body.size`.
