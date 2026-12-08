---
"pgconfig-api": minor
---

Change the default PostgreSQL version from 18 to 19 in REST v1 (`pg_version`), OpenAPI, and `pgconfigctl` (`--version`).

**Important for PostgreSQL 18 users:** Callers that omit `pg_version` or `--version` now receive PostgreSQL 19 settings (`io_max_workers` instead of `io_workers`, and `log_autoanalyze_min_duration` when pgBadger logging is enabled), which PostgreSQL 18 rejects on startup. Pass `pg_version=18` (REST v1) or `--version 18` (`pgconfigctl`) explicitly to keep PostgreSQL 18 output.
