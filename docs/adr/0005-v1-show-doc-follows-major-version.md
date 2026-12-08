---
status: accepted
date: 2026-12-08
supersedes: []
superseded_by: null
tags: [architecture, compatibility, documentation]
---

# REST v1 `show_doc` follows the requested major version

When REST v1 is called with `show_doc=true`, parameter documentation from
`pg-docs.yml` is looked up by the real PostgreSQL major version that contains
the requested `pg_version` float (`17.6` -> `17`, `18.7` -> `18`, `19.6` -> `19`,
`9.69` -> `9.6`, `9.2` -> `9.2`) instead of rounding the float with
`format!("{:.0}")` or `format!("{:.1}")`. Floats that do not fall inside any
supported major version (`8.4`, `9`, `9.08`, `20`, `100`, `0`) now return empty
manual entries (previously, floats just below a supported major such as `9.08`
rounded up to `9.1` and received that release's manual). This is a deliberate,
narrow exception to ADR 0001
(`0001-rust-engine-with-v1-frozen-by-goldens.md`), which it refines rather than
supersedes: rounding attached a different release's manual text (or dropped
documentation altogether for `18.6` and `19.6`), which was never a useful
contract.

> **Append-only:** never edit an accepted ADR. To change a decision, write a
> new ADR and link it to the old one via `supersedes` / `superseded_by`.

## Considered options

- **Keep float rounding in `show_doc=true`.** Rejected: fractional releases
  such as `17.6` returned PostgreSQL 18 manual text, while `18.6`/`18.7` and
  `19.5`/`19.6` lost manual documentation altogether.
- **Special-case only PostgreSQL 18 and 19.** Rejected: leaves `13.5` reading
  PostgreSQL 14 docs, `17.6` reading PostgreSQL 18 docs, and `9.69` reading
  nothing, while accumulating one-off release checks.
- **Map every v1 float to its real supported major version for `show_doc`.**
  Chosen: every fractional release receives the manual of its own major
  version, unsupported floats return empty manual entries, and the lookup is
  driven directly by the supported `PgMajor` intervals on the v1 float scale.

## Consequences

- ADR 0001 stays in effect for everything else in REST v1 and `pgconfigctl`:
  float version parsing, computed values, `format_version`, StackGres
  `postgresVersion`, error texts, status codes, headers, and all responses
  without `show_doc=true` remain frozen by the goldens.
- Only `show_doc=true` golden records whose float previously rounded into a
  different release (or out of range) change in `tests/golden/rest/docs.jsonl`.
- Adding a future PostgreSQL major version to `PgMajor` automatically covers
  its fractional versions in `show_doc=true` without another special case.
