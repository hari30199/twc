# Backend layout and conventions

| Crate in `backend/crates` | Purpose |
| --- | --- |
| `config` | Environment settings, logging, shutdown signal |
| `domain` | Business rules with no I/O |
| `data` | PostgreSQL queries, migrations, job queue, feature flags, audit log, Redis |
| `api` | HTTP server |
| `worker` | Runs background jobs |

## Adding a feature

Use the same module name in each crate, for example `trips`:

1. `domain/src/trips.rs`: rules and status changes, with unit tests
2. `data/migrations/NNNN_trips.sql` and `data/src/trips.rs`: tables and queries
3. `api/src/routes/trips.rs`: handlers and a `router()`, added in `routes/mod.rs`
4. `api/tests/trips.rs`: tests through the HTTP API

When a module grows too large, turn it into a folder with the same name. Dependencies go one
way: `api` and `worker` use `data`, and `data` uses `domain`.

## Conventions

- **Migrations** are in `backend/crates/data/migrations`. The API and worker apply them at
  startup. Add a new numbered file; never edit one that has been applied.
- **Background work:** call `jobs::enqueue` in the same transaction as the change that needs
  it, then handle the new kind in `backend/crates/worker/src/handlers`. A job can
  run more than once, so handlers must be safe to repeat.
- **Feature flags:** `feature_flags::is_enabled` is false until a row in `feature_flags` turns
  it on, for one region or for `*`.
- **Audit log:** `audit::record`. Entries cannot be updated or deleted.
- **Rate limits:** `AppState.cache.allow`. It lets requests through if Redis is down.
- Every response has an `x-request-id` header that matches the API logs.
