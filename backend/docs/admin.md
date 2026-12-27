# Phase 1 staff access

Staff accounts have independent UUIDs and a separate bearer token. Consumer sessions and development OTP codes never confer staff access. The API accepts staff tokens in the Authorization header only. Do not put tokens in URLs or collection defaults.

## Local operator setup

Use an isolated single-user development machine. The repository's development PostgreSQL script uses local trust authentication, so any local process with database access is effectively a database administrator. Never expose it to other users or the network. Use the normal API startup to apply migrations first.

From the repository root, run `./scripts/dev.sh api`. In another terminal run the following for the default local PostgreSQL instance.

```sh
cd backend
export TWC_ENV=development
export DATABASE_URL=postgres://twc@127.0.0.1:5433/twc
mkdir -p -m 700 "$HOME/.twc"
cargo run -p twc-api --example staff -- bootstrap "Local operator" "$HOME/.twc/first.token"
```

Bootstrap succeeds only for an empty staff table. Save the printed staff UUID. The tool requires a numeric loopback database host, a loopback server and an explicit development environment. It writes a random 256-bit bearer credential to a new mode-0600 file and stores only its hash. A failed database operation can leave an unused file. Always use a new private path. Credentials expire after eight hours.

To provision an enabled account created through HTTP, or replace a lost or expired token, use the UUID from staff creation or bootstrap.

```sh
cargo run -p twc-api --example staff -- rotate "$STAFF_UUID" "$HOME/.twc/replacement.token"
```

Rotation invalidates the previous token. Disabling staff removes credentials. Re-enabling restores existing unexpired assignments and requires a newly issued token. Operator actions are recorded with a null actor and a staff target. The tool is for local development only. Production identity-provider integration and secure staff enrollment are outside this phase.

## Policy

- Every enabled, authenticated staff member may inspect their own access. Reading another staff member or listing staff requires `staff.read`. Permission and role catalogs require `roles.read`. Administrative event metadata requires `audit.read`.
- Only the built-in Super Admin with the corresponding reserved permission can mutate staff, roles or assignments. Admin holds non-reserved permissions. Auditor has the three read permissions. The other ten specialist roles each hold a scoped permission for their area. Those codes do not implement or expose other product modules.
- Create custom roles with a unique name and a list of non-reserved codes. PATCH replaces only supplied fields, including the entire permission set if supplied. Clones copy enabled status and permissions, never memberships. Super Admin is immutable, permanent and cannot be cloned. Other system roles allow enable or disable only.
- PUT an assignment with `{}` for permanent membership or an RFC 3339 `expires_at` in the future. Repeating PUT replaces expiry. DELETE removes just that assignment. Permissions are the union of enabled, unexpired roles. The staff permissions endpoint returns all assignments, including expired ones, alongside the effective permission set.
- PostgreSQL resolves access on every request. Administrative writes share a transaction lock and recheck authorization after waiting. Removing or disabling the last Super Admin returns 409. Provision a second enabled Super Admin with a live token before handing over. If all tokens expire the trusted local operator can rotate one.
- All mutations return the target UUID in `id`. Staff and role lists accept `after` with the last UUID. Audit accepts `before` with the last event ID. Pages contain up to 100 entries. Audit metadata excludes private payloads and credentials.

See the [OpenAPI document](../../contracts/openapi/twc.json) for schemas. The local Postman Admin folder runs one operation at a time. Use private local environment values for `staff_token`, `admin_operation` (the OpenAPI operation ID), `staff_id` and `role_id`. Leave `admin_operation` unset during ordinary collection runs. Use a disposable development database for write tests.
