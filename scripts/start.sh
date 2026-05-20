#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PID_FILE="${LUCKYPAY_PID_FILE:-/tmp/luckypay-dev.pid}"
LOG_FILE="${LUCKYPAY_LOG_FILE:-/tmp/luckypay-dev.log}"

cd "$ROOT_DIR"

if [[ -f .env ]]; then
  set -a
  # shellcheck disable=SC1091
  . ./.env
  set +a
fi

"$ROOT_DIR/scripts/build-wasm.sh"
cargo build

if [[ -f "$PID_FILE" ]]; then
  old_pid="$(cat "$PID_FILE" || true)"
  if [[ -n "$old_pid" ]] && kill -0 "$old_pid" 2>/dev/null; then
    echo "LuckyPay is already running: pid=$old_pid"
    exit 0
  fi
fi

setsid ./target/debug/luckypay > "$LOG_FILE" 2>&1 < /dev/null &
echo "$!" > "$PID_FILE"

bind="${LUCKYPAY_BIND:-127.0.0.1:3100}"
port="${bind##*:}"
for _ in $(seq 1 30); do
  if curl -fsS "http://127.0.0.1:${port}/healthz" >/dev/null 2>&1; then
    echo "LuckyPay started: http://127.0.0.1:${port}"
    echo "pid=$(cat "$PID_FILE")"
    echo "log=$LOG_FILE"
    exit 0
  fi
  sleep 0.5
done

echo "LuckyPay failed to start. Last log lines:" >&2
tail -80 "$LOG_FILE" >&2 || true
exit 1
