#!/usr/bin/env bash
# Compila CEF 158 con H.264 y AAC (códecs propietarios) para el visor de SOLH. La distribución oficial (Spotify) no los trae y el motor no puede
# reproducir, por ejemplo, los videos de WhatsApp Web: en chrome_debug.log sale `DEMUXER_ERROR_NO_SUPPORTED_STREAMS`.
#
# Un solo archivo para dos máquinas. En la que COMPILA no necesita nada más: se copia este archivo y se ejecuta allí. En la de SOLH (donde está
# so/solh-cef) se usa `integrar`, que deja el resultado listo para publicar.
# LO EJECUTA UNA PERSONA. Es una compilación completa de Chromium: horas de CPU, más de 200 GB de disco y mucha RAM. Corre en tmux o screen.
#
# En la máquina que compila:
#   ./compilar-cef-codecs.sh comprobar       # mira la máquina (RAM, disco, herramientas) sin tocar nada
#   ./compilar-cef-codecs.sh dependencias    # UNA vez: instala los paquetes de compilación de Chromium (pide sudo y confirmación)
#   ./compilar-cef-codecs.sh compilar        # baja Chromium y CEF, compila y deja el .tar.bz2 en cef-propio/
#   ./compilar-cef-codecs.sh todo            # comprobar + dependencias + compilar, en ese orden
#   ./compilar-cef-codecs.sh estado          # cómo va una compilación en marcha o la última
#   ./compilar-cef-codecs.sh verificar [ARCHIVO]   # ¿el libcef.so del archivo trae los códecs?
#
# En la máquina de SOLH (después de copiar cef-propio/*.tar.bz2 y su .sha256 a la carpeta cef-propio/ de este script):
#   ./compilar-cef-codecs.sh integrar [ARCHIVO] [SHA256]   # compara el SHA-256, ajusta solh-cef/paquete.json, arma arbol/, revisa `depende` y
#                                                          # construye el .deb con ./construir-deb.sh cef. Al final queda probar el visor y publicar.
#   ./compilar-cef-codecs.sh depende         # solo revisa `depende` de solh-cef/paquete.json contra las bibliotecas de arbol/libcef.so (no toca nada)
#
# Resultado de compilar: cef-propio/cef_binary_..._linux64_minimal.tar.bz2 y su .sha256, junto a este script; al terminar se imprime el SHA-256 para
# compararlo con el de la máquina de SOLH.
#
# Reanudar: si se corta (terminal cerrada, reinicio), se vuelve a correr `compilar`: Chromium y CEF no se descargan de nuevo y ninja continúa.
#
# Versión fijada: la misma que usa el crate `cef = "=158.1.1"` del visor (CEF 158.0.7 sobre Chromium 158.0.8127.108). Si cambia el crate, cambia esto.
# Variables: SOLH_CEF_COMPILACION (carpeta de trabajo, por omisión ~/cef-compilacion) y SOLH_CEF_GN_EXTRA (más opciones de GN, p. ej. si el
# enlace se queda sin RAM: SOLH_CEF_GN_EXTRA="use_thin_lto=false").
set -Eeuo pipefail
AQUI=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)

RAMA=8127
CEF_COMMIT=8900448
CHROMIUM_TAG=158.0.8127.108
# automate-git.py es lo que baja y compila todo: se fija por SHA-256 en vez de ejecutar lo que haya en la rama. Si CEF lo cambia, el hash no
# coincide y hay que revisar el cambio antes de actualizar este valor.
AUTOMATE_URL="https://raw.githubusercontent.com/chromiumembedded/cef/$RAMA/tools/automate/automate-git.py"
AUTOMATE_SHA256=94d3ddd1e0d35482132f45dc101a593c9371b6eb2d8ff4af6cfe2734d2e48c6a
DEPS_URL="https://chromium.googlesource.com/chromium/src/+/refs/tags/$CHROMIUM_TAG/build/install-build-deps.py?format=TEXT"
# Las de la guía oficial de CEF para Linux (is_official_build, sysroot propio de Chromium, sin CFI) más los dos códecs.
GN_BASE="is_official_build=true use_sysroot=true symbol_level=1 is_cfi=false"
GN_CODECS="proprietary_codecs=true ffmpeg_branding=Chrome"

