#!/usr/bin/env bash
# Spike 1: Hermes apps/desktop Vite + Poseidon Tauri shell
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
HERMES_DESKTOP="${HERMES_DESKTOP:-$HOME/.hermes/hermes-agent/apps/desktop}"

echo "Poseidon root: $ROOT"
echo "Hermes desktop: $HERMES_DESKTOP"

if [[ ! -d "$HERMES_DESKTOP" ]]; then
  echo "Hermes desktop not found at $HERMES_DESKTOP"
  echo "Set HERMES_DESKTOP=/path/to/apps/desktop"
  exit 1
fi

export POSEIDON_ROOT="$ROOT"
export POSEIDON_HERMES_UI=1

# Linux WebKitGTK stability (WebKitWebProcess crashes)
export WEBKIT_DISABLE_COMPOSITING_MODE="${WEBKIT_DISABLE_COMPOSITING_MODE:-1}"
export WEBKIT_DISABLE_DMABUF_RENDERER="${WEBKIT_DISABLE_DMABUF_RENDERER:-1}"
export LIBGL_ALWAYS_SOFTWARE="${LIBGL_ALWAYS_SOFTWARE:-0}"

# Start Vite renderer if not already up
if ! curl -sf -o /dev/null http://127.0.0.1:5174/; then
  echo "Starting Hermes vite on 127.0.0.1:5174 ..."
  (
    cd "$HERMES_DESKTOP"
    exec npm run dev:renderer
  ) &
  VITE_PID=$!
  cleanup_vite() {
    pkill -TERM -P "$VITE_PID" 2>/dev/null || true
    kill -TERM "$VITE_PID" 2>/dev/null || true
    wait "$VITE_PID" 2>/dev/null || true
  }
  trap cleanup_vite EXIT INT TERM
  echo "Waiting for Vite..."
  VITE_READY=0
  for i in $(seq 1 60); do
    if ! kill -0 "$VITE_PID" 2>/dev/null; then
      echo "ERROR: Vite process exited prematurely"
      exit 1
    fi
    if curl -sf -o /dev/null http://127.0.0.1:5174/; then
      echo "Vite is up"
      VITE_READY=1
      break
    fi
    sleep 1
  done
  if [[ "$VITE_READY" -ne 1 ]]; then
    echo "ERROR: Vite did not become ready on http://127.0.0.1:5174/ within 60s"
    exit 1
  fi
else
  echo "Vite already running on 5174"
fi


# Ensure local Hermes gateway is up before WebView dials it
if command -v hermes >/dev/null 2>&1; then
  echo "Ensuring Hermes gateway..."
  if hermes gateway ensure --json > /tmp/poseidon-ensure.json 2>/tmp/poseidon-ensure.err; then
    python3 -c "import json;d=json.load(open('/tmp/poseidon-ensure.json'));print('gateway', d.get('state'), (d.get('endpoint') or {}).get('api_origin'))" 2>/dev/null || cat /tmp/poseidon-ensure.json
  else
    echo "WARN: hermes gateway ensure failed — UI may show connection refused"
    cat /tmp/poseidon-ensure.err 2>/dev/null || true
    cat /tmp/poseidon-ensure.json 2>/dev/null || true
  fi
else
  echo "WARN: hermes not on PATH — gateway dials may get connection refused"
fi

cd "$ROOT"
# Tauri 2: --config merges/overrides
npm run tauri -- dev --config configs/tauri.hermes-dev.json
