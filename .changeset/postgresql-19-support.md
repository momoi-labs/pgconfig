---
"pgconfig-api": minor
---

Add PostgreSQL 19 support across the tuning engine, parameter documentation, REST v1, CLI, and MCP.

For PostgreSQL 19 (and higher float versions in REST v1 and `pgconfigctl`), `io_max_workers` replaces the removed `io_workers` setting, computed with the existing workload/CPU formula floored at PostgreSQL 19's default ceiling of 8 and capped at 32. REST v1 and CLI output for `pg_version=19` and above therefore changes so generated configurations start PostgreSQL 19 cleanly.
