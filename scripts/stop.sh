#!/usr/bin/env bash
set -euo pipefail

PID_FILE="${LUCKYPAY_PID_FILE:-/tmp/luckypay-dev.pid}"

if [[ ! -f "$PID_FILE" ]]; then
  echo "LuckyPay is not running: missing $PID_FILE"
  exit 0
fi

pid="$(cat "$PID_FILE" || true)"
if [[ -z "$pid" ]]; then
  rm -f "$PID_FILE"
  echo "LuckyPay is not running: empty pid file"
  exit 0
fi

if kill "$pid" 2>/dev/null; then
  rm -f "$PID_FILE"
  echo "LuckyPay stopped: pid=$pid"
else
  rm -f "$PID_FILE"
  echo "LuckyPay process was already gone: pid=$pid"
fi
