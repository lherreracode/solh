#!/usr/bin/env bash
# Genera el .deb de este proyecto y lo deja en el repositorio apt firmado. Opciones: ./construir-deb.sh --help
# Lo común a todos los proyectos está en solh-repo/construir-comun.sh.
set -Eeuo pipefail
AQUI=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
# El paquete trae CEF (arbol/, no se versiona): lo arma preparar.sh desde la distribución oficial, con el SHA-256 de paquete.json (ver README.md).
comprobaciones_del_proyecto() {
  local h
  for h in curl sha256sum tar bzip2 strip; do command -v "$h" >/dev/null || { echo "Falta $h (lo usa preparar.sh)." >&2; exit 1; }; done
}
# shellcheck source=/dev/null
source "$AQUI/../solh-repo/construir-comun.sh"
