---
"pgconfig-api": minor
---

Add PostgreSQL 19 support across the tuning engine, parameter documentation, REST v1, CLI, and MCP.

For PostgreSQL 19 (and higher float versions in REST v1 and `pgconfigctl`), `io_max_workers` replaces the removed `io_workers` setting, computed with the existing workload/CPU formula floored at PostgreSQL 19's default ceiling of 8 and capped at 32. When pgBadger logging is enabled on PostgreSQL 19 and later, `log_autoanalyze_min_duration = 0` is also included because `log_autovacuum_min_duration` no longer covers autoanalyze. REST v1 and CLI output for `pg_version=19` and above therefore changes so generated configurations start PostgreSQL 19 cleanly.
