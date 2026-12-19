#!/usr/bin/env bash
# Menú interactivo para construir los .deb de SOLH que elijas (sin subir nada al servidor: eso lo hace ./publicar.sh).
#
#   ./construir-deb.sh                    muestra los paquetes con su versión y si cambiaron, y te deja elegir cuáles construir
#   ./construir-deb.sh correo bd          sin menú: construye esos (nombres cortos: discos correo bd vpn winbox juego-corre juego-mundo juego-piloto juegos oficina-motor documentos hojas oficina ia cef base)
# Cualquier opción con -- (--sin-subir-version, --version X.Y.Z, --conservar N…) se pasa a la construcción.
#
# En el menú: números separados por espacios (1 3 5), a = todos, c = solo los que cambiaron, q = salir. Después pregunta si subir el número de versión.
# Por debajo usa ./publicar.sh --sin-subir --si, así que las huellas de «cambió» y las versiones quedan al día y ./publicar.sh sabe qué ya se construyó.
# El resultado queda en dist/ (o SOLH_DIST). Para subirlo al servidor: ./publicar.sh --subir
set -Eeuo pipefail
RAIZ=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
PUBLICAR="$RAIZ/publicar.sh"
[[ -x $PUBLICAR ]] || { echo "Falta $PUBLICAR." >&2; exit 1; }
ORDEN=(discos correo bd vpn winbox juego-corre juego-mundo juego-piloto juegos oficina-motor documentos hojas oficina ia cef base)

# ---------------------------------------------------------------- sin menú: paquetes nombrados en la línea de comandos
NOMBRADOS=(); PASAR=()
for a in "$@"; do
  case "$a" in
    --*) PASAR+=("$a") ;;
    *) NOMBRADOS+=("$a") ;;
  esac
done
if (( ${#NOMBRADOS[@]} )); then
  exec "$PUBLICAR" "${NOMBRADOS[@]}" --si --sin-subir "${PASAR[@]}"
fi
(( ${#PASAR[@]} )) && [[ " ${PASAR[*]} " == *" --version "* ]] && { echo "--version necesita nombrar el paquete: ./construir-deb.sh correo --version 2.0.0" >&2; exit 2; }
[[ -t 0 ]] || { echo "El menú necesita una terminal. Sin ella, nombra los paquetes: ./construir-deb.sh correo bd" >&2; exit 1; }

# ---------------------------------------------------------------- tabla de paquetes
declare -A VERSION ESTADO
while read -r paquete version resto; do
  [[ $paquete == solh-* ]] || continue
  corto=${paquete#solh-}
  VERSION[$corto]=$version
  case "$resto" in
    "sin cambios") ESTADO[$corto]="sin cambios" ;;
    *) ESTADO[$corto]="${resto#se construiría: }" ;;
  esac
done < <("$PUBLICAR" --cambios)

mostrar() {
  echo
  printf '  %-3s %-10s %-10s %s\n' nº paquete versión estado
  local i=1 n
  for n in "${ORDEN[@]}"; do
    printf '  %-3s %-10s %-10s %s\n' "$i" "$n" "${VERSION[$n]:-?}" "${ESTADO[$n]:-?}"
    i=$((i + 1))
  done
  echo
}

while true; do
  mostrar
  read -r -p "¿Qué construir? (números separados por espacios, a = todos, c = los que cambiaron, q = salir): " respuesta || respuesta=q
  respuesta=${respuesta,,}
  ELEGIDOS=()
  case "$respuesta" in
    q|salir|"") echo "Cancelado: no se construyó nada."; exit 0 ;;
    a|todos) ELEGIDOS=("${ORDEN[@]}") ;;
    c|cambiados)
      for n in "${ORDEN[@]}"; do [[ ${ESTADO[$n]:-} != "sin cambios" ]] && ELEGIDOS+=("$n"); done
      (( ${#ELEGIDOS[@]} )) || { echo "Ningún paquete cambió."; continue; } ;;
    *)
      malo=false
      for x in $respuesta; do
        if [[ $x =~ ^[0-9]+$ ]] && (( x >= 1 && x <= ${#ORDEN[@]} )); then ELEGIDOS+=("${ORDEN[$((x - 1))]}")
        elif [[ -n " ${ORDEN[*]} " && " ${ORDEN[*]} " == *" $x "* ]]; then ELEGIDOS+=("$x")   # también vale el nombre corto
        else echo "«$x» no es un número de la lista ni un nombre de paquete."; malo=true; fi
      done
      $malo && continue ;;
  esac
  # sin repetidos y en el orden de construcción de siempre (el núcleo al final)
  UNICOS=(); for n in "${ORDEN[@]}"; do for e in "${ELEGIDOS[@]}"; do [[ $e == "$n" ]] && { UNICOS+=("$n"); break; }; done; done
  ELEGIDOS=("${UNICOS[@]}")
  (( ${#ELEGIDOS[@]} )) || { echo "No elegiste nada."; continue; }
  break
done

# ¿subir el número de versión? (si ya viene --sin-subir-version en la línea de comandos, no se pregunta)
if [[ " ${PASAR[*]:-} " != *" --sin-subir-version "* ]]; then
  read -r -p "¿Subir el número de versión de cada uno (1.0.1 → 1.0.2)? [S/n]: " r || r=n
  r=${r,,}
  [[ $r == n || $r == no ]] && PASAR+=(--sin-subir-version)
fi

echo
echo "Se construirán: ${ELEGIDOS[*]}"
[[ " ${PASAR[*]:-} " == *" --sin-subir-version "* ]] && echo "Con la versión actual (sin subirla)." || echo "Subiendo la versión de cada uno."
read -r -p "¿Continuar? [S/n]: " r || r=n
r=${r,,}
[[ $r == n || $r == no ]] && { echo "Cancelado: no se construyó nada."; exit 0; }
echo

"$PUBLICAR" "${ELEGIDOS[@]}" --si --sin-subir "${PASAR[@]}"
echo
echo "Para subirlo al servidor: ./publicar.sh --subir"
