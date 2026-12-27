# Backend layout and conventions

| Crate in `backend/crates` | Purpose |
| --- | --- |
| `common` | Environment settings, logging, shutdown signal |
| `application` | Account workflows and authorization through domain interfaces |
| `domain` | Business rules with no I/O |
| `infrastructure` | PostgreSQL queries, migrations, job queue, feature flags, audit log, Redis |
| `api` | HTTP server |
| `worker` | Runs background jobs |

## Adding a feature

Start with a single feature file in each layer that needs changes. Keep rules and entities in domain, workflows in application and SQL in infrastructure. Implement repository methods directly on the adapter. Add an interface only when it serves a concrete purpose, such as keeping SQLx out of application code.

The API wires application workflows to infrastructure adapters. Both depend on domain. The worker uses infrastructure and common. Split files when the complexity of the feature warrants it.

## API routes and versions

Keep related handlers, request and response types and router definitions together.

| File under `api/src/routes` | Responsibility |
| --- | --- |
| `mod.rs` | Health check, feature router merging and OpenAPI registration |
| `auth.rs` | OTP request, verification and logout under `/v1/auth` |
| `users.rs` | GET and PATCH for `/v1/me` |
| `identity.rs` | Development-only `/v1/identity/mock` |

Keep bearer extraction in `api/src/auth.rs`. Define full path constants in `api/src/endpoints/<feature>.rs` using the shared `v1!` prefix helper. Use each constant in both Axum and Utoipa. Merge routers at the root so each URL has exactly one prefix. Preserve existing clients and explicit OpenAPI tags when reorganizing code. For contract changes update `docs/API.md`, tests, the generated specification and the Postman collection.

## Conventions

- **Migrations** are in `backend/migrations`. The API and worker apply them at
  startup. Add a new numbered file; never edit one that has been applied.
- **Background work:** call `jobs::enqueue` in the same transaction as the change that needs
  it, then handle the new kind in `backend/crates/worker/src/handlers.rs`. A job can
  run more than once, so handlers must be safe to repeat.
- **Feature flags:** `feature_flags::is_enabled` is false until a row in `feature_flags` turns
  it on, for one region or for `*`.
- **Audit log:** `audit::record`. Entries cannot be updated or deleted.
- **Rate limits:** `AppState.cache.allow`. It lets requests through if Redis is down.
- Every response has an `x-request-id` header that matches the API logs.
