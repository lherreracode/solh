#!/usr/bin/env bash
# Genera el .deb de este proyecto y lo deja en el repositorio apt firmado. Opciones: ./construir-deb.sh --help
# Lo común a todos los proyectos está en solh-repo/construir-comun.sh.
set -Eeuo pipefail
AQUI=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
# El paquete trae tokenizers dentro (python/, no se versiona): sin eso el .deb saldría incompleto.
comprobaciones_del_proyecto() {
  [[ -f "$AQUI/python/tokenizers/__init__.py" ]] || { echo "Falta python/tokenizers: corré herramientas/preparar-python.sh (ver docs/modelos.md)." >&2; exit 1; }
  find "$AQUI/python" -name __pycache__ -type d -prune -exec rm -rf {} +   # el bytecode no va al paquete
}
# shellcheck source=/dev/null
source "$AQUI/../solh-repo/construir-comun.sh"
