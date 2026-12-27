#!/bin/sh
# Project-local Redis on 127.0.0.1:6380, kept in memory only. Usage: dev-redis.sh start|stop
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/.dev/redis"
cli() { redis-cli -h 127.0.0.1 -p 6380 "$@"; }
# Only ever touch the server that runs from this project's folder.
ours() { [ "$(cli config get dir 2>/dev/null | tail -1)" = "$dir" ]; }
case "${1:-start}" in
  start)
    mkdir -p "$dir"
    if ! ours; then
      redis-server --bind 127.0.0.1 --port 6380 --dir "$dir" --save '' --appendonly no \
        --daemonize yes --logfile "$dir/redis.log" >/dev/null
      n=0
      until ours; do
        n=$((n + 1))
        [ "$n" -lt 50 ] || { echo "Redis did not start, see $dir/redis.log" >&2; exit 1; }
        sleep 0.1
      done
    fi
    echo "redis://127.0.0.1:6380" ;;
  stop) if ours; then cli shutdown nosave; else echo "not running"; fi ;;
  *) echo "usage: $0 start|stop" >&2; exit 2 ;;
esac
