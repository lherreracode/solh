#!/usr/bin/env bash
# Empaqueta el núcleo de SOLH (solhd, solh-sesion, shell, catálogo…) como el paquete solh-base.
#   ./construir-base-deb.sh [opciones]       Publicar: sube la versión y deja el repositorio apt firmado en ../dist/ (mismas opciones que
#                                            ../solh-discos/construir-deb.sh: --sin-subir-version, --version X.Y.Z, --publicar…)
#   ./construir-base-deb.sh --solo-deb DIR   Imagen: deja solo DIR/solh-base.deb, con la versión actual, sin firmar ni subir nada (lo usa ./construir.sh)
# Al actualizar solh-base en un sistema ya instalado, la Tienda avisa y pide reiniciar la sesión (solhd lo detecta por /usr/share/solh/version).
set -Eeuo pipefail
AQUI=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
if [[ ${1:-} == --solo-deb ]]; then
  DESTINO=${2:?Falta la carpeta de destino}
  mkdir -p "$DESTINO"
  REPO_BIN="$AQUI/../solh-repo/target/release/solh-repo"
  cargo build --release --quiet --manifest-path "$AQUI/../solh-repo/Cargo.toml"
  VERSION=$(sed -n 's/^ *"version": *"\([^"]*\)".*$/\1/p' "$AQUI/base/paquete.json" | head -n 1)
  "$AQUI/base/preparar.sh" "$VERSION"
  TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
  SALIDA=$(SOLH_REPO_DIR="$TMP" "$REPO_BIN" construir "$AQUI/base" | sed -n 's/^Paquete listo: //p')
  [[ -f $SALIDA ]] || { echo 'No se generó solh-base.deb.' >&2; exit 1; }
  rm -f "$DESTINO"/solh-base*.deb
  cp "$SALIDA" "$DESTINO/solh-base.deb"
  echo "solh-base $VERSION → $DESTINO/solh-base.deb"
else
  exec "$AQUI/base/construir-deb.sh" "$@"
fi
