#!/usr/bin/env bash
# Arma arbol/ (lo que instala el paquete en /usr/lib/solh-cef) desde la distribución minimal oficial de CEF. Lo ejecuta construir-deb.sh antes de
# empaquetar (recibe la versión final, que acá no se usa); también se puede correr solo.
#
# - Descarga el archivo de CEF de cef-builds.spotifycdn.com y el diccionario de español de Chromium, y verifica el SHA-256 de los dos contra paquete.json.
#   Si no coinciden, no sigue.
# - Las descargas quedan en descargas/ (no se versiona) y se reusan si el SHA-256 da. SOLH_CEF_ARCHIVO=ruta usa un archivo de CEF ya bajado
#   (p. ej. el de ~/.local/share/cef/158.0.7/, que baja cef-rs en la máquina de desarrollo); igual se verifica.
# - SOLH_CEF_PROPIO=ruta usa una distribución minimal compilada por nosotros con H.264 y AAC (compilar-cef-codecs.sh deja el .tar.bz2 y su .sha256 en
#   cef-propio/). No hay un SHA-256 fijo en paquete.json porque cada compilación da un archivo distinto: se verifica contra el .sha256 de al lado (que
#   solo detecta una copia dañada) y contra la prueba de códecs de compilar-cef-codecs.sh. No se puede combinar con SOLH_CEF_ARCHIVO.
# - De la distribución toma solo lo que necesita el visor: libcef.so sin símbolos, SwiftShader, los .pak, ICU, la instantánea de V8 y las
#   traducciones es, es-419 y en-US. chrome-sandbox no va: el sandbox usa espacios de nombres de usuario (ver ../medicion-cef.md).
# Necesita curl, sha256sum, tar con bzip2 y strip (binutils).
set -Eeuo pipefail
AQUI=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ARBOL="$AQUI/arbol"
DESCARGAS="$AQUI/descargas"
CDN=https://cef-builds.spotifycdn.com
for h in curl sha256sum tar bzip2 strip; do command -v "$h" >/dev/null || { echo "Falta $h." >&2; exit 1; }; done

campo() { sed -n "s/^ *\"$1\": *\"\\([^\"]*\\)\".*$/\\1/p" "$AQUI/paquete.json" | head -n 1; }
ARCHIVO=$(campo cef_archivo) SHA256=$(campo cef_sha256) DICC_URL=$(campo diccionario_url) DICC_SHA256=$(campo diccionario_sha256)
for v in ARCHIVO SHA256 DICC_URL DICC_SHA256; do [[ -n ${!v} ]] || { echo "Falta $v en paquete.json." >&2; exit 1; }; done
[[ $ARCHIVO =~ ^cef_binary_[0-9A-Za-z.+_-]+_linux64_minimal\.tar\.bz2$ ]] || { echo "Nombre de archivo de CEF raro: $ARCHIVO" >&2; exit 1; }

sha256_de() { sha256sum "$1" | cut -d' ' -f1; }
# Baja $1 a $2 (si no está ya con el SHA-256 $3) y lo verifica.
bajar() {
  local url=$1 destino=$2 sha=$3
  if [[ -f $destino && $(sha256_de "$destino") == "$sha" ]]; then echo "Ya bajado: ${destino#"$AQUI"/}"; return; fi
  echo "Bajando $url"
  curl -fL --retry 3 --max-time 1800 -o "$destino.parcial" "$url"
  [[ $(sha256_de "$destino.parcial") == "$sha" ]] || { rm -f "$destino.parcial"; echo "El SHA-256 de $url no coincide con paquete.json." >&2; exit 1; }
  mv "$destino.parcial" "$destino"
}

mkdir -p "$DESCARGAS"
[[ -z ${SOLH_CEF_ARCHIVO:-} || -z ${SOLH_CEF_PROPIO:-} ]] || { echo "SOLH_CEF_ARCHIVO y SOLH_CEF_PROPIO no se pueden usar juntos." >&2; exit 1; }
# Sin ninguna de las dos variables, manda la distribución propia de cef-propio/ de la versión de paquete.json (la deja `../compilar-cef-codecs.sh integrar`): así
# ./publicar.sh cef empaqueta la que trae códecs sin variables de entorno. Para volver a la oficial: SOLH_CEF_ARCHIVO=<archivo oficial>.
if [[ -z ${SOLH_CEF_ARCHIVO:-} && -z ${SOLH_CEF_PROPIO:-} ]]; then
  if [[ -f $AQUI/cef-propio/$ARCHIVO ]]; then
    SOLH_CEF_PROPIO=$AQUI/cef-propio/$ARCHIVO; echo "Usando el CEF propio: cef-propio/$ARCHIVO"
  elif compgen -G "$AQUI/cef-propio/*_linux64_minimal.tar.bz2" >/dev/null; then
    # Hay compilaciones propias, pero de otra versión: empaquetarlas no coincidiría con el visor, y la oficial no trae códecs.
    echo "cef-propio/ no tiene $ARCHIVO: compílalo (../compilar-cef-codecs.sh) o usa SOLH_CEF_ARCHIVO con la distribución oficial, sin códecs." >&2; exit 1
  fi
