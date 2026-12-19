#!/bin/sh
set -eu

PATH="/opt/homebrew/bin:/usr/local/bin:$PATH"
export PATH

case "$1" in
  rust|qemu) paquete=$1 ;;
  *) exit 2 ;;
esac

if ! command -v brew >/dev/null 2>&1; then
  echo 'Homebrew hace falta para instalar las dependencias de SOLH. Su instalador puede pedir confirmación.'
  instalador=$(mktemp "${TMPDIR:-/tmp}/solh-homebrew.XXXXXX")
  trap 'rm -f "$instalador"' EXIT
  /usr/bin/curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh -o "$instalador"
  /bin/bash "$instalador"
fi

if ! command -v brew >/dev/null 2>&1; then
  echo 'No se encontró Homebrew después de la instalación.' >&2
  exit 1
fi
echo "Instalando $paquete con Homebrew…"
brew install "$paquete"
