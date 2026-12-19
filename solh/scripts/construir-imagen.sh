#!/usr/bin/env bash
# Interno: lo llaman construirqemu.sh, construirusb.sh y construirusbdesarrollo.sh. Prepara dependencias y construye la imagen; nunca arranca QEMU.
set -Eeuo pipefail
SOLH_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
if [[ ${1:-} == --help || ${1:-} == -h ]]; then
  echo 'Uso: scripts/construir-imagen.sh [--usb [--desarrollo]]   (mejor, los tres ./construirqemu.sh, ./construirusb.sh y ./construirusbdesarrollo.sh)'
  echo '--usb construye una imagen de disco arrancable por UEFI (solh-usb.img) para un pendrive o SSD externo, en ../imagenes/amd64-usb/ (fuera de solh/).'
  echo '--desarrollo (solo con --usb) agrega lo necesario para compilar SOLH desde la propia imagen (cmake, ninja-build, apt-utils, Rust con rustup y las carpetas compartidas con el anfitrión) y la guarda aparte: ../imagenes/<arq>-usb-desarrollo. Sin él, la imagen es la de producción.'
  echo 'Construye Debian mínimo con el escritorio y el navegador en CEF (Chromium) sobre Wayland (labwc) y reemplaza la imagen anterior.'
  echo 'Los paquetes descargados se guardan en ../cache/ (fuera de solh/, o SOLH_CACHE) y no se bajan de nuevo.'
  echo 'Las imágenes se guardan fuera de solh/, en ../imagenes/ (otra carpeta: SOLH_IMAGENES).'
  echo 'Variables opcionales: SOLH_OUT, SOLH_ARCH, SOLH_PASSWORD (por omisión: una aleatoria, guardada en la caché) y SOLH_CACHE.'
  echo 'Al entrar por ./construirqemu.sh, SOLH_PASSWORD se fija siempre en admin; no modifica la clave de sudo del anfitrión.'
  echo 'Requiere Debian/Ubuntu e internet. Solicita sudo si hace falta.'
  exit 0
fi
SOLH_FORMATO=qemu
SOLH_VARIANTE=produccion
while [[ ${1:-} == --usb || ${1:-} == --desarrollo ]]; do
  if [[ $1 == --usb ]]; then SOLH_FORMATO=usb; else SOLH_VARIANTE=desarrollo; fi
  shift
done
[[ $SOLH_VARIANTE == produccion || $SOLH_FORMATO == usb ]] || { echo 'La imagen de desarrollo es solo USB: usar --usb --desarrollo.' >&2; exit 1; }
[[ $# == 0 ]] || { echo 'Argumentos no admitidos. Usar --help.' >&2; exit 1; }
[[ $(uname -s) == Linux ]] && command -v apt-get >/dev/null && command -v dpkg >/dev/null || { echo 'Construir en Debian/Ubuntu Linux.' >&2; exit 1; }
SOLH_ARCH=${SOLH_ARCH:-$(dpkg --print-architecture)}
case "$SOLH_ARCH" in
  amd64) SOLH_QEMU=qemu-system-x86; SOLH_BINARY=qemu-system-x86_64 ;;
  arm64) SOLH_QEMU=qemu-system-arm; SOLH_BINARY=qemu-system-aarch64 ;;
  *) echo 'Arquitectura admitida: amd64 o arm64.' >&2; exit 1 ;;
esac
[[ $(dpkg --print-architecture) == "$SOLH_ARCH" ]] || { echo 'Construir en un Linux de la misma arquitectura que la imagen.' >&2; exit 1; }
# Las imágenes (varios GB) viven fuera de solh/: por omisión en ../imagenes/ (cambiable con SOLH_IMAGENES).
SOLH_IMAGENES=${SOLH_IMAGENES:-"$(cd "$SOLH_DIR/.." && pwd)/imagenes"}
# Igual la caché de construcción (paquetes descargados, debootstrap y solh-base): ../cache (cambiable con SOLH_CACHE).
export SOLH_CACHE=${SOLH_CACHE:-"$(cd "$SOLH_DIR/.." && pwd)/cache"}
SOLH_SUFIJO=; [[ $SOLH_VARIANTE == desarrollo ]] && SOLH_SUFIJO=-desarrollo
if [[ $SOLH_FORMATO == usb ]]; then SOLH_OUT=${SOLH_OUT:-"$SOLH_IMAGENES/$SOLH_ARCH-usb$SOLH_SUFIJO"}; else SOLH_OUT=${SOLH_OUT:-"$SOLH_IMAGENES/$SOLH_ARCH-kiosk$SOLH_SUFIJO"}; fi
# Docker (docker.io) viene con solh-base; Node 22 y las herramientas de IA se bajan de internet al construir (build-debian.sh).
# solhd (servicio local), solh-sesion (arranque y sesión), solh-visor (la ventana del escritorio), empaquetar-shell (comun/) y el lanzador se compilan aquí, con el usuario normal.
command -v cargo >/dev/null || { echo 'Falta cargo (Rust) para compilar SOLH: https://rustup.rs' >&2; exit 1; }
# El visor del escritorio se compila contra CEF: cef-rs lo busca en CEF_PATH (y lo baja ahí si falta) y compila su envoltorio con cmake y ninja.
export CEF_PATH=${CEF_PATH:-$HOME/.local/share/cef}
if ! command -v cmake >/dev/null || ! command -v ninja >/dev/null; then
  if [[ $EUID == 0 ]]; then SOLH_APT=(); else command -v sudo >/dev/null || { echo 'Faltan cmake y ninja-build (y sudo para instalarlos).' >&2; exit 1; }; SOLH_APT=(sudo); fi
  "${SOLH_APT[@]}" apt-get update
  "${SOLH_APT[@]}" apt-get install -y cmake ninja-build
