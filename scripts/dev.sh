#!/bin/sh
# Local development. Usage: dev.sh start|api|worker|check|stop
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
PATH="$HOME/.cargo/bin:$PATH"

if [ "${1:-}" = stop ]; then
  "$root/scripts/dev-redis.sh" stop
  exec "$root/scripts/dev-db.sh" stop
fi
case "${1:-}" in start|api|worker|check) ;; *) echo "usage: $0 start|api|worker|check|stop" >&2; exit 2 ;; esac

if [ -f "$root/.env" ]; then set -a; . "$root/.env"; set +a; fi
[ -n "${DATABASE_URL:-}" ] || DATABASE_URL=$("$root/scripts/dev-db.sh" start)
[ -n "${REDIS_URL:-}" ] || REDIS_URL=$("$root/scripts/dev-redis.sh" start)
export DATABASE_URL REDIS_URL TWC_ENV="${TWC_ENV:-development}"
cd "$root/backend"
case "$1" in
  start) echo "PostgreSQL and Redis are ready" ;;
  api) exec cargo run -p twc-api ;;
  worker) exec cargo run -p twc-worker ;;
  check)
    cargo fmt --all --check
    cargo check --workspace
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace ;;
esac
