#!/usr/bin/env bash
# Deja en base/stage/ todo lo que lleva el paquete solh-base, con la versión que recibe como argumento (la misma de paquete.json).
# Lo llama construir-deb.sh (publicar) y ../construir-base-deb.sh --solo-deb (imagen). Con SOLH_SIN_COMPILAR=1 no compila solhd, solh-sesion ni solh-visor (ya están hechos).
set -euo pipefail
AQUI=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
SOLH=$(cd "$AQUI/.." && pwd)
VERSION=${1:?Falta la versión}
ARQ=${SOLH_ARCH:-$(dpkg --print-architecture)}
# El visor se compila contra CEF: cef-rs lo busca en CEF_PATH y, si falta, lo baja ahí. Necesita cmake y ninja.
export CEF_PATH=${CEF_PATH:-$HOME/.local/share/cef}
if [[ ${SOLH_SIN_COMPILAR:-0} != 1 ]]; then
  for c in solhd sesion visor comun editor docker; do cargo build --release --quiet --manifest-path "$SOLH/$c/Cargo.toml"; done
fi
# Lan Mouse (GPL-3.0, de terceros): mouse y teclado compartidos de Ajustes → Equipos enlazados. Fijado a una etiqueta y a su commit; se compila
# sin la interfaz GTK, solo con lo que usa SOLH en labwc (captura por layer-shell, emulación por virtual-pointer/virtual-keyboard). Su fuente
# viaja en el paquete (/usr/share/doc/solh-base/lan-mouse/), con el parche que se le aplica. Actualizarlo es cambiar las dos variables y probar Equipos enlazados en dos PCs.
LAN_MOUSE_VERSION=v0.11.0
LAN_MOUSE_COMMIT=0d2190e787db9e482e17d4c16fb7c00ef4841bcb
LAN_MOUSE=${SOLH_CACHE:-$SOLH/../cache}/lan-mouse-$LAN_MOUSE_VERSION
if [[ ${SOLH_SIN_COMPILAR:-0} != 1 ]]; then
  [[ -d $LAN_MOUSE/.git ]] || git clone --quiet --depth 1 --branch "$LAN_MOUSE_VERSION" https://github.com/feschber/lan-mouse "$LAN_MOUSE"
fi
[[ $(git -C "$LAN_MOUSE" rev-parse HEAD 2>/dev/null) == "$LAN_MOUSE_COMMIT" ]] || { echo "La fuente de Lan Mouse en $LAN_MOUSE no es el commit $LAN_MOUSE_COMMIT de $LAN_MOUSE_VERSION: bórrala y vuelve a construir." >&2; exit 1; }
# v0.11.0 no verifica el certificado del equipo al que manda mouse y teclado: se aplica el arreglo de upstream (PR #533), adaptado. El clon vuelve
# a su estado original antes de aplicarlo, así el resultado es siempre el mismo aunque la caché ya se haya usado.
# Segundo parche: al pasar el puntero de una PC a la otra, aparece en el borde por el que se cruzó y a la misma altura (v0.11.0 lo deja donde estaba).
# Se aplican en este orden.
LAN_MOUSE_PARCHES=(verificar-par entrar-en-el-borde)
# El árbol de git del resultado esperado (la versión fijada con el parche) y el del estado actual de la copia, con índices temporales: no se toca el
# índice de la copia. Si son iguales no se restaura ni se parchea de nuevo: así los archivos conservan su fecha y `cargo` no recompila Lan Mouse en cada
# publicación. Si difieren (copia nueva o tocada a mano), se restaura y se parchea, y el resultado es siempre el mismo.
arbol_de_lan_mouse() {  # $1: «parche» (HEAD + parche) o «copia» (los archivos versionados tal como están)
  local indice; indice=$(mktemp -u)
  GIT_INDEX_FILE=$indice git -C "$LAN_MOUSE" read-tree HEAD
  if [[ $1 == parche ]]; then for parche in "${LAN_MOUSE_PARCHES[@]}"; do GIT_INDEX_FILE=$indice git -C "$LAN_MOUSE" apply --cached "$AQUI/parches/lan-mouse-$LAN_MOUSE_VERSION-$parche.patch"; done; else GIT_INDEX_FILE=$indice git -C "$LAN_MOUSE" add -u; fi
  GIT_INDEX_FILE=$indice git -C "$LAN_MOUSE" write-tree
  rm -f "$indice"
}
if [[ ${SOLH_SIN_COMPILAR:-0} != 1 ]]; then
  if [[ $(arbol_de_lan_mouse copia) != "$(arbol_de_lan_mouse parche)" ]]; then
    git -C "$LAN_MOUSE" checkout --quiet -- .
    for parche in "${LAN_MOUSE_PARCHES[@]}"; do git -C "$LAN_MOUSE" apply "$AQUI/parches/lan-mouse-$LAN_MOUSE_VERSION-$parche.patch"; done
  fi
  # Es código de terceros fijado a una versión: sin GTK le sobra una función (`start_service`) y rustc avisa en cada compilación. Se ocultan sus avisos
  # (`--cap-lints allow`); los de SOLH no se tocan.
  RUSTFLAGS="${RUSTFLAGS:-} --cap-lints allow" cargo build --release --quiet --locked --no-default-features --features layer_shell_capture,wlroots_emulation --manifest-path "$LAN_MOUSE/Cargo.toml"
