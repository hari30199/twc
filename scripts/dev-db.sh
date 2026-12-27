#!/bin/sh
# Project-local Postgres on 127.0.0.1:5433, stored in .dev/pg. Usage: dev-db.sh start|stop
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
pg="$root/.dev/pg"
case "${1:-start}" in
  start)
    if [ ! -d "$pg" ]; then
      mkdir -p "$root/.dev"
      initdb -D "$pg" -U twc --auth=trust -E UTF8 >/dev/null
    fi
    pg_ctl -D "$pg" status >/dev/null 2>&1 || pg_ctl -D "$pg" -w -l "$root/.dev/pg.log" \
      -o "-p 5433 -c listen_addresses=127.0.0.1 -c unix_socket_directories='' -c synchronous_commit=off" start >/dev/null
    psql -h 127.0.0.1 -p 5433 -U twc -d postgres -tAc "select 1 from pg_database where datname='twc'" | grep -q 1 \
      || createdb -h 127.0.0.1 -p 5433 -U twc twc
    echo "postgres://twc@127.0.0.1:5433/twc" ;;
  stop) pg_ctl -D "$pg" -w stop ;;
  *) echo "usage: $0 start|stop" >&2; exit 2 ;;
esac
