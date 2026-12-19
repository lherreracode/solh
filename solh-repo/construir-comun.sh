#!/usr/bin/env bash
# Lo común de todos los construir-deb.sh: no se ejecuta directo. Cada proyecto define AQUI (su carpeta) y lo carga con «source».
# Opcional: la función comprobaciones_del_proyecto, que corre antes de tocar nada.
# Genera el paquete .deb de este proyecto (el nombre sale de paquete.json) y deja TODO lo necesario para publicarlo, junto, en ../dist/ (el repositorio apt completo y firmado).
#   ./construir-deb.sh                  sube la versión, compila, arma el .deb, regenera y firma los índices y verifica. Después se sube TODO dist/ por FTP.
#   ./construir-deb.sh --publicar       además lo sube por rsync/SSH (ver publicar.conf) y comprueba lo publicado
#   ./construir-deb.sh --publicar --simular    muestra qué subiría por rsync, sin subir nada
#   ./construir-deb.sh --paquete transicion    solo en proyectos con paquete-transicion.json (solh-oficina)
# La versión SUBE SOLA en cada ejecución (1.0.0 → 1.0.1) en paquete.json, manifiesto.json, Cargo.toml y Cargo.lock, para que apt siempre vea una actualización.
#   --sin-subir-version   arma con la versión actual, sin cambiarla      --version X.Y.Z   fija esa versión en vez de subir el último número
# Antes de indexar borra de dist/pool las versiones viejas y deja las 3 más nuevas de cada paquete:  --conservar N  cambia el número,  --no-limpiar  no borra nada.
# dist/ es la raíz del repositorio y se comparte con los demás proyectos de SOLH (cambiable con SOLH_DIST). Necesita cargo, dpkg-deb, apt-ftparchive, gpg y la clave de
# ../solh-repo (solh-repo clave-crear); con --publicar además rsync, curl y un publicar.conf (copiá publicar.conf.ejemplo).
set -Eeuo pipefail
: "${AQUI:?construir-comun.sh se carga desde el construir-deb.sh de un proyecto}"
REPO=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
REPO_BIN="$REPO/target/release/solh-repo"
# Todo lo que se publica queda junto, fuera de los proyectos: /var/www/html/SO/dist/ (la raíz del repositorio apt).
mkdir -p "${SOLH_DIST:-"$REPO/../dist"}"
DIST=$(cd "${SOLH_DIST:-"$REPO/../dist"}" && pwd)
export SOLH_REPO_DIR="$DIST"
PUBLICAR=false SIMULAR=false SUBIR=true NUEVA= CONSERVAR=3 CONFIG=paquete.json
while (( $# )); do
  a=$1; shift
  case $a in
    --sin-subir-version) SUBIR=false ;;
    --version) NUEVA=${1:-}; [[ -n $NUEVA ]] || { echo "--version necesita un valor (X.Y.Z)." >&2; exit 2; }; shift ;;
    --conservar) CONSERVAR=${1:-}; [[ $CONSERVAR =~ ^[1-9][0-9]*$ ]] || { echo "--conservar necesita un número entero mayor que 0." >&2; exit 2; }; shift ;;
    --no-limpiar) CONSERVAR=0 ;;
    --paquete)
      [[ ${1:-} == transicion && -f $AQUI/paquete-transicion.json ]] || { echo "--paquete solo admite transicion, en un proyecto con paquete-transicion.json." >&2; exit 2; }
      CONFIG=paquete-transicion.json; shift ;;
    --repositorio) ;;   # ya es lo normal; se acepta por compatibilidad
    --publicar) PUBLICAR=true ;;
    --simular) SIMULAR=true ;;
    -h|--help) sed -n '4,13p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "Opción desconocida: $a (usar --help)" >&2; exit 2 ;;
  esac
done
$SIMULAR && ! $PUBLICAR && { echo "--simular solo tiene sentido con --publicar." >&2; exit 2; }
for h in cargo dpkg-deb apt-ftparchive gpg; do command -v "$h" >/dev/null || { echo "Falta $h." >&2; exit 1; }; done