fi
[[ -x $LAN_MOUSE/target/release/lan-mouse ]] || { echo "Falta Lan Mouse compilado en $LAN_MOUSE/target/release/lan-mouse." >&2; exit 1; }
[[ -x $SOLH/solhd/target/release/solhd && -x $SOLH/sesion/target/release/solh-sesion && -x $SOLH/sesion/target/release/solh-admin && -x $SOLH/visor/target/release/solh-visor && -x $SOLH/comun/target/release/empaquetar-shell && -x $SOLH/editor/target/release/solh-editor && -x $SOLH/docker/target/release/solh-docker ]] || { echo 'Faltan solhd, solh-sesion, solh-admin, solh-visor, empaquetar-shell o los servicios del Editor y Docker compilados (el visor necesita cmake y ninja-build).' >&2; exit 1; }
# solh-base pide exactamente la versión de solh-cef con la que se publica: el crate `cef` del visor y libcef.so van juntos.
CEF_VERSION=$(sed -n 's/^ *"version": *"\([^"]*\)".*$/\1/p' "$SOLH/../solh-cef/paquete.json" | head -n 1)
[[ $CEF_VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo 'No se pudo leer la versión de ../solh-cef/paquete.json.' >&2; exit 1; }
sed -i "s/\"solh-cef[^\"]*\"/\"solh-cef (= $CEF_VERSION)\"/" "$AQUI/paquete.json"
rm -rf "$AQUI/stage"
install -d "$AQUI/stage/xdg" "$AQUI/stage/aplicaciones" "$AQUI/stage/bin" "$AQUI/stage/shell" "$AQUI/stage/tienda" "$AQUI/stage/tema" "$AQUI/stage/labwc" "$AQUI/stage/pam" "$AQUI/stage/acceso" "$AQUI/stage/apps"
install -m755 "$SOLH/solhd/target/release/solhd" "$AQUI/stage/bin/solhd"
install -m755 "$SOLH/sesion/target/release/solh-sesion" "$AQUI/stage/bin/solh-sesion"
# Lo que corre como root (Tienda, drivers, impresoras, instalador, initramfs, partición EFI): un binario aparte, el único de SOLH en sudoers.
install -m755 "$SOLH/sesion/target/release/solh-admin" "$AQUI/stage/bin/solh-admin"
install -m755 "$SOLH/visor/target/release/solh-visor" "$AQUI/stage/bin/solh-visor"
install -m755 "$LAN_MOUSE/target/release/lan-mouse" "$AQUI/stage/bin/lan-mouse"
install -d "$AQUI/stage/lan-mouse"
install -m644 "$LAN_MOUSE/LICENSE" "$AQUI/stage/lan-mouse/LICENSE"
git -C "$LAN_MOUSE" archive --format=tar.gz --prefix="lan-mouse-$LAN_MOUSE_VERSION/" -o "$AQUI/stage/lan-mouse/fuente.tar.gz" HEAD
for parche in "${LAN_MOUSE_PARCHES[@]}"; do install -m644 "$AQUI/parches/lan-mouse-$LAN_MOUSE_VERSION-$parche.patch" "$AQUI/stage/lan-mouse/$parche.patch"; done
# Editor y Docker vienen con el núcleo: cada uno es un servicio aparte (solhd lo arranca al primer uso) y un manifiesto en /usr/share/solh/apps/.
for c in editor docker; do install -m755 "$SOLH/$c/target/release/solh-$c" "$AQUI/stage/bin/solh-$c"; install -m644 "$SOLH/profiles/kiosk/apps/$c.json" "$AQUI/stage/apps/$c.json"; done
# Asociaciones de xdg-open y lanzador del Navegador SOLH.
install -m644 "$SOLH/profiles/kiosk/mimeapps.list" "$AQUI/stage/xdg/mimeapps.list"
install -m644 "$SOLH/profiles/kiosk/ar.com.solh.Navegador.desktop" "$AQUI/stage/aplicaciones/"
install -m644 "$SOLH/profiles/kiosk/ar.com.solh.ArchivoLocal.desktop" "$AQUI/stage/aplicaciones/"
cp -r "$SOLH"/profiles/kiosk/shell/. "$AQUI/stage/shell/"
# Los CSS enlazados se concatenan en una sola petición (solo dentro del paquete; el modo --dev sigue leyendo el shell suelto).
"$SOLH/comun/target/release/empaquetar-shell" "$AQUI/stage/shell"
find "$AQUI/stage/shell" -type d -exec chmod 755 {} + -o -type f -exec chmod 644 {} +
install -m644 "$SOLH/profiles/kiosk/tienda/catalogo.json" "$AQUI/stage/tienda/catalogo.json"
# Configuración de labwc (la sesión gráfica): `labwc -C /etc/solh/labwc`. El tema de ventanas va en /usr/share/themes/SOLH/openbox-3 (labwc usa el formato de Openbox).
install -m644 "$SOLH"/profiles/kiosk/labwc/{rc.xml,themerc-override} "$AQUI/stage/labwc/"
install -m644 "$SOLH"/profiles/kiosk/labwc/tema/* "$AQUI/stage/tema/"
# Actualizaciones de seguridad automáticas (las activa el postinst).
install -Dm644 "$SOLH/profiles/kiosk/apt/52solh-actualizaciones" "$AQUI/stage/apt/52solh-actualizaciones"
# Cortafuegos: las reglas y el ajuste de nftables.service que las carga (lo activa el postinst).
install -Dm644 -t "$AQUI/stage/firewall" "$SOLH"/profiles/kiosk/firewall/{nftables.conf,nftables.service.conf,90-solh-endurecer.conf}
# /var/tmp se vacía en cada arranque (/tmp ya es tmpfs): reemplaza el tmp.conf de systemd.
install -Dm644 "$SOLH/profiles/kiosk/tmpfiles/tmp.conf" "$AQUI/stage/tmpfiles/tmp.conf"
# Wi-Fi sin ahorro de energía (los equipos enlazados pierden paquetes con él).
install -Dm644 "$SOLH/profiles/kiosk/networkmanager/90-solh-wifi.conf" "$AQUI/stage/networkmanager/90-solh-wifi.conf"
# Perfil de energía según el cargador (udev).
install -Dm644 "$SOLH/profiles/kiosk/energia/90-solh-energia.rules" "$AQUI/stage/energia/90-solh-energia.rules"
# Servicio PAM propio para la pantalla de acceso y el bloqueo.
install -m644 "$SOLH/profiles/kiosk/pam/solh" "$AQUI/stage/pam/solh"
install -m644 "$SOLH/profiles/kiosk/acceso/fondo.png" \
  "$SOLH/profiles/kiosk/acceso/avatar.png" "$SOLH/profiles/kiosk/acceso/avatar-limpio.png" "$AQUI/stage/acceso/"
printf '%s\n' "$VERSION" > "$AQUI/stage/version"
# Screen sharing always asks the user to choose a monitor through the Wayland portal.
install -Dm644 -t "$AQUI/stage/portals" "$SOLH/profiles/kiosk/portals/solh-portals.conf" "$SOLH/profiles/kiosk/portals/SOLH"
install -Dm755 "$SOLH/profiles/kiosk/portals/solh-screen-chooser" "$AQUI/stage/portals/solh-screen-chooser"
# PATH de las herramientas para agentes instaladas como el usuario (OpenSpec, REA, Gentle AI…): la Terminal las encuentra sin configurar nada.
install -Dm644 "$SOLH/profiles/kiosk/solh-agentes.sh" "$AQUI/stage/profile.d/solh-agentes.sh"
# Docker sin root (rootless): unidades de usuario de systemd (el socket arranca el motor bajo demanda) y DOCKER_HOST para la sesión y los servicios de usuario.
install -Dm644 -t "$AQUI/stage/systemd-user" "$SOLH"/profiles/kiosk/docker/docker-rootless.{socket,service} "$SOLH/profiles/kiosk/docker/docker-rootless-proxy.service"
install -Dm644 "$SOLH/profiles/kiosk/docker/solh-docker.sh" "$AQUI/stage/profile.d/solh-docker.sh"
install -Dm644 "$SOLH/profiles/kiosk/docker/60-solh-docker.conf" "$AQUI/stage/environment.d/60-solh-docker.conf"
# Lo único que solhd (usuario solh) puede pedir como root. Van en el paquete, no en la imagen, para que un equipo ya instalado reciba las reglas nuevas al
# actualizar solh-base:
#   - reiniciar la sesión (la Tienda lo pide tras actualizar el núcleo): relanza el inicio de sesión automático de tty1;
#   - solh-admin tienda: revisa cada paquete contra el catálogo y solo ejecuta apt-get (sesion/src/tienda.rs);
#   - solh-admin driver-instalar: solo drivers de su tabla y solo si el hardware los necesita (sesion/src/drivers.rs);
#   - solh-admin impresora: lpinfo/lpadmin/cupsenable con cada argumento validado (sesion/src/impresoras.rs);
#   - solh-admin puertos cerrar: solo cierra en el cortafuegos puertos que abrió «Exponer puertos» (abrirlos pide la contraseña);
#   - solh-admin enlace confirmar|cancelar|carpeta-cerrar|mouse-cerrar|olvidar: confirmar solo sirve con una unión pendiente que abrió `enlace esperar` (pide la contraseña),
#     y solo para una IP de esa red; cancelar, carpeta-cerrar, mouse-cerrar y olvidar solo cierran (sesion/src/enlace.rs). `enlace carpeta IP` y `enlace mouse IP` abren: piden la contraseña;
#   - solh-admin instalar: el instalador del USB en vivo, dos órdenes exactas; se niega a trabajar si el sistema no es el USB en vivo.
# By group, not by name: the installer can give the desktop account another name (sesion/src/instalar.rs), and this file comes with every update.
{
  printf '%%sudo ALL=(root) NOPASSWD: /usr/bin/systemctl restart getty@tty1.service\n'
  printf '%%sudo ALL=(root) NOPASSWD: /usr/local/sbin/solh-admin tienda *, /usr/local/sbin/solh-admin driver-instalar *, /usr/local/sbin/solh-admin impresora *\n'
  printf '%%sudo ALL=(root) NOPASSWD: /usr/local/sbin/solh-admin instalar discos, /usr/local/sbin/solh-admin instalar ejecutar\n'
  printf '%%sudo ALL=(root) NOPASSWD: /usr/local/sbin/solh-admin puertos cerrar *\n'
  printf '%%sudo ALL=(root) NOPASSWD: /usr/local/sbin/solh-admin enlace confirmar *, /usr/local/sbin/solh-admin enlace cancelar, /usr/local/sbin/solh-admin enlace carpeta-cerrar, /usr/local/sbin/solh-admin enlace mouse-cerrar, /usr/local/sbin/solh-admin enlace olvidar\n'
} > "$AQUI/stage/solh-admin.sudoers"
# La arquitectura del paquete es la de lo que se compiló.
sed -i "s/^\( *\"arquitectura\": *\"\)[a-z0-9]*\"/\1$ARQ\"/" "$AQUI/paquete.json"

