#!/usr/bin/env bash
# Genera el .deb de este proyecto y lo deja en el repositorio apt firmado. Opciones: ./construir-deb.sh --help
# Lo común a todos los proyectos está en solh-repo/construir-comun.sh.
set -Eeuo pipefail
AQUI=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$AQUI/../../solh-repo/construir-comun.sh"