# ---------------------------------------------------------------- comprobaciones previas (antes de tocar nada)
if declare -F comprobaciones_del_proyecto >/dev/null; then comprobaciones_del_proyecto; fi
GNUPG=${SOLH_REPO_GNUPG:-"$REPO/gnupg"}   # la clave de firma vive dentro de solh-repo/ (no se versiona)
export SOLH_REPO_GNUPG="$GNUPG"
if ! gpg --homedir "$GNUPG" --batch --list-secret-keys 2>/dev/null | grep -q '^sec'; then
  echo "No hay clave de firma en $GNUPG: primero $REPO_BIN clave-crear (ver el README de solh-repo)." >&2
  exit 1
fi
if $PUBLICAR; then
  for h in rsync curl sha256sum; do command -v "$h" >/dev/null || { echo "Falta $h (necesario para --publicar)." >&2; exit 1; }; done
  CONF=${SOLH_PUBLICAR_CONF:-"$AQUI/publicar.conf"}
  [[ -f "$CONF" ]] || { echo "Falta $CONF: copiá publicar.conf.ejemplo a publicar.conf y completalo con los datos del servidor." >&2; exit 1; }
  # shellcheck disable=SC1090
  source "$CONF"
  : "${PUBLICAR_DESTINO:?Falta PUBLICAR_DESTINO en $CONF (usuario@host:/ruta/ o una carpeta local)}"
  : "${PUBLICAR_URL:?Falta PUBLICAR_URL en $CONF (https://solh.miraquehay.com/)}"
  PUBLICAR_DESTINO=${PUBLICAR_DESTINO%/}/
  PUBLICAR_URL=${PUBLICAR_URL%/}/
  RSYNC=(rsync -rltv --chmod=Du=rwx,Dgo=rx,Fu=rw,Fgo=r)
  $SIMULAR && RSYNC+=(-n)
  if [[ $PUBLICAR_DESTINO == *:* ]]; then   # remoto: por SSH, sin preguntar nada y solo con la clave indicada
    SSH=(ssh -o BatchMode=yes -o StrictHostKeyChecking=yes -p "${PUBLICAR_PUERTO:-22}")
    [[ -n ${PUBLICAR_CLAVE:-} ]] && SSH+=(-i "${PUBLICAR_CLAVE/#\~/$HOME}" -o IdentitiesOnly=yes)
    RSYNC+=(-e "${SSH[*]}")
  else
    mkdir -p "$PUBLICAR_DESTINO"
  fi
fi

# ---------------------------------------------------------------- herramienta del repositorio
if [[ ! -x "$REPO_BIN" || -n $(find "$REPO/src" "$REPO/Cargo.toml" -newer "$REPO_BIN" 2>/dev/null | head -n 1) ]]; then
  echo "Compilando solh-repo…"
  cargo build --release --quiet --manifest-path "$REPO/Cargo.toml"
fi

# ---------------------------------------------------------------- versión
# paquete.json manda; manifiesto*.json, Cargo.toml y Cargo.lock se mantienen iguales. Si el build falla, todo vuelve a como estaba.
# Hay proyectos sin código (solo interfaz y manifiestos): Cargo.toml/Cargo.lock cuentan solo si existen.
# El paquete de transición lleva su propia versión: no toca manifiestos ni Cargo.
ARCHIVOS_VERSION=("$AQUI/$CONFIG")
if [[ $CONFIG == paquete.json ]]; then
  for f in "$AQUI"/manifiesto*.json "$AQUI/Cargo.toml" "$AQUI/Cargo.lock"; do [[ -f $f ]] && ARCHIVOS_VERSION+=("$f"); done
