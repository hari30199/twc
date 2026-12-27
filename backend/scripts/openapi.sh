#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT
cargo run --locked --quiet -p twc-api --example openapi > "$tmp"
cp "$tmp" contracts/openapi/twc.json
