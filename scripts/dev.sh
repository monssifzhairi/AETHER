#!/usr/bin/env bash
# Start the full AETHER stack: Rust core (WS server) + Next.js frontend.
#   ./scripts/dev.sh [--no-persist] [--seed N]
set -euo pipefail
source "$(dirname "$0")/env.sh"

cd "$AETHER_ROOT"
mkdir -p data

echo "[dev] building core (release)…"
(cd core && cargo build --release)

PORT="${AETHER_PORT:-9100}"
SEED_ARG=()
PERSIST_ARG=()
for arg in "$@"; do
  case "$arg" in
    --no-persist) PERSIST_ARG=(--no-persist) ;;
    --seed) ;;
    --seed=*) SEED_ARG=(--seed "${arg#--seed=}") ;;
    *) if [[ "${prev:-}" == "--seed" ]]; then SEED_ARG=(--seed "$arg"); fi; prev="$arg" ;;
  esac
done

echo "[dev] starting core on :$PORT"
core/target/release/aether-core --port "$PORT" --db data/aether.db "${SEED_ARG[@]}" "${PERSIST_ARG[@]}" &
CORE_PID=$!
trap 'kill $CORE_PID 2>/dev/null || true' EXIT

sleep 0.5
echo "[dev] starting web on :3000"
cd web
npm run dev