fi
for solh_paquete in solhd sesion visor comun editor docker launcher; do
  echo "Compilando $solh_paquete…"
  cargo build --release --manifest-path "$SOLH_DIR/$solh_paquete/Cargo.toml"
done
# El núcleo se empaqueta como solh-base y la imagen lo instala (así puede actualizarse desde la Tienda). Ya está compilado arriba.
SOLH_BASE_DEB="$SOLH_CACHE/base/solh-base.deb"
SOLH_ARCH=$SOLH_ARCH SOLH_SIN_COMPILAR=1 "$SOLH_DIR/construir-base-deb.sh" --solo-deb "$SOLH_CACHE/base"
# El motor web de la imagen es solh-cef, en la versión exacta que pide solh-base. Por omisión se toma de ../dist (se arma con
# ../solh-cef/construir-deb.sh); SOLH_CEF_DEB elige otro.
if [[ -z ${SOLH_CEF_DEB:-} ]]; then
  SOLH_CEF_VERSION=$(sed -n 's/^ *"version": *"\([^"]*\)".*$/\1/p' "$SOLH_DIR/../solh-cef/paquete.json" | head -n 1)
  SOLH_CEF_DEB=${SOLH_DIST:-$SOLH_DIR/../dist}/pool/main/s/solh-cef/solh-cef_${SOLH_CEF_VERSION}_$SOLH_ARCH.deb
fi
[[ -f $SOLH_CEF_DEB ]] || { echo "Falta $SOLH_CEF_DEB: armarlo con ../solh-cef/construir-deb.sh o indicarlo con SOLH_CEF_DEB." >&2; exit 1; }
echo "Motor web de la imagen: $(basename "$SOLH_CEF_DEB")"
SOLH_PRIVILEGE=()
if [[ $EUID != 0 ]]; then
  command -v sudo >/dev/null || { echo 'Falta sudo; ejecutar el constructor como administrador.' >&2; exit 1; }
  SOLH_PRIVILEGE=(sudo)
fi
# Winbox LH es un complemento (../solh-winbox, paquete de la Tienda) y ya no se compila aquí. OpenSSL sigue haciendo falta para solhd (FTP).
if ! command -v pkg-config >/dev/null ||
   ! pkg-config --exists openssl; then
  "${SOLH_PRIVILEGE[@]}" apt-get update
  "${SOLH_PRIVILEGE[@]}" apt-get install -y pkg-config libssl-dev
fi
SOLH_MISSING=false
SOLH_HERR=(debootstrap qemu-img "$SOLH_BINARY" chroot mount umount mountpoint)
[[ $SOLH_FORMATO == usb ]] && SOLH_HERR+=(mkfs.vfat mke2fs sfdisk mcopy grub-mkstandalone uuidgen) || SOLH_HERR+=(virt-make-fs)
for tool in "${SOLH_HERR[@]}"; do
  [[ -x /usr/sbin/$tool || -x /sbin/$tool ]] && continue
  command -v "$tool" >/dev/null || SOLH_MISSING=true
done
[[ $SOLH_FORMATO != usb || -r /usr/lib/shim/shimx64.efi.signed && -r /usr/lib/grub/x86_64-efi-signed/grubx64.efi.signed ]] || SOLH_MISSING=true   # Secure Boot (PLAN-USB.md)
if [[ $SOLH_MISSING == true ]]; then
  echo 'Instalando herramientas de construcción y QEMU en el anfitrión…'
  "${SOLH_PRIVILEGE[@]}" apt-get update
  "${SOLH_PRIVILEGE[@]}" apt-get install -y debootstrap libguestfs-tools qemu-utils "$SOLH_QEMU" util-linux coreutils
  [[ $SOLH_FORMATO != usb ]] || "${SOLH_PRIVILEGE[@]}" apt-get install -y fdisk e2fsprogs dosfstools mtools grub-efi-amd64-bin grub-efi-amd64-signed shim-signed grub-common uuid-runtime
fi
SOLH_ENTORNO=("SOLH_BASE_DEB=$SOLH_BASE_DEB" "SOLH_CEF_DEB=$SOLH_CEF_DEB" "SOLH_ARCH=$SOLH_ARCH" "SOLH_FORMATO=$SOLH_FORMATO" "SOLH_VARIANTE=$SOLH_VARIANTE" "SOLH_OUT=$SOLH_OUT")
for SOLH_VAR in SOLH_PASSWORD SOLH_CACHE SOLH_REA_DEB; do
  if [[ -n ${!SOLH_VAR:-} ]]; then SOLH_ENTORNO+=("$SOLH_VAR=${!SOLH_VAR}"); fi
done
exec "${SOLH_PRIVILEGE[@]}" env "${SOLH_ENTORNO[@]}" bash "$SOLH_DIR/scripts/build-debian.sh"
