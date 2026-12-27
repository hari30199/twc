# TWC backend: setup

Run these commands from the project root.

Needs Rust (rustup), PostgreSQL 14 or later and Redis. On macOS:
`brew install postgresql@14 redis`.

```sh
./scripts/dev.sh start    # local PostgreSQL (port 5433) and Redis (port 6380), data in .dev/
./scripts/dev.sh check    # format check, lint and all tests
./scripts/dev.sh api      # http://127.0.0.1:8080
./scripts/dev.sh worker   # background jobs, in a second terminal
./scripts/dev.sh stop     # stop PostgreSQL and Redis
```

`api`, `worker` and `check` start the databases themselves if needed. To change settings,
copy `.env.example` to `.env`.

| Variable | Meaning |
| --- | --- |
| `DATABASE_URL` | PostgreSQL connection (required) |
| `REDIS_URL` | Redis connection. Required in production |
| `TWC_ENV` | `development` or `production`. Unset means production, which disables all mocks |
| `TWC_OTP_SECRET` | At least 32 characters. Required in production, API only |
| `TWC_ADDR` | Listen address, default `127.0.0.1:8080` |
| `TWC_DB_MAX_CONNECTIONS` | Pool size per process, default 10 |
| `TWC_WORKER_CONCURRENCY` | Jobs run at once, default 4 |
| `RUST_LOG` | Log level. Production logs are JSON |

## More documentation

- [API endpoints and Postman](../docs/API.md)
- [Backend layout and conventions](../docs/DEVELOPMENT.md)

## Workspace

See [account flow](docs/architecture.md) and [engineering rules](AGENTS.md).
The shared contracts directory links to the repository-level contracts. The CI workflow runs from the repository root. The existing worker handles cleanup.

With no development OTP secret the API generates a key at startup. Restarting invalidates outstanding codes. Configure the same secret for multiple API instances. Production OTP requests return 503 until delivery is implemented.

From this directory, with Cargo on PATH, run the following as needed.

```sh
./scripts/openapi.sh
cargo bench -p twc-domain --bench accounts
BASE_URL=http://127.0.0.1:8080 k6 run benchmarks/health.js
```

For local containers copy this directory's .env.example to .env, fill POSTGRES_PASSWORD with a URL-safe random value and run `docker compose up --build`. Compose uses its own database volume and enables development mocks. The root dev script reads the separate repository-root .env.

SQLx integration tests need a local PostgreSQL role with database creation rights and a disposable Redis instance. The contract test compares the generated document with the committed JSON. The OTP plan test disables sequential scans only within its test transaction to check index eligibility. Measure real workloads separately.

## Staff administration

See [local bootstrap, token rotation and RBAC policy](docs/admin.md). The operator tool requires an already migrated local development database.