fi
NOMBRE=$(sed -n 's/^ *"paquete": *"\([^"]*\)".*$/\1/p' "$AQUI/$CONFIG" | head -n 1)
[[ -n $NOMBRE ]] || { echo "Falta el campo «paquete» en $CONFIG." >&2; exit 1; }
VERSION=$(sed -n 's/^ *"version": *"\([^"]*\)".*$/\1/p' "$AQUI/$CONFIG" | head -n 1)
[[ $VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "La versión de $CONFIG («$VERSION») debe ser X.Y.Z." >&2; exit 1; }
# Siguiente versión X.Y.Z: sube el último número; al pasar de 29 pone 0 y sube el anterior (1.4.29 → 1.5.0, 1.29.29 → 2.0.0).
version_siguiente() {
  local mayor menor parche; IFS=. read -r mayor menor parche <<<"$1"
  parche=$((parche + 1))
  if (( parche > 29 )); then parche=0; menor=$((menor + 1)); fi
  if (( menor > 29 )); then menor=0; mayor=$((mayor + 1)); fi
  echo "$mayor.$menor.$parche"
}
if [[ -n $NUEVA ]]; then
  [[ $NUEVA =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "La versión debe ser X.Y.Z (recibí «$NUEVA»)." >&2; exit 2; }
elif $SUBIR; then
  NUEVA=$(version_siguiente "$VERSION")
else
  NUEVA=$VERSION
fi
RESPALDO=$(mktemp -d)
for f in "${ARCHIVOS_VERSION[@]}"; do cp -p "$f" "$RESPALDO/$(basename "$f")"; done
al_salir() {
  local codigo=$?
  if (( codigo != 0 )) && [[ $NUEVA != "$VERSION" ]]; then
    for f in "${ARCHIVOS_VERSION[@]}"; do cp -p "$RESPALDO/$(basename "$f")" "$f"; done
    echo "El build no terminó: se restauró la versión $VERSION." >&2
  fi
  rm -rf "$RESPALDO"
}
trap al_salir EXIT
if [[ $NUEVA != "$VERSION" ]]; then
  # paquete.json y los manifiesto*.json que existan (solh/base no tiene ninguno)
  for f in "${ARCHIVOS_VERSION[@]}"; do [[ $f == *.json ]] && sed -i "s/^\( *\"version\": *\"\)$VERSION\"/\1$NUEVA\"/" "$f"; done
  if [[ $CONFIG == paquete.json && -f $AQUI/Cargo.toml ]]; then
    sed -i "0,/^version = \"$VERSION\"/s//version = \"$NUEVA\"/" "$AQUI/Cargo.toml"
  fi
  # En Cargo.lock solo cambia la versión del propio crate (la línea que sigue a su «name = »), que no siempre se llama como el paquete.
  if [[ $CONFIG == paquete.json && -f $AQUI/Cargo.lock ]]; then
  CRATE=$(sed -n 's/^name = "\([^"]*\)".*$/\1/p' "$AQUI/Cargo.toml" | head -n 1)
  awk -v n="$NUEVA" -v v="$VERSION" -v p="$CRATE" '{ if (previo == "name = \"" p "\"" && $0 == "version = \"" v "\"") $0 = "version = \"" n "\""; print; previo = $0 }' "$AQUI/Cargo.lock" > "$RESPALDO/lock.nuevo"
  cp "$RESPALDO/lock.nuevo" "$AQUI/Cargo.lock"
  fi
  echo "Versión: $VERSION → $NUEVA"
else
  echo "Versión: $VERSION (sin cambios)"
fi

# ---------------------------------------------------------------- .deb → dist/pool, índices firmados y verificación
# Algunos proyectos (solh/base) arman sus archivos antes de empaquetar: preparar.sh recibe la versión final.
if [[ -x "$AQUI/preparar.sh" ]]; then echo; echo "== Preparando archivos"; "$AQUI/preparar.sh" "$NUEVA"; fi

echo; echo "== Armando el repositorio en $DIST"
OPCIONES=(); [[ $CONFIG == paquete.json ]] || OPCIONES=(--paquete "$CONFIG")
SALIDA=$("$REPO_BIN" construir "$AQUI" "${OPCIONES[@]}" | grep -v '^Ahora: solh-repo' | tee /dev/stderr | sed -n 's/^Paquete listo: //p')
[[ -f "$SALIDA" ]] || { echo "No se generó el .deb." >&2; exit 1; }
echo
dpkg-deb -I "$SALIDA" | sed -n '1,/^ Description:/p'
echo
(( CONSERVAR > 0 )) && "$REPO_BIN" limpiar --conservar "$CONSERVAR"
"$REPO_BIN" indice | grep -v '^Subí esa carpeta'
"$REPO_BIN" verificar

echo; echo "== Contenido de dist/ (esto es lo que se sube, todo junto)"
( cd "$DIST" && find . -type f | sort | while read -r f; do printf '  %-70s %s\n' "${f#./}" "$(du -h "$f" | cut -f1)"; done )
$PUBLICAR || {
  cat <<TEXTO

Listo. Para publicar por FTP, subí TODO el contenido de:
    $DIST/
a la raíz web de https://solh.miraquehay.com/ , en este orden (así ningún cliente ve un índice que apunta a un .deb que todavía no está):
    1) la carpeta pool/        2) la carpeta dists/        3) solh.gpg y solh.asc
