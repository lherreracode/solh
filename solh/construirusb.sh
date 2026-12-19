#!/usr/bin/env bash
# Graba la imagen USB de SOLH en un pendrive o SSD externo: detecta los medios USB conectados, muestra sus datos y te deja elegir.
#   ./construirusb.sh [--sin-reconstruir] [--cifrar] [IMAGEN]
#   Siempre construye primero la imagen USB con lo último (scripts/construir-imagen.sh --usb) y después la graba. Es la de producción; la de desarrollo: ./construirusbdesarrollo.sh.
#   --sin-reconstruir: graba la imagen que ya existe, sin construirla de nuevo. --cifrar: cifra la raíz con LUKS (pide contraseña y da una clave de recuperación).
# El borrado del medio elegido sigue pidiendo escribir su nombre. Nunca se ofrece el disco del sistema ni uno montado.
set -Eeuo pipefail
DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
RECONSTRUIR=true
# produccion (construirusb.sh) o desarrollo (construirusbdesarrollo.sh, que lo fija): decide qué imagen se construye y se graba.
SOLH_VARIANTE=${SOLH_VARIANTE:-produccion}
SUFIJO=; ARG_VARIANTE=(); [[ $SOLH_VARIANTE != desarrollo ]] || { SUFIJO=-desarrollo; ARG_VARIANTE=(--desarrollo); }
CIFRAR=()
ARGS=()
for a in "$@"; do
  case $a in
    --reconstruir) RECONSTRUIR=true ;;   # se acepta por compatibilidad: ya es lo normal
    --sin-reconstruir) RECONSTRUIR=false ;;
    --cifrar) CIFRAR=(--cifrar) ;;
    *) ARGS+=("$a") ;;
  esac
done
set -- "${ARGS[@]+"${ARGS[@]}"}"
# Las imágenes viven fuera de solh/: ../imagenes/ (otra carpeta: SOLH_IMAGENES).
IMAGENES=${SOLH_IMAGENES:-"$(cd "$DIR/.." && pwd)/imagenes"}
PREDETERMINADA="$IMAGENES/amd64-usb$SUFIJO/solh-usb.img"
IMAGEN=${1:-"$PREDETERMINADA"}
LANZADOR="$DIR/launcher/target/release/solh"
[[ ${1:-} != --help && ${1:-} != -h ]] || { sed -n '2,6p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0; }
[[ $(uname -s) == Linux ]] || { echo 'Solo disponible en Linux.' >&2; exit 1; }
FALTA=false
for f in "$IMAGEN" "$IMAGEN.sha256" "$IMAGEN.ids"; do [[ -f $f ]] || FALTA=true; done
# Con una IMAGEN propia no se construye nada: solo se sabe armar la de ../imagenes/amd64-usb$SUFIJO/.
[[ $IMAGEN == "$PREDETERMINADA" ]] || RECONSTRUIR=false
if [[ $FALTA == true || $RECONSTRUIR == true ]]; then
  [[ $IMAGEN == "$PREDETERMINADA" ]] || { echo "Falta la imagen $IMAGEN y solo sé construir la de ../imagenes/amd64-usb$SUFIJO/." >&2; exit 1; }
  echo "Construyendo la imagen USB${SUFIJO:+ de desarrollo} con lo último: tarda un buen rato…"
  "$DIR/scripts/construir-imagen.sh" --usb ${ARG_VARIANTE[@]+"${ARG_VARIANTE[@]}"}
  for f in "$IMAGEN" "$IMAGEN.sha256" "$IMAGEN.ids"; do
    [[ -f $f ]] || { echo "La construcción terminó pero falta $f." >&2; exit 1; }
  done
else
  echo "Grabando la imagen existente, sin reconstruir ($(date -r "$IMAGEN" '+%d/%m %H:%M'))."
fi
# El lanzador se compila con tu usuario (nunca como root) y luego se ejecuta con sudo.
"$DIR/solh.sh" usb >/dev/null 2>&1 || true
[[ -x $LANZADOR ]] || { echo 'No se pudo compilar el lanzador (falta cargo: https://rustup.rs).' >&2; exit 1; }
echo 'Buscando medios USB (pide la contraseña de sudo)…'
sudo -v
mapfile -t FILAS < <(sudo "$LANZADOR" usb listar "$IMAGEN" --tsv)
OPCIONES=()
echo
echo "Medios USB conectados:"
for fila in "${FILAS[@]}"; do
  IFS='|' read -r nombre estado gb fab modelo serie motivo <<<"$fila"
  if [[ $estado == disponible ]]; then
    OPCIONES+=("$nombre")
    printf '  [%d] /dev/%s  %s %s  %s GB  serie: %s\n' "${#OPCIONES[@]}" "$nombre" "$fab" "$modelo" "$gb" "${serie:-(sin número de serie)}"
  else
    printf '  [-] /dev/%s  %s %s  %s GB  → no disponible: %s\n' "$nombre" "$fab" "$modelo" "$gb" "$motivo"
  fi
done
echo
if (( ${#OPCIONES[@]} == 0 )); then
  echo 'No hay ningún medio USB disponible. Enchufa el pendrive (y desmóntalo si está montado) y vuelve a probar.' >&2
  exit 1
fi
while :; do
  read -rp "Elige el número del medio a BORRAR y grabar (o q para salir): " n
  [[ $n == q || $n == Q ]] && { echo 'Cancelado: no se escribió nada.'; exit 0; }
  [[ $n =~ ^[0-9]+$ ]] && (( n >= 1 && n <= ${#OPCIONES[@]} )) && break
  echo 'Número no válido.'
done
exec sudo "$LANZADOR" usb grabar "$IMAGEN" "/dev/${OPCIONES[n-1]}" "${CIFRAR[@]+"${CIFRAR[@]}"}"
