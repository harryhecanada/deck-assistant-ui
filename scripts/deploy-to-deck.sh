#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
cd "${PROJECT_DIR}"

if ! command -v trunk >/dev/null 2>&1; then
  echo "error: trunk is not installed. Install with: cargo install trunk" >&2
  exit 1
fi

echo "==> Building deck-assistant-ui-wasm (release)..."
trunk build --release

echo "==> Deploying dist/ to steamdeck:.local/share/deck-assistant/ui/..."
ssh steamdeck "mkdir -p ~/.local/share/deck-assistant/ui"
rsync -az --delete dist/ steamdeck:.local/share/deck-assistant/ui/

echo "==> Done! Reload the browser on Steam Deck (Cache-Control: no-cache takes effect immediately)."