DIR=${SOLH_CEF_COMPILACION:-$HOME/cef-compilacion}
SALIDA="$AQUI/cef-propio"
AVISO_SIN_CODECS="Proprietary codecs not enabled"

aviso() { printf '\033[33m%s\033[0m\n' "$*" >&2; }
falla() { printf '\033[31m%s\033[0m\n' "$*" >&2; exit 1; }
sha256_de() { sha256sum "$1" | cut -d' ' -f1; }

# Lo que se puede comprobar sin tocar nada. Los límites son los de la guía oficial: 16 GB de RAM como mínimo y 200 GB de disco.
comprobar() {
  local ok=1 ram_kb swap_kb libre_gb nucleos h
  ram_kb=$(awk '/^MemTotal:/ {print $2}' /proc/meminfo)
  swap_kb=$(awk '/^SwapTotal:/ {print $2}' /proc/meminfo)
  nucleos=$(nproc)
  local existente=$DIR
  while [[ ! -d $existente ]]; do existente=$(dirname "$existente"); done
  libre_gb=$(( $(df --output=avail -k "$existente" | tail -n 1) / 1024 / 1024 ))
  echo "Carpeta de trabajo: $DIR"
  echo "Núcleos: $nucleos · RAM: $(( ram_kb / 1024 / 1024 )) GiB · swap: $(( swap_kb / 1024 / 1024 )) GiB · disco libre: $libre_gb GiB"
  for h in git python3 curl bzip2 tar sha256sum strings base64; do
    command -v "$h" >/dev/null || { aviso "Falta $h."; ok=0; }
  done
  if (( ram_kb < 15 * 1024 * 1024 )); then aviso "Hace falta al menos 16 GB de RAM (la guía oficial recomienda 32)."; ok=0; fi
  if (( libre_gb < 200 )); then aviso "Hace falta al menos 200 GB libres en $DIR (hay $libre_gb)."; ok=0; fi
  if (( ram_kb < 31 * 1024 * 1024 && swap_kb < 8 * 1024 * 1024 )); then
    aviso "Con menos de 32 GB de RAM, el enlace final de libcef.so puede quedarse sin memoria: conviene tener 8 GB o más de swap (en disco: un zram vive en la propia RAM y no suma)."
  fi
  if (( nucleos < 8 )); then
    aviso "Con $nucleos núcleos va a tardar mucho más que las ~4 horas de la guía (que usa 16 núcleos): cuenta con muchas horas."
  fi
  . /etc/os-release 2>/dev/null || true
  case "${ID:-}" in
    ubuntu|debian) ;;
    *) aviso "La guía de CEF solo prueba Ubuntu 20.04+ y Debian 10+ (aquí: ${PRETTY_NAME:-desconocido})." ;;
  esac
  (( ok )) || falla "La máquina no cumple lo mínimo."
  echo "Todo lo comprobable está bien."
}

# install-build-deps.py de la MISMA etiqueta de Chromium que se va a compilar. Pide sudo y espera confirmación: solo corre si se lo pides.
dependencias() {
  local tmp script r
  tmp=$(mktemp -d)
  trap 'rm -rf "${tmp:-}"; trap - RETURN' RETURN
  script="$tmp/install-build-deps.py"
  curl -fsSL --retry 3 "$DEPS_URL" | base64 -d > "$script"
  echo "Bajado install-build-deps.py de la etiqueta $CHROMIUM_TAG de Chromium (SHA-256 $(sha256_de "$script"))."
  echo "Va a ejecutar, con sudo:  python3 install-build-deps.py --no-arm --no-chromeos-fonts --no-nacl"
  echo "Revísalo antes si quieres: $script"
  read -r -p "¿Continuar? [s/N] " r
  [[ $r == [sS] ]] || falla "Cancelado."
  sudo python3 "$script" --no-arm --no-chromeos-fonts --no-nacl
  echo "Listo. Si Chromium no reconoce la distribución y se niega, instala a mano los paquetes que pida y vuelve a intentarlo."
}

