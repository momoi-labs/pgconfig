---
status: accepted
date: 2026-12-08
supersedes: [0003]
superseded_by: null
tags: [documentation, compatibility]
---

# `pg-docs.yml` is append-only for new PostgreSQL major versions

`pg-docs.yml` stays frozen for existing PostgreSQL major versions (`9.1` to `18`),
but each new PostgreSQL major version appends its own key generated from
`parameters/<major>`. This replaces only the consequence in ADR 0003 that stated
`pg-docs.yml` is never regenerated; everything else in ADR 0003 remains in
effect.

> **Append-only:** never edit an accepted ADR. To change a decision, write a
> new ADR and link it to the old one via `supersedes` / `superseded_by`.

## Considered options

- **Leave `pg-docs.yml` without keys for PostgreSQL 19 and later.** Rejected:
  `GET /v1/tuning/get-config?pg_version=19&show_doc=true` would return empty
  parameter documentation for every tuned setting on the newest PostgreSQL
  release.
- **Regenerate all keys in `pg-docs.yml` from `parameters/`.** Rejected:
  existing REST v1 goldens pin `show_doc=true` output for PostgreSQL 9.1 to 18.
- **Keep existing keys frozen and append a generated key per new major.**
  Chosen: existing goldens remain byte-for-byte unchanged, new major versions
  get complete `show_doc=true` output, and no third-party scraper is needed.

## Consequences

- Keys `9.1` through `18` in `pg-docs.yml` are never edited or re-formatted.
- `crates/parameter-docs` generates a new major version's key from
  `parameters/<major>` (copying `recomendations_conf` from the preceding major
  version for shared parameters and leaving it empty for new parameters) and
  tests that the committed key matches the generator output.
- REST v1 `show_doc=true` stays populated for PostgreSQL 19 and future majors.
