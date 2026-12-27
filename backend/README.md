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
