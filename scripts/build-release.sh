#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

"$ROOT/scripts/build-env.sh" bash -c "
  cd '$ROOT/src-tauri'
  cargo build --release --bin clipnpaste --bin clipnpaste-cli
"

echo "Release binary: $ROOT/src-tauri/target/release/clipnpaste"