Sobrescribí lo que ya exista; no borres las versiones viejas de pool/. Después, comprobá:
    curl -sI https://solh.miraquehay.com/dists/trixie/InRelease      (debe dar 200)
TEXTO
  exit 0
}

# ---------------------------------------------------------------- subir por rsync (opcional)
# Solo se sube lo público y en un orden que nunca deja a un cliente con un índice que apunta a un .deb que todavía no está:
#   1) pool/ (sin borrar: las versiones viejas se conservan)  2) los índices Packages*  3) Release, Release.gpg y al final InRelease  4) las claves públicas.
cd "$DIST"
[[ -f solh.gpg && -d pool && -d dists/trixie ]] || { echo "El repositorio local está incompleto." >&2; exit 1; }
$SIMULAR && echo && echo "== SIMULACIÓN: no se sube nada (rsync -n)"
echo; echo "== Subiendo a ${PUBLICAR_DESTINO}"
# -R conserva la ruta relativa: crea pool/ y dists/trixie/… en el destino aunque todavía no existan.
"${RSYNC[@]}" -R pool/ "${PUBLICAR_DESTINO}"
"${RSYNC[@]}" -R --delete dists/trixie/main/ "${PUBLICAR_DESTINO}"
"${RSYNC[@]}" -R dists/trixie/Release "${PUBLICAR_DESTINO}"
"${RSYNC[@]}" -R dists/trixie/Release.gpg "${PUBLICAR_DESTINO}"
"${RSYNC[@]}" -R dists/trixie/InRelease "${PUBLICAR_DESTINO}"
"${RSYNC[@]}" solh.gpg solh.asc "${PUBLICAR_DESTINO}"
if $SIMULAR; then echo; echo "Simulación terminada: no se subió nada."; exit 0; fi

# ---------------------------------------------------------------- comprobar lo publicado (lo que ve un cliente, por HTTP)
echo; echo "== Comprobando ${PUBLICAR_URL}"
suma_local() { sha256sum "$1" | cut -d' ' -f1; }
suma_remota() { curl -fsS --max-time 60 "${PUBLICAR_URL}$1" | sha256sum | cut -d' ' -f1; }
FALLOS=0
for f in dists/trixie/InRelease dists/trixie/Release dists/trixie/Release.gpg solh.gpg solh.asc; do
  if [[ $(suma_local "$f") == $(suma_remota "$f" 2>/dev/null || echo x) ]]; then echo "✔ $f coincide"; else echo "✘ $f NO coincide con lo publicado" >&2; FALLOS=$((FALLOS+1)); fi
done
# Cada .deb del índice se puede descargar y es el mismo archivo
while read -r ruta; do
  if [[ $(suma_local "$ruta") == $(suma_remota "$ruta" 2>/dev/null || echo x) ]]; then echo "✔ $ruta"; else echo "✘ $ruta NO coincide con lo publicado" >&2; FALLOS=$((FALLOS+1)); fi
done < <(find pool -name '*.deb' | sort)
if ((FALLOS)); then echo "Hay $FALLOS archivo(s) que no coinciden: revisá el servidor (¿caché, CDN o permisos?)." >&2; exit 1; fi
echo; echo "Publicado y verificado en ${PUBLICAR_URL}"
