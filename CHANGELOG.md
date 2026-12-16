# pgconfig-api

## 4.2.1

### Patch Changes

- a55b340: Update the web app to Kiso 1.20. Links, the highlighted profile column, the
  active navigation marker and switches use the refined accent colors. The web app
  keeps its fonts, which Kiso no longer loads for it.

## 4.2.0

### Minor Changes

- 185fc19: Change the default PostgreSQL version from 18 to 19 in REST v1 (`pg_version`), OpenAPI, and `pgconfigctl` (`--version`).
  
  **Important for PostgreSQL 18 users:** Callers that omit `pg_version` or `--version` now receive PostgreSQL 19 settings (`io_max_workers` instead of `io_workers`, and `log_autoanalyze_min_duration` when pgBadger logging is enabled), which PostgreSQL 18 rejects on startup. Pass `pg_version=18` (REST v1) or `--version 18` (`pgconfigctl`) explicitly to keep PostgreSQL 18 output.
- aa31b5e: `pgconfig-server` now emits flat OpenTelemetry-aligned JSON logs to stdout by
  default, with `--log-format=pretty` (or `PGCONFIG_LOG_FORMAT=pretty`) for
  single-line compact terminal output.
  
  - HTTP requests propagate W3C `traceparent` version `00` and echo `traceparent`
    and `x-request-id` (UUID v4) on responses.
  - Each request emits one structured completion log carrying `service.name`,
    `trace_id`, `span_id`, `http.request.method`, `http.response.status_code`,
    `url.path` (without query strings), `duration_ms`, and
    `http.response.body.size`.
- e2dbff7: Add PostgreSQL 19 support across the tuning engine, parameter documentation, REST v1, CLI, and MCP.
  
  For PostgreSQL 19 (and higher float versions in REST v1 and `pgconfigctl`), `io_max_workers` replaces the removed `io_workers` setting, computed with the existing workload/CPU formula floored at PostgreSQL 19's default ceiling of 8 and capped at 32. When pgBadger logging is enabled on PostgreSQL 19 and later, `log_autoanalyze_min_duration = 0` is also included because `log_autovacuum_min_duration` no longer covers autoanalyze. REST v1 and CLI output for `pg_version=19` and above therefore changes so generated configurations start PostgreSQL 19 cleanly.

### Patch Changes

- 38fa08e: REST v1 `show_doc` now returns the documentation of the requested major version for fractional versions such as `17.6` (before: the rounded release's, or none).

## 4.1.0

### Minor Changes

- c060b77: pgconfig now ships the PostgreSQL manual's entry for every parameter of every
  supported version, from 9.1 to 18, with its type, context, unit, default,
  limits, and accepted values.
  
  - MCP has two new tools: `list_postgres_parameters` finds parameters by version,
    category, or text, and `describe_postgres_parameter` returns one parameter's
    entry. See `docs/mcp.md`.
  - The server answers `GET /parameters/<version>/<name>.md` with the entry as
    Markdown.
  - The web app shows the manual's text for each parameter of the comparison.

### Patch Changes

- 4579819: Update the web app to Kiso 1.16. The header grows to fit its controls, the
  sidebar icons keep their place when the sidebar collapses, and below 1024px the
  navigation opens from a menu button.

## 4.0.0

### Major Changes

- b13680e: pgconfig is rewritten in Rust, and one binary now serves the API, the web app,
  and the documentation.
  
  REST v1 and `pgconfigctl` keep their behavior. The routes, parameters,
  defaults, error texts, flags, formats, and output are the same, checked against
  6,121 responses recorded from the last Go release. The deb, rpm, and archive
  names are unchanged.
  
  New:
  
  - An MCP endpoint at `/mcp` with one tool,
    `recommend_postgres_configuration`. Each recommendation comes with the
    reason for its value, the defaults assumed, and warnings. See `docs/mcp.md`.
  - The web app and the guide are part of the server: the profile comparison at
    `/`, the guide at `/guide`.
  
  Breaking:
  
  - The server binary is `pgconfig-server`, and was `api`. The deb and rpm
    packages install it as `/usr/bin/pgconfig-server`.
  - `--rules-file` and `--docs-file` are gone. The rules and the parameter
    documentation are built into the binaries.
  - The Docker images moved to `ghcr.io/momoi-labs/pgconfig` and
    `ghcr.io/momoi-labs/pgconfigctl`. `pgconfig/api` and `pgconfig/pgconfigctl`,
    on Docker Hub and on `ghcr.io/pgconfig`, stop at 3.6.1.
  - `/docs` serves an OpenAPI 3.1 document at `/docs/openapi.json`. It was
    Swagger 2.0 at `/docs/doc.json`.
  - The Go module `github.com/pgconfig/api` no longer exists.
  
  On macOS, `pgconfigctl` reads total memory from the kernel, so the default
  `--ram` is slightly larger than before. Linux is unchanged.
