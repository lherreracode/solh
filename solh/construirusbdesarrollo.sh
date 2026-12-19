#!/usr/bin/env bash
# Igual que construirusb.sh (construye y graba en un pendrive o SSD externo) pero con la imagen de desarrollo: suma cmake, ninja-build, apt-utils, Rust (rustup)
# y las carpetas compartidas del anfitrión. Se guarda aparte, en ../imagenes/amd64-usb-desarrollo/. Mismas opciones que construirusb.sh.
#   ./construirusbdesarrollo.sh [--sin-reconstruir] [--cifrar] [IMAGEN]
set -Eeuo pipefail
SOLH_VARIANTE=desarrollo exec "$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/construirusb.sh" "$@"