fi
if [[ -n ${SOLH_CEF_ARCHIVO:-} ]]; then
  [[ $(sha256_de "$SOLH_CEF_ARCHIVO") == "$SHA256" ]] || { echo "SOLH_CEF_ARCHIVO no tiene el SHA-256 de paquete.json." >&2; exit 1; }
  CEF=$SOLH_CEF_ARCHIVO
elif [[ -n ${SOLH_CEF_PROPIO:-} ]]; then
  CEF=$SOLH_CEF_PROPIO
  [[ -f $CEF && -f $CEF.sha256 ]] || { echo "Faltan $CEF o $CEF.sha256 (los deja compilar-cef-codecs.sh en cef-propio/)." >&2; exit 1; }
  [[ $(sha256_de "$CEF") == "$(cut -d' ' -f1 "$CEF.sha256")" ]] || { echo "El SHA-256 de $CEF no coincide con su .sha256: copia dañada." >&2; exit 1; }
  [[ $(basename "$CEF") =~ ^cef_binary_[0-9A-Za-z.+_-]+_linux64_minimal\.tar\.bz2$ ]] || { echo "Nombre de archivo de CEF raro: $(basename "$CEF")" >&2; exit 1; }
  # Un archivo que sigue sin códecs no sirve: es justo lo que esta variante quiere evitar.
  "$AQUI/../compilar-cef-codecs.sh" verificar "$CEF" || { echo "Ese CEF no trae códecs propietarios: no se empaqueta." >&2; exit 1; }
  ARCHIVO=$(basename "$CEF")
else
  CEF="$DESCARGAS/$ARCHIVO"
  bajar "$CDN/${ARCHIVO//+/%2B}" "$CEF" "$SHA256"
fi
DICC="$DESCARGAS/es-ES-3-0.bdic"
bajar "$DICC_URL" "$DICC" "$DICC_SHA256"

# Se arma en una carpeta temporal y se cambia de golpe: si algo falla, arbol/ queda como estaba.
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
echo "Extrayendo ${ARCHIVO%.tar.bz2}"
RAIZ=${ARCHIVO%.tar.bz2}
tar -xjf "$CEF" -C "$TMP" "$RAIZ/Release" "$RAIZ/Resources" "$RAIZ/LICENSE.txt" "$RAIZ/CREDITS.html"
O="$TMP/$RAIZ" N="$TMP/arbol"
mkdir -p "$N/locales" "$N/Dictionaries"
for f in libcef.so libvk_swiftshader.so libvulkan.so.1 vk_swiftshader_icd.json v8_context_snapshot.bin; do cp -p "$O/Release/$f" "$N/"; done
for f in icudtl.dat resources.pak chrome_100_percent.pak chrome_200_percent.pak; do cp -p "$O/Resources/$f" "$N/"; done
cp -p "$O/Resources/locales/"{es,es-419,en-US}{,_FEMININE,_MASCULINE,_NEUTER}.pak "$N/locales/"
cp -p "$O/LICENSE.txt" "$O/CREDITS.html" "$N/"
cp -p "$DICC" "$N/Dictionaries/"
strip --strip-unneeded "$N/libcef.so" "$N/libvk_swiftshader.so" "$N/libvulkan.so.1"
chmod 0644 "$N"/*.so "$N/libvulkan.so.1" "$N"/*.pak "$N"/*.dat "$N"/*.bin "$N"/*.json "$N"/*.txt "$N"/*.html "$N"/locales/* "$N"/Dictionaries/*
chmod 0755 "$N" "$N/locales" "$N/Dictionaries"

rm -rf "$ARBOL"
mv "$N" "$ARBOL"
echo "arbol/ listo: $(du -sh "$ARBOL" | cut -f1) ($(find "$ARBOL" -type f | wc -l) archivos)."
