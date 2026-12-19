#!/usr/bin/env bash
# Construye la imagen de producción para el lanzador (QEMU) en ../imagenes/<arq>-kiosk/. No arranca la VM.
#   ./construirqemu.sh        (las opciones y variables están en scripts/construir-imagen.sh --help)
set -Eeuo pipefail
# La imagen QEMU usa siempre esta clave, sin reutilizar la aleatoria de la caché.
export SOLH_PASSWORD=admin
exec "$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/scripts/construir-imagen.sh" "$@"