# Ubica el .tar.bz2 minimal que dejó la compilación, lo copia a cef-propio/ y escribe su SHA-256 al lado.
guardar_resultado() {
  local origen
  origen=$(ls -t "$DIR"/chromium/src/cef/binary_distrib/*_linux64_minimal.tar.bz2 2>/dev/null | head -n 1 || true)
  [[ -n $origen ]] || falla "No encuentro la distribución minimal en $DIR/chromium/src/cef/binary_distrib/."
  mkdir -p "$SALIDA"
  cp -f "$origen" "$SALIDA/"
  ( cd "$SALIDA" && sha256sum "$(basename "$origen")" > "$(basename "$origen").sha256" )
  echo "Resultado: $SALIDA/$(basename "$origen")"
  echo "SHA-256:   $(cut -d' ' -f1 "$SALIDA/$(basename "$origen").sha256")"
  verificar "$SALIDA/$(basename "$origen")" || aviso "Revisa el resultado de la verificación antes de usarlo."
}

# El perfil PGO de Chromium, del bucket público de Google por HTTPS. El script oficial (update_pgo_profiles.py) usa gsutil, que pide
# luci-auth o gcloud y falla en una máquina sin esas herramientas, aunque el bucket no necesite credenciales. Google guarda el perfil
# comprimido (gzip) y publica el MD5 de ESE archivo en la cabecera x-goog-hash: se piden los bytes comprimidos (Accept-Encoding: gzip, sin
# --compressed para que curl no los descomprima), se verifica el MD5 y recién entonces se descomprime y se deja en su sitio.
bajar_perfil_pgo() {
  local nombre=$1 carpeta=$2 url esperado actual
  url="https://storage.googleapis.com/chromium-optimization-profiles/pgo_profiles/$nombre"
  mkdir -p "$carpeta"
  esperado=$(curl -fsSI --retry 3 "$url" | tr -d '\r' | sed -n 's/^x-goog-hash: md5=//Ip')
  [[ -n $esperado ]] || falla "Google no publicó el MD5 de $nombre: no puedo verificar la descarga."
  curl -fSL --retry 3 -H 'Accept-Encoding: gzip' -o "$carpeta/$nombre.gz" "$url"
  actual=$(python3 -c 'import base64, hashlib, sys; print(base64.b64encode(hashlib.md5(open(sys.argv[1], "rb").read()).digest()).decode())' "$carpeta/$nombre.gz")
  if [[ $actual != "$esperado" ]]; then
    rm -f "$carpeta/$nombre.gz"
    falla "El perfil PGO bajado no coincide con el MD5 de Google ($actual contra $esperado). Vuelve a intentarlo."
  fi
  gzip -dc "$carpeta/$nombre.gz" > "$carpeta/$nombre.parcial" || { rm -f "$carpeta/$nombre.gz" "$carpeta/$nombre.parcial"; falla "No pude descomprimir el perfil PGO."; }
  rm -f "$carpeta/$nombre.gz"
  mv -f "$carpeta/$nombre.parcial" "$carpeta/$nombre"
  echo "Perfil PGO verificado: $nombre ($(du -h "$carpeta/$nombre" | cut -f1))"
}

# Los perfiles PGO de los builtins de V8 (hook «Fetch PGO profiles for V8 builtins» de DEPS): sin ellos, siso se detiene al planificar con
# «v8/tools/builtins-pgo/profiles/x64.profile, needed by gen/v8/embedded.S, missing». Mismo problema y misma salida que el perfil de Chrome:
# el script oficial usa gsutil (luci-auth o gcloud), y el bucket es público. Se listan los objetos de la versión de V8 con la API JSON, se
# verifica el MD5 de cada uno y al final se corre el propio script de Chromium, que ya no descarga nada (los archivos están) y comprueba que
# los perfiles sean de la revisión de V8 de este Chromium.
bajar_perfiles_v8() {
  local fuente=$1 dir version
  dir="$fuente/v8/tools/builtins-pgo/profiles"
  version=$(sed -n 's/^#define V8_\(MAJOR_VERSION\|MINOR_VERSION\|BUILD_NUMBER\|PATCH_LEVEL\) \([0-9][0-9]*\)$/\2/p' "$fuente/v8/include/v8-version.h" | paste -sd.)
  [[ $version =~ ^[0-9]+(\.[0-9]+){3}$ ]] || falla "No pude leer la versión de V8 de $fuente/v8/include/v8-version.h."
  mkdir -p "$dir"
  python3 - chromium-v8-builtins-pgo "$version" "$dir" <<'PY'
import base64, hashlib, json, os, re, sys, urllib.parse, urllib.request

bucket, version, destino = sys.argv[1:4]
base = "https://storage.googleapis.com"
listado = f"{base}/storage/v1/b/{bucket}/o?prefix=by-version/{version}/&fields=items(name,size,md5Hash,contentEncoding)"
with urllib.request.urlopen(listado, timeout=60) as r:
    objetos = json.load(r).get("items", [])
if not any(o["name"].endswith("/meta.json") for o in objetos):
    sys.exit(f"No hay perfiles de V8 para la versión {version} en {bucket}.")
for o in objetos:
    nombre = os.path.basename(o["name"])
    if not re.fullmatch(r"[A-Za-z0-9._-]+", nombre) or o.get("contentEncoding") or int(o["size"]) > 64 << 20:
        sys.exit(f"Objeto inesperado en el bucket: {o}")
    url = f"{base}/{bucket}/{urllib.parse.quote(o['name'])}"
    with urllib.request.urlopen(url, timeout=120) as r:
        datos = r.read()
    md5 = base64.b64encode(hashlib.md5(datos).digest()).decode()
    if md5 != o["md5Hash"] or len(datos) != int(o["size"]):
        sys.exit(f"{nombre}: no coincide con el MD5 de Google ({md5} contra {o['md5Hash']}).")
    parcial = os.path.join(destino, nombre + ".parcial")
    with open(parcial, "wb") as f:
        f.write(datos)
    os.replace(parcial, os.path.join(destino, nombre))
    print(f"  {nombre}: {len(datos)} bytes, MD5 verificado")
PY
  ( cd "$DIR/chromium" && python3 src/v8/tools/builtins-pgo/download_profiles.py download --depot-tools src/third_party/depot_tools --check-v8-revision --quiet ) \
    || falla "Los perfiles de V8 bajados no pasan la comprobación de revisión de Chromium."
  echo "Perfiles PGO de V8 verificados (versión $version)."
}

compilar() {
  comprobar
  [[ -n ${TMUX:-}${STY:-} ]] || aviso "No estás en tmux ni en screen: si se cierra la terminal, la compilación se corta (se puede reanudar corriendo esto de nuevo)."
  mkdir -p "$DIR/automate" "$DIR/registros"
  local automate="$DIR/automate/automate-git.py" registro
  registro="$DIR/registros/compilacion-$(date +%Y%m%d-%H%M%S).log"
  curl -fsSL --retry 3 -o "$automate" "$AUTOMATE_URL"
  if [[ $(sha256_de "$automate") != "$AUTOMATE_SHA256" ]]; then
    falla "automate-git.py de la rama $RAMA cambió (SHA-256 $(sha256_de "$automate")). Revisa el cambio en $automate y actualiza AUTOMATE_SHA256 en este script."
  fi
  export GN_DEFINES="$GN_BASE $GN_CODECS ${SOLH_CEF_GN_EXTRA:-}"
  export CEF_ARCHIVE_FORMAT=tar.bz2
  echo "GN_DEFINES=$GN_DEFINES"
  echo "Registro: $registro"
  # is_official_build=true exige el perfil PGO de Chromium. automate-git.py lo baja con `gclient runhooks`, pero con --no-chromium-history
  # solo corre los hooks cuando el checkout es nuevo: si una corrida anterior se cortó antes (o sin --with-pgo-profiles), el perfil no está,
  # `gn gen` falla y automate-git.py da por buena la fuente («Not building. The source hashes have not changed»). Se corrige una sola vez:
  # se baja el perfil y se fuerza la regeneración. Después no hay nada que forzar y la reanudación normal (ninja continúa) queda como estaba.
  local forzar=() fuente="$DIR/chromium/src" pgo
  pgo=$(cat "$fuente/chrome/build/linux.pgo.txt" 2>/dev/null || true)
  if grep -qs "'checkout_pgo_profiles': False" "$DIR/chromium/.gclient"; then
    aviso "El .gclient quedó de una corrida sin perfiles PGO: se regenera."
    forzar+=(--force-config --force-update)
  fi
  # Con --no-chromium-history automate-git.py no puede pasar de una versión de Chromium a otra: si el checkout no es CHROMIUM_TAG,
  # aborta pidiendo --force-update (que borra chromium/src y lo vuelve a bajar). Antes se guarda el diff local por si hay cambios propios.
  local version_actual=""
  if [[ -f $fuente/chrome/VERSION ]]; then
    version_actual=$(awk -F= '/^(MAJOR|MINOR|BUILD|PATCH)=/{v=v (v?".":"") $2} END{print v}' "$fuente/chrome/VERSION")
  fi
  if [[ -n $version_actual && $version_actual != "$CHROMIUM_TAG" ]]; then
    aviso "Chromium está en $version_actual y CEF pide $CHROMIUM_TAG: se actualiza (se borra y se vuelve a bajar chromium/src)."
    local respaldo="$DIR/respaldo-chromium-$version_actual-$(date +%Y%m%d-%H%M%S).diff"
    git -C "$fuente" diff --binary HEAD >"$respaldo" 2>/dev/null || true
    [[ -s $respaldo ]] && echo "Cambios locales de chromium/src guardados en $respaldo" || rm -f "$respaldo"
    forzar+=(--force-update)
  fi
  if [[ -n $pgo && ! -f $fuente/chrome/build/pgo_profiles/$pgo ]]; then
    aviso "Falta el perfil PGO $pgo: se baja y se vuelve a generar y compilar."
    bajar_perfil_pgo "$pgo" "$fuente/chrome/build/pgo_profiles"
    forzar+=(--force-update)
  fi
  if [[ -f $fuente/v8/include/v8-version.h && ! -f $fuente/v8/tools/builtins-pgo/profiles/x64.profile ]]; then
    aviso "Faltan los perfiles PGO de los builtins de V8: se bajan y se vuelve a compilar."
    bajar_perfiles_v8 "$fuente"
    forzar+=(--force-update)
  fi
  # Si el `gn gen` quedó hecho pero ninja nunca produjo libcef.so, automate-git.py dice «Not building» y no genera la distribución.
  if [[ ! -f $fuente/out/Release_GN_x64/libcef.so ]]; then
    aviso "No hay libcef.so en out/Release_GN_x64: se fuerza la compilación."
    forzar+=(--force-build)
  fi
  # --checkout y --chromium-checkout fijan CEF 158.0.7 y Chromium 158.0.8127.108 (la versión que espera el crate cef del visor).
  # cefsimple en vez de cefclient: con use_sysroot=true cefclient no compila (guía oficial). Solo Release x64 y solo la distribución minimal.
  # --with-pgo-profiles: is_official_build=true activa PGO y GN exige el .profdata; sin esta opción el .gclient queda con
  # checkout_pgo_profiles=False y `gn gen` falla («requested profile ... doesn't exist»).
  python3 "$automate" \
    --download-dir="$DIR" --depot-tools-dir="$DIR/depot_tools" \
    --branch="$RAMA" --checkout="$CEF_COMMIT" --chromium-checkout="refs/tags/$CHROMIUM_TAG" \
    --x64-build --no-debug-build --minimal-distrib-only --no-chromium-history --with-pgo-profiles \
    ${forzar[@]+"${forzar[@]}"} \
    --build-target=cefsimple 2>&1 | tee "$registro"
  guardar_resultado
}

estado() {
  [[ -d $DIR ]] || falla "No hay nada en $DIR todavía."
  echo "Carpeta: $DIR ($(du -sh "$DIR" 2>/dev/null | cut -f1))"
  pgrep -af "automate-git.py|ninja" >/dev/null && echo "Hay una compilación en marcha." || echo "No hay una compilación en marcha."
  local ultimo
  ultimo=$(ls -t "$DIR"/registros/*.log 2>/dev/null | head -n 1 || true)
  [[ -n $ultimo ]] && { echo "--- $ultimo (últimas líneas)"; tail -n 8 "$ultimo"; }
  ls -la "$SALIDA"/*.tar.bz2 2>/dev/null || echo "Todavía no hay resultado en cef-propio/."
}

# Heurística: la compilación SIN códecs lleva compilado el aviso «Proprietary codecs not enabled in this Chromium build» (el libcef oficial lo
# tiene); la compilación CON códecs no. No reemplaza la prueba real: reproducir un video H.264 (p. ej. uno de WhatsApp Web) en la Vista web.
verificar() {
  local archivo=${1:-} raiz tmp coincidencias
  [[ -n $archivo ]] || archivo=$(ls -t "$SALIDA"/*.tar.bz2 2>/dev/null | head -n 1 || true)
  [[ -f $archivo ]] || falla "No hay archivo que verificar: pasa la ruta del .tar.bz2."
  raiz=$(basename "$archivo" .tar.bz2) # la carpeta raíz de la distribución se llama como el archivo
  tmp=$(mktemp -d)
  trap 'rm -rf "${tmp:-}"; trap - RETURN' RETURN
  # Se extrae a un archivo y se cuenta (nunca `grep -q` en una tubería con pipefail: grep sale al primer acierto, el resto recibe SIGPIPE y la
  # tubería entera falla, lo que daría un resultado al revés). Si la extracción falla, `set -e` corta aquí en vez de dar un falso «con códecs».
  tar -xjf "$archivo" -C "$tmp" "$raiz/Release/libcef.so"
  [[ -s $tmp/$raiz/Release/libcef.so ]] || falla "No pude extraer libcef.so de $archivo."
  coincidencias=$(strings -n 8 "$tmp/$raiz/Release/libcef.so" | grep -c "$AVISO_SIN_CODECS" || true)
  if (( coincidencias > 0 )); then
    aviso "$(basename "$archivo"): parece SIN códecs propietarios (trae el aviso «$AVISO_SIN_CODECS»)."
    return 1
  fi
  echo "$(basename "$archivo"): parece CON códecs propietarios (no trae el aviso «$AVISO_SIN_CODECS»). Confírmalo reproduciendo un video H.264."
}

# ---- Máquina de SOLH: deja el CEF compilado listo para publicar (necesita so/solh-cef junto a este script) ----
REPO_CEF="$AQUI/solh-cef"

# Las bibliotecas del sistema que necesita libcef.so (readelf, como en «Actualizar CEF» del README de solh-cef) y el paquete de cada una (dpkg -S),
# comparadas con `depende` de paquete.json. Lo que ya viaja dentro de arbol/ (libvulkan, SwiftShader) no cuenta. Devuelve 1 si falta algún paquete.
depende() {
  local arbol="$REPO_CEF/arbol" pj="$REPO_CEF/paquete.json" ldc lib ruta pq h nuevos=() sinpaquete=()
  [[ -f $arbol/libcef.so ]] || falla "No hay $arbol/libcef.so: corre antes integrar (o solh-cef/preparar.sh)."
  for h in readelf dpkg; do command -v "$h" >/dev/null || falla "Falta $h."; done
  ldc=$(command -v ldconfig || echo /sbin/ldconfig)
  local declarados necesarias bibliotecas duenos
  declarados=$(sed -n 's/^ *"depende": *\[\(.*\)\].*$/\1/p' "$pj" | tr -d '" ' | tr ',' '\n')
  necesarias=$(LC_ALL=C readelf -d "$arbol/libcef.so" "$arbol/libvk_swiftshader.so" | sed -n 's/.*(NEEDED).*\[\(.*\)\]$/\1/p' | sort -u)
  # La salida de ldconfig y de dpkg se guarda entera antes de filtrarla: con pipefail, un `awk`/`head` que cierra la tubería antes de tiempo hace
  # fallar a quien escribe (SIGPIPE, código 141) y daría un resultado al revés.
  bibliotecas=$("$ldc" -p)
  while IFS= read -r lib; do
    [[ -n $lib && ! -e $arbol/$lib ]] || continue
    ruta=$(awk -v l="$lib" '$1 == l { print $NF; exit }' <<<"$bibliotecas")
    pq=
    if [[ -n $ruta ]]; then
      duenos=$(dpkg -S "$(readlink -f "$ruta")" 2>/dev/null || true)
      pq=$(cut -d: -f1 <<<"${duenos%%$'\n'*}")
    fi
    if [[ -z $pq ]]; then sinpaquete+=("$lib"); continue; fi
    grep -qxF "$pq" <<<"$declarados" || nuevos+=("$pq ($lib)")
  done <<<"$necesarias"
  (( ${#sinpaquete[@]} == 0 )) || aviso "No pude saber de qué paquete es: ${sinpaquete[*]}"
  if (( ${#nuevos[@]} )); then
    aviso "Faltan en depende de paquete.json: ${nuevos[*]}"
    return 1
  fi
  echo "depende de paquete.json cubre las bibliotecas de libcef.so."
}

# Pasos 1 a 3 de «Empaquetar el resultado»: comprueba la copia, ajusta paquete.json, arma arbol/, revisa depende y construye el .deb.
# La versión NO se sube aquí: construir-deb.sh y publicar.sh la suben solos. Probar el visor con el .deb queda para una persona.
integrar() {
  [[ -f $REPO_CEF/paquete.json && -x $REPO_CEF/preparar.sh ]] || falla "integrar se corre en la máquina de SOLH: aquí no está solh-cef/ junto a este script."
  local archivo=${1:-} esperado=${2:-} sha lado destino r pj="$REPO_CEF/paquete.json" deb
  [[ -n $archivo ]] || archivo=$(ls -t "$SALIDA"/*_linux64_minimal.tar.bz2 2>/dev/null | head -n 1 || true)
  [[ -f $archivo && -f $archivo.sha256 ]] || falla "Faltan el .tar.bz2 y su .sha256 en $SALIDA (cópialos desde la otra máquina) o pasa la ruta del archivo."
  # 1. La copia llegó entera: el .sha256 de al lado detecta un archivo dañado, y el hash que mostró la otra máquina detecta que sea el mismo.
  sha=$(sha256_de "$archivo"); lado=$(cut -d' ' -f1 "$archivo.sha256")
  [[ $sha == "$lado" ]] || falla "El SHA-256 de $archivo no coincide con su .sha256: copia dañada. Vuelve a copiarlo."
  echo "SHA-256: $sha"
  if [[ -n $esperado ]]; then
    [[ ${esperado,,} == "$sha" ]] || falla "No coincide con el SHA-256 esperado ($esperado)."
    echo "Coincide con el SHA-256 esperado."
  elif [[ -t 0 ]]; then
    read -r -p "¿Es el mismo SHA-256 que mostró la otra máquina al terminar? [s/N] " r
    [[ $r == [sS] ]] || falla "Cancelado: no se tocó nada."
  else
    falla "Sin terminal: pasa el SHA-256 de la otra máquina como segundo argumento."
  fi
  verificar "$archivo" || falla "Ese CEF no trae códecs propietarios: no se integra."
  mkdir -p "$REPO_CEF/cef-propio"
  destino="$REPO_CEF/cef-propio/$(basename "$archivo")"
  [[ $archivo -ef $destino ]] || cp -f "$archivo" "$archivo.sha256" "$REPO_CEF/cef-propio/"
  # 2. detalle de paquete.json (idempotente: solo cambia el texto de la distribución oficial). `version` no se toca: la sube construir-deb.sh.
  if grep -q 'la distribución minimal oficial sin símbolos' "$pj"; then
    sed -i 's/la distribución minimal oficial sin símbolos/la distribución minimal compilada por SOLH con H.264 y AAC (códecs propietarios), sin símbolos/' "$pj"
    echo "paquete.json: detalle actualizado."
  fi
  # arbol/ desde la distribución propia, y `depende` antes de construir: un paquete con dependencias de menos no se instala bien en los equipos.
  ( cd "$REPO_CEF" && SOLH_CEF_PROPIO="$destino" ./preparar.sh )
  depende || falla "Agrega esos paquetes a depende en solh-cef/paquete.json y vuelve a correr integrar."
  # 3. el .deb (construir-deb.sh sube la versión sola y arma también solh-base, que pide la versión exacta de solh-cef).
  ( cd "$AQUI" && ./construir-deb.sh cef )
  deb=$(ls -t "$AQUI"/dist/pool/main/s/solh-cef/solh-cef_*.deb 2>/dev/null | head -n 1 || true)
  echo
  echo "Listo para probar. Falta lo que solo puede hacer una persona:"
  echo "  1) sudo apt install ${deb:-<dist/pool/main/s/solh-cef/solh-cef_*.deb>}"
  echo "  2) abrir el visor y reproducir un video H.264 de WhatsApp Web (es la prueba real: verificar solo es heurística)."
  echo "Si el video se ve y se oye:  ./publicar.sh cef base   (publica para todos los equipos)."
  echo "Antes de publicar, Legales tiene que validar las licencias de H.264/AAC (ver solh-cef/README.md)."
}

case "${1:-}" in
  comprobar) comprobar ;;
  dependencias) dependencias ;;
  compilar) compilar ;;
  todo) comprobar; dependencias; compilar ;;
  estado) estado ;;
  verificar) verificar "${2:-}" ;;
  integrar) integrar "${2:-}" "${3:-}" ;;
  depende) depende ;;
  *) sed -n '2,/^set -E/{/^set -E/!p}' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 1 ;;
esac
