#!/usr/bin/env sh
# Lanzador de SOLH (Linux y macOS): compila el lanzador en Rust si hace falta y lo ejecuta.
set -eu
SOLH_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
LANZADOR="$SOLH_DIR/launcher/target/release/solh"
if [ "$(uname -s)" = Darwin ]; then
  PATH="/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin:$PATH"
  export PATH
else
  PATH="$HOME/.cargo/bin:$PATH"
  export PATH
fi
if [ ! -x "$LANZADOR" ] || [ -n "$(find "$SOLH_DIR/launcher/src" "$SOLH_DIR/launcher/Cargo.toml" -newer "$LANZADOR" 2>/dev/null | head -n 1)" ]; then
  if ! command -v cargo >/dev/null 2>&1; then
    if [ "$(uname -s)" = Darwin ]; then
      sh "$SOLH_DIR/scripts/macos-dependencias.sh" rust
      PATH="/opt/homebrew/bin:/usr/local/bin:$PATH"
    fi
    command -v cargo >/dev/null 2>&1 || { echo 'Falta cargo (Rust) para compilar el lanzador de SOLH: https://rustup.rs' >&2; exit 1; }
  fi
  cargo build --release --quiet --manifest-path "$SOLH_DIR/launcher/Cargo.toml"
fi
if [ "$(uname -s)" = Darwin ]; then
  exec "$LANZADOR" --preparar-macos "$@"
fi
exec "$LANZADOR" "$@"
