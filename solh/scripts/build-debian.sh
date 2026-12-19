#!/usr/bin/env bash
# Construye exclusivamente archivos dentro de un directorio temporal y la salida indicada.
set -Eeuo pipefail
trap 'echo "Error en la línea $LINENO: $BASH_COMMAND" >&2' ERR
export LC_ALL=C
SOLH_ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
SOLH_ARCH=${SOLH_ARCH:-$(dpkg --print-architecture)}
SOLH_RELEASE=trixie
SOLH_PROFILE=kiosk
# qemu = imagen para el lanzador (QEMU); usb = imagen de disco arrancable por UEFI para un pendrive o SSD externo (PLAN-USB.md).
SOLH_FORMATO=${SOLH_FORMATO:-qemu}
case "$SOLH_FORMATO" in qemu|usb) ;; *) echo "SOLH_FORMATO debe ser qemu o usb." >&2; exit 1;; esac
# produccion = lo que usa el equipo; desarrollo = además lo necesario para compilar SOLH desde el propio SOLH (cmake, ninja, rustup, carpetas compartidas con el anfitrión).
SOLH_VARIANTE=${SOLH_VARIANTE:-produccion}
case "$SOLH_VARIANTE" in produccion|desarrollo) ;; *) echo "SOLH_VARIANTE debe ser produccion o desarrollo." >&2; exit 1;; esac
[[ $SOLH_VARIANTE == produccion || $SOLH_FORMATO == usb ]] || { echo 'La imagen de desarrollo es solo USB.' >&2; exit 1; }
[[ $SOLH_FORMATO == qemu || $SOLH_ARCH == amd64 ]] || { echo 'La imagen USB es solo para amd64 con UEFI.' >&2; exit 1; }
# La caché de construcción (paquetes descargados, debootstrap y solh-base) vive fuera de solh/: ../cache (otra carpeta: SOLH_CACHE).
SOLH_CACHE=${SOLH_CACHE:-"$(cd "$SOLH_ROOT/.." && pwd)/cache"}
SOLH_OUT=${SOLH_OUT:-"${SOLH_IMAGENES:-$(cd "$SOLH_ROOT/.." && pwd)/imagenes}/$SOLH_ARCH-$([[ ${SOLH_FORMATO:-qemu} == usb ]] && echo usb || echo "$SOLH_PROFILE")$([[ $SOLH_VARIANTE == desarrollo ]] && echo -desarrollo || true)"}
# Margen para instalar complementos, sus binarios nativos y sus descargas temporales.
SOLH_IMG_MARGEN=${SOLH_IMG_MARGEN:-+4G}
[[ $EUID == 0 ]] || { echo 'Ejecutar con sudo en Debian/Ubuntu.' >&2; exit 1; }
case "$SOLH_ARCH" in amd64|arm64) ;; *) echo 'Arquitectura admitida: amd64 o arm64.' >&2; exit 1;; esac
[[ $(dpkg --print-architecture) == "$SOLH_ARCH" ]] || { echo 'Construir en Linux de la misma arquitectura que la imagen.' >&2; exit 1; }
SOLH_HERRAMIENTAS=(debootstrap chroot mount umount mountpoint)
[[ $SOLH_FORMATO == usb ]] || SOLH_HERRAMIENTAS+=(virt-make-fs)
for tool in "${SOLH_HERRAMIENTAS[@]}"; do
  command -v "$tool" >/dev/null || { echo "Falta dependencia: $tool" >&2; exit 1; }
done
# Editor (con su panel de agentes: Claude Code, Codex y OpenCode) y Docker vienen con la imagen: ver más abajo, tras instalar solh-base.
# La imagen anterior se reemplaza al terminar con éxito; si la construcción falla, se conserva intacta.
# Solo se reemplaza un directorio que sea una imagen SOLH (con manifest.json): nunca una carpeta cualquiera.
if [[ -e "$SOLH_OUT" && ! -f "$SOLH_OUT/manifest.json" ]]; then
  echo "La salida existe y no es una imagen SOLH; no se reemplaza: $SOLH_OUT" >&2; exit 1
fi
SOLH_FINAL="$SOLH_OUT"
SOLH_OUT="$SOLH_FINAL.construyendo"
rm -rf -- "$SOLH_OUT"
# Caché en el proyecto: los .deb ya descargados no se vuelven a bajar.
# (SOLH_CACHE ya está definida arriba)
mkdir -p "$SOLH_CACHE/debootstrap" "$SOLH_CACHE/apt"
# Contraseña de solh (también la de sudo). Sin SOLH_PASSWORD no hay una conocida por todos («admin» estaba en el README): se genera una aleatoria la primera
# vez y se guarda en la caché (modo 0600, del usuario que construye), así las siguientes imágenes de este equipo usan la misma y no cambia en cada construcción.
SOLH_CLAVE_GUARDADA="$SOLH_CACHE/contrasena-solh"
if [[ -z ${SOLH_PASSWORD:-} ]]; then
  if [[ ! -s $SOLH_CLAVE_GUARDADA ]]; then
    # 16 caracteres de un alfabeto sin los que se confunden (0/O, 1/l/I): unos 90 bits.
    # Sustitución de proceso y no `tr | head`: con pipefail, el SIGPIPE de tr al cerrar head cortaría la construcción.
    (umask 077; head -c 16 < <(LC_ALL=C tr -dc 'abcdefghijkmnpqrstuvwxyz23456789' </dev/urandom) >"$SOLH_CLAVE_GUARDADA")
    if [[ -n ${SUDO_UID:-} && -n ${SUDO_GID:-} ]]; then chown "$SUDO_UID:$SUDO_GID" "$SOLH_CLAVE_GUARDADA"; fi
  fi
  SOLH_PASSWORD=$(<"$SOLH_CLAVE_GUARDADA")
  SOLH_CLAVE_AVISO="Contraseña de solh (y de sudo): $SOLH_PASSWORD   (guardada en $SOLH_CLAVE_GUARDADA; otra: SOLH_PASSWORD=… scripts/construir-imagen.sh)"
else
  SOLH_CLAVE_AVISO="Contraseña de solh: la de SOLH_PASSWORD."
fi
SOLH_WORK=$(mktemp -d /var/tmp/solh-build.XXXXXXXX)
SOLH_FS="$SOLH_WORK/rootfs"
SOLH_TERMINADO=false
cleanup() {
  local target
  [[ $SOLH_TERMINADO == true ]] || rm -rf -- "$SOLH_OUT"
  if mountpoint -q "$SOLH_FS/var/cache/apt/archives"; then umount "$SOLH_FS/var/cache/apt/archives" || true; fi
  if mountpoint -q "$SOLH_FS/root/.npm"; then umount "$SOLH_FS/root/.npm" || true; fi
  for target in run sys proc dev; do
    if mountpoint -q "$SOLH_FS/$target"; then
      umount -R "$SOLH_FS/$target" || { echo "No se pudo desmontar $SOLH_WORK; se conserva para recuperación." >&2; return; }
    fi
  done
  rm -rf -- "$SOLH_WORK"
}
trap cleanup EXIT
mkdir -p "$SOLH_FS"
debootstrap --arch="$SOLH_ARCH" --variant=minbase --cache-dir="$SOLH_CACHE/debootstrap" --include=ca-certificates "$SOLH_RELEASE" "$SOLH_FS" https://deb.debian.org/debian
mount --rbind /dev "$SOLH_FS/dev"
mount --make-rslave "$SOLH_FS/dev"
mount -t proc proc "$SOLH_FS/proc"
mount -t sysfs sysfs "$SOLH_FS/sys"
mount -t tmpfs tmpfs "$SOLH_FS/run"
mkdir -p "$SOLH_FS/var/cache/apt/archives"
mount --bind "$SOLH_CACHE/apt" "$SOLH_FS/var/cache/apt/archives"
printf 'APT::Keep-Downloaded-Packages "true";\n' > "$SOLH_FS/etc/apt/apt.conf.d/99solh-cache"
printf '#!/bin/sh\nexit 101\n' > "$SOLH_FS/usr/sbin/policy-rc.d"
chmod +x "$SOLH_FS/usr/sbin/policy-rc.d"
# Todos los componentes de Debian en las dos imágenes (QEMU y USB): main, contrib, non-free y non-free-firmware. Así los drivers que no son libres (NVIDIA: nvidia-driver
# está en non-free y su dependencia nvidia-installer-cleanup en contrib), el firmware y el microcódigo se instalan desde Ajustes → Drivers sin tocar los repositorios.
# Solo habilita los repositorios: no instala nada de ellos hasta que se pide.
SOLH_COMPONENTES='main contrib non-free non-free-firmware'
cat > "$SOLH_FS/etc/apt/sources.list" <<SOURCES
deb https://deb.debian.org/debian trixie $SOLH_COMPONENTES
deb https://deb.debian.org/debian trixie-updates $SOLH_COMPONENTES
deb https://security.debian.org/debian-security trixie-security $SOLH_COMPONENTES
deb https://deb.debian.org/debian trixie-backports $SOLH_COMPONENTES
SOURCES
# trixie-backports está habilitado pero no manda: apt no instala ni actualiza nada desde ahí salvo lo que se fija aquí. yt-dlp sí: el de trixie (2025.04.30) ya no
# puede con YouTube («The page needs to be reloaded») y Debian estable no lo actualiza; el de backports sigue a YouTube y se actualiza con apt como cualquier paquete.
install -d "$SOLH_FS/etc/apt/preferences.d"
printf 'Package: yt-dlp\nPin: release n=trixie-backports\nPin-Priority: 500\n' > "$SOLH_FS/etc/apt/preferences.d/solh-yt-dlp"
# Imagen sin documentación, páginas de manual ni traducciones que no se usan (solo es y en); se conserva el copyright.
mkdir -p "$SOLH_FS/etc/dpkg/dpkg.cfg.d"
cat > "$SOLH_FS/etc/dpkg/dpkg.cfg.d/solh-slim" <<'SLIM'
path-exclude=/usr/share/doc/*
path-include=/usr/share/doc/*/copyright
path-exclude=/usr/share/man/*
path-exclude=/usr/share/info/*
path-exclude=/usr/share/lintian/*
path-exclude=/usr/share/locale/*
path-include=/usr/share/locale/locale.alias
path-include=/usr/share/locale/en*/*
path-include=/usr/share/locale/es*/*
SLIM
case "$SOLH_ARCH" in arm64) SOLH_SERIE=ttyAMA0 ;; *) SOLH_SERIE=ttyS0 ;; esac
# La consola serie es de la VM; en una PC real no se habilita.
SOLH_SERIE_ORDEN="systemctl enable serial-getty@$SOLH_SERIE.service"
[[ $SOLH_FORMATO == usb ]] && SOLH_SERIE_ORDEN=':'
SOLH_PACKAGES=()
while IFS= read -r package; do
  [[ -z "$package" || "$package" == \#* ]] || SOLH_PACKAGES+=("$package")
done < "$SOLH_ROOT/profiles/kiosk/packages.txt"
if [[ $SOLH_FORMATO == usb ]]; then
  while IFS= read -r package; do
    [[ -z "$package" || "$package" == \#* ]] || SOLH_PACKAGES+=("$package")
  done < "$SOLH_ROOT/profiles/kiosk/packages-usb.txt"
fi
if [[ $SOLH_VARIANTE == desarrollo ]]; then
  while IFS= read -r package; do
    [[ -z "$package" || "$package" == \#* ]] || SOLH_PACKAGES+=("$package")
  done < "$SOLH_ROOT/profiles/kiosk/packages-dev.txt"
fi
# Las dos imágenes usan raíz ext4. El hook de fsck no puede sondear el disco de destino desde el chroot.
install -d "$SOLH_FS/etc/initramfs-tools/conf.d"
printf 'FSTYPE=ext4\n' > "$SOLH_FS/etc/initramfs-tools/conf.d/solh-raiz"
install -Dm644 "$SOLH_ROOT/profiles/kiosk/user-dirs.dirs" "$SOLH_FS/etc/skel/.config/user-dirs.dirs"
install -d "$SOLH_FS"/etc/skel/{Escritorio,Descargas,Documentos,Música,Imágenes,Vídeos,Proyectos}
install -d -m700 "$SOLH_FS/etc/skel/.local/share/Trash" "$SOLH_FS"/etc/skel/.local/share/Trash/{files,info}
chroot "$SOLH_FS" /usr/bin/env DEBIAN_FRONTEND=noninteractive /bin/bash -e <<GUEST
apt-get update
apt-get install -y --no-install-recommends linux-image-$SOLH_ARCH ${SOLH_PACKAGES[*]}
printf '%s\n' 'es_AR.UTF-8 UTF-8' > /etc/locale.gen
locale-gen
update-locale LANG=es_AR.UTF-8
test -f /usr/share/zoneinfo/America/Argentina/Buenos_Aires
ln -snf /usr/share/zoneinfo/America/Argentina/Buenos_Aires /etc/localtime
printf '%s\n' 'America/Argentina/Buenos_Aires' > /etc/timezone
# Teclado por omisión de la consola: español de España. En la sesión gráfica, labwc usa `es` si no se eligió otro en Ajustes (~/.config/solh/teclado;
# ver sesion/src/kiosk.rs, TECLADO_POR_OMISION).
# NVIDIA con wlroots necesita `nvidia-drm modeset=1` (ver sesion/src/drivers.rs, CONF_MODPROBE_NVIDIA): va en la imagen y no solo al instalar el driver desde SOLH, así
# también vale si se instala a mano o si el instalador se interrumpe. Sin NVIDIA no hace nada (la opción solo aplica a ese módulo).
printf 'options nvidia-drm modeset=1\n' > /etc/modprobe.d/solh-nvidia.conf
printf 'XKBMODEL="pc105"\nXKBLAYOUT="es"\nXKBVARIANT=""\nXKBOPTIONS=""\nBACKSPACE="guess"\n' > /etc/default/keyboard
# Crear el usuario de escritorio con acceso a los registros del sistema.
useradd --create-home --shell /bin/bash --groups sudo,systemd-journal solh
passwd --lock root
systemctl set-default multi-user.target
# La consola serie existe como ttyS0 en x86 y como ttyAMA0 en ARM. Habilitar la que no existe deja un trabajo de arranque
# colgado 90 s, y con él el servicio getty (Type=idle) espera 5 s de más antes de mostrar nada.
# NetworkManager gestiona Ethernet y Wi-Fi (wifi.conf no deja la Ethernet «unmanaged»): networkd duplicaría el DHCP
# y arrastra systemd-networkd-wait-online.service al camino crítico. systemd-resolved sigue sirviendo el DNS por D-Bus.
systemctl disable systemd-networkd.service
systemctl disable systemd-networkd-wait-online.service || true
systemctl enable systemd-resolved NetworkManager
# NetworkManager levanta su propio supplicant; el servicio suelto pelea por la interfaz inalámbrica.
systemctl disable wpa_supplicant.service
# P2: binfmt_misc solo registra formatos para contenedores multiarquitectura, que SOLH no usa (~1 s menos de arranque).
# Para volver a habilitarlo: sudo systemctl unmask systemd-binfmt.service
systemctl mask systemd-binfmt.service || true
# SSH viene instalado pero apagado: se activa desde Ajustes → Bloqueo, que pide la contraseña.
systemctl disable ssh.service
systemctl disable ssh.socket || true
# LVM, RAID por software y XFS llegan como dependencias (udisks2, docker.io, grub-common), pero las imágenes son una partición ext4 sin LVM ni RAID:
# sus vigías, sockets y temporizadores de mantenimiento no tienen nada que hacer. Se desactivan (no se enmascaran): udisks2 sigue montando esos discos,
# y quien use LVM o RAID puede volver a habilitarlos con «sudo systemctl enable <unidad>».
for unidad in lvm2-monitor.service lvm2-lvmpolld.socket dm-event.socket blk-availability.service \
  mdmonitor-oneshot.timer mdcheck_start.timer mdcheck_continue.timer xfs_scrub_all.timer e2scrub_all.timer e2scrub_reap.service; do
  systemctl disable "\$unidad" 2>/dev/null || true
done
$SOLH_SERIE_ORDEN
GUEST
rm -f "$SOLH_FS/etc/apt/apt.conf.d/99solh-cache"
# El núcleo (solhd, solh-sesion, solh-visor, el shell, el catálogo de la Tienda, la configuración de labwc y la pantalla de acceso) es el paquete solh-base: ./construirqemu.sh y ./construirusb.sh lo arman
# (construir-base-deb.sh --solo-deb) y aquí se instala con dpkg, para que quede registrado y se pueda actualizar desde la Tienda.
[[ -f "${SOLH_BASE_DEB:-}" ]] || { echo 'Falta solh-base.deb: usar ./construirqemu.sh o ./construirusb.sh (lo arma con cargo).' >&2; exit 1; }
[[ -f "${SOLH_CEF_DEB:-}" ]] || { echo 'Falta solh-cef.deb: usar ./construirqemu.sh o ./construirusb.sh (lo toma de ../dist).' >&2; exit 1; }
install -Dm644 "$SOLH_BASE_DEB" "$SOLH_FS/tmp/solh-base.deb"
install -Dm644 "$SOLH_CEF_DEB" "$SOLH_FS/tmp/solh-cef.deb"
# Both in one apt call: solh-base depends on solh-cef, which is not in Debian's repositories.
chroot "$SOLH_FS" /usr/bin/env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends /tmp/solh-cef.deb /tmp/solh-base.deb
rm -- "$SOLH_FS/tmp/solh-base.deb" "$SOLH_FS/tmp/solh-cef.deb"
# The image carries a single web engine: if a dependency pulled any WebKit in, the build stops.
[[ -f "$SOLH_FS/usr/lib/solh-cef/libcef.so" ]] || { echo 'solh-cef no quedó instalado en /usr/lib/solh-cef.' >&2; exit 1; }
SOLH_WEBKIT_SOBRA=$(chroot "$SOLH_FS" dpkg-query -W -f='${Package} ${Status}\n' 'libwebkitgtk-*' solh-webkit 2>/dev/null | awk '/install ok installed/{print $1}' | xargs || true)
if [[ -n $SOLH_WEBKIT_SOBRA ]]; then
  echo "La imagen quedó con un segundo motor web: $SOLH_WEBKIT_SOBRA" >&2; exit 1
fi
# No GTK 3 either: CEF loads it only if present, and the visor answers file pickers with the shell's own (visor/src/dialogo_archivos.rs).
SOLH_GTK_SOBRA=$(chroot "$SOLH_FS" dpkg-query -W -f='${Package} ${Status}\n' 'libgtk-3-0*' 2>/dev/null | awk '/install ok installed/{print $1}' | xargs || true)
if [[ -n $SOLH_GTK_SOBRA ]]; then
  echo "La imagen quedó con GTK 3 ($SOLH_GTK_SOBRA); lo trajo: $(chroot "$SOLH_FS" apt-cache rdepends --installed $SOLH_GTK_SOBRA 2>/dev/null | tail -n +3 | xargs)" >&2; exit 1
fi
[[ -x "$SOLH_FS/usr/local/bin/solhd" && -x "$SOLH_FS/usr/local/bin/solh-visor" && -x "$SOLH_FS/usr/local/sbin/solh-admin" && -f "$SOLH_FS/etc/sudoers.d/solh-admin" && -f "$SOLH_FS/usr/share/solh/shell/index.html" ]] || { echo 'solh-base no instaló solhd, solh-visor, solh-admin (con su regla de sudo) o el shell.' >&2; exit 1; }
# Docker (docker.io viene como dependencia de solh-base) funciona sin root: el postinst de solh-base habilita docker-rootless.socket para cada usuario
# (arranca el motor bajo demanda, así no gasta memoria hasta que algo lo usa) y apaga el motor del sistema. El usuario NO va al grupo docker, que
# equivale a root sin contraseña. Aquí solo se comprueba que haya quedado así.
[[ -L "$SOLH_FS/etc/systemd/user/sockets.target.wants/docker-rootless.socket" ]] || { echo 'solh-base no habilitó docker-rootless.socket.' >&2; exit 1; }
[[ -L "$SOLH_FS/etc/systemd/system/sysinit.target.wants/nftables.service" ]] || { echo 'solh-base no habilitó el cortafuegos.' >&2; exit 1; }
! chroot "$SOLH_FS" id -nG solh | tr ' ' '\n' | grep -qx docker || { echo 'El usuario solh no debe estar en el grupo docker.' >&2; exit 1; }
grep -q '^solh:' "$SOLH_FS/etc/subuid" && grep -q '^solh:' "$SOLH_FS/etc/subgid" || { echo 'Faltan los rangos de /etc/subuid y /etc/subgid de solh (Docker sin root).' >&2; exit 1; }
chroot "$SOLH_FS" install -d -o solh -g solh -m 0755 /home/solh/Proyectos
# Agentes de IA ya instalados (panel del Editor): Claude Code, Codex y OpenCode (npm). OpenSpec, Gentle AI y REA no vienen: se instalan desde la Tienda. Necesitan Node 22 o más, que Debian 13 no trae
# (tiene la 20): se baja la LTS oficial de nodejs.org (con su suma de verificación, guardada en la caché) a /opt/solh/node, el mismo lugar que ya mira solhd (agentes.rs),
# y node/npm/npx se enlazan en /usr/local/bin para que también los vea el Editor y cualquier terminal. Se instalan en /usr/local: el usuario los actualiza o agrega otros
# desde el panel de agentes del Editor (en ~/.npm-global). Si algo no se puede bajar, la construcción falla y la imagen anterior queda intacta.
case "$SOLH_ARCH" in amd64) SOLH_NODE_ARQ=x64 ;; arm64) SOLH_NODE_ARQ=arm64 ;; esac
install -d "$SOLH_CACHE/node"
if ! compgen -G "$SOLH_CACHE/node/node-v22.*-linux-$SOLH_NODE_ARQ.tar.xz" >/dev/null; then
  SOLH_NODE_URL=https://nodejs.org/dist/latest-v22.x
  # Una sola descarga de la lista de sumas: así el nombre y su hash son de la misma publicación. La lista viene firmada por quien publica Node: la firma se
  # comprueba con las claves de publicación de Node (scripts/claves/node-release-keys.kbx, copia de github.com/nodejs/release-keys,
  # gpg-only-active-keys/pubring.kbx). Sin eso, la suma solo probaría que el archivo llegó entero, no que lo publicó Node. Si una versión nueva la firma
  # alguien que todavía no está en esa copia, la construcción se detiene: hay que actualizar el archivo desde ese repositorio.
  command -v gpg >/dev/null || { echo 'Falta gpg para comprobar la firma de Node (apt install gnupg).' >&2; exit 1; }
  SOLH_NODE_GPG=$(mktemp -d)
  curl -fsSL -o "$SOLH_NODE_GPG/SHASUMS256.txt" "$SOLH_NODE_URL/SHASUMS256.txt"
  curl -fsSL -o "$SOLH_NODE_GPG/SHASUMS256.txt.sig" "$SOLH_NODE_URL/SHASUMS256.txt.sig"
  gpg --homedir "$SOLH_NODE_GPG" --batch --no-default-keyring --keyring "$SOLH_ROOT/scripts/claves/node-release-keys.kbx" --status-fd 1 \
      --verify "$SOLH_NODE_GPG/SHASUMS256.txt.sig" "$SOLH_NODE_GPG/SHASUMS256.txt" 2>/dev/null | grep -q '^\[GNUPG:\] VALIDSIG ' \
    || { rm -rf -- "$SOLH_NODE_GPG"; echo 'La firma de la lista de sumas de Node no es válida (o la firmó una clave que falta en scripts/claves/node-release-keys.kbx).' >&2; exit 1; }
  SOLH_NODE_SUMAS=$(<"$SOLH_NODE_GPG/SHASUMS256.txt")
  rm -rf -- "$SOLH_NODE_GPG"
  SOLH_NODE_TAR=$(awk -v a="linux-$SOLH_NODE_ARQ.tar.xz" '$2 ~ a"$" {print $2; exit}' <<<"$SOLH_NODE_SUMAS")
  [[ -n $SOLH_NODE_TAR ]] || { echo 'No se pudo averiguar la versión de Node 22 en nodejs.org.' >&2; exit 1; }
  curl -fsSL -o "$SOLH_CACHE/node/$SOLH_NODE_TAR.parcial" "$SOLH_NODE_URL/$SOLH_NODE_TAR"
  SOLH_NODE_SUMA=$(awk -v f="$SOLH_NODE_TAR" '$2 == f {print $1}' <<<"$SOLH_NODE_SUMAS")
  [[ $(sha256sum "$SOLH_CACHE/node/$SOLH_NODE_TAR.parcial" | cut -d' ' -f1) == "$SOLH_NODE_SUMA" ]] || { rm -f "$SOLH_CACHE/node/$SOLH_NODE_TAR.parcial"; echo 'La suma de verificación de Node no coincide.' >&2; exit 1; }
  mv -- "$SOLH_CACHE/node/$SOLH_NODE_TAR.parcial" "$SOLH_CACHE/node/$SOLH_NODE_TAR"
fi
SOLH_NODE_TAR=$(ls -1 "$SOLH_CACHE"/node/node-v22.*-linux-"$SOLH_NODE_ARQ".tar.xz | sort -V | tail -1)
install -d "$SOLH_FS/opt/solh/node"
tar -xJf "$SOLH_NODE_TAR" -C "$SOLH_FS/opt/solh/node" --strip-components=1
for SOLH_BIN in node npm npx; do ln -sf "/opt/solh/node/bin/$SOLH_BIN" "$SOLH_FS/usr/local/bin/$SOLH_BIN"; done
# La caché de npm (los paquetes ya bajados) vive en ../cache/npm, como la de apt: una construcción siguiente no los baja de nuevo.
# Versiones fijas: dos construcciones dan la misma imagen y una versión recién publicada (o secuestrada) no entra sola. Para subirlas, cambiarlas aquí
# (`npm view PAQUETE version`). Quien usa SOLH las actualiza desde el propio escritorio.
SOLH_CLAUDE_VERSION=2.1.336
SOLH_CODEX_VERSION=0.174.0
SOLH_OPENCODE_VERSION=1.19.6
install -d "$SOLH_CACHE/npm" "$SOLH_FS/root/.npm"
mount --bind "$SOLH_CACHE/npm" "$SOLH_FS/root/.npm"
chroot "$SOLH_FS" /usr/bin/env PATH=/opt/solh/node/bin:/usr/local/bin:/usr/bin:/bin npm install -g --prefix /usr/local --include=optional \
  --ignore-scripts=false --allow-scripts=@anthropic-ai/claude-code \
  "@anthropic-ai/claude-code@$SOLH_CLAUDE_VERSION" "@openai/codex@$SOLH_CODEX_VERSION" "opencode-ai@$SOLH_OPENCODE_VERSION"
umount "$SOLH_FS/root/.npm"
for SOLH_BIN in claude codex opencode; do
  [[ -x "$SOLH_FS/usr/local/bin/$SOLH_BIN" ]] || { echo "Falta $SOLH_BIN en la imagen después de instalarlo." >&2; exit 1; }
done
chroot "$SOLH_FS" /usr/bin/env PATH=/opt/solh/node/bin:/usr/local/bin:/usr/bin:/bin bash -c 'claude --version && codex --version'
rm -rf -- "$SOLH_FS/root/.npm" "$SOLH_FS/root/.cache" "$SOLH_FS/tmp/"* 2>/dev/null || true
if [[ $SOLH_VARIANTE == desarrollo ]]; then
# Rust para el usuario solh (rustup, en ~/.cargo y ~/.rustup): el ÚNICO Rust de la imagen. Sirve para compilar SOLH desde el propio SOLH (./construir-base-deb.sh)
# y para el Editor (rust-analyzer). solh-base ya no depende de rustc/cargo de Debian (trixie: 1.85, viejo para las dependencias y en conflicto con rustup).
# rustup agrega ~/.cargo/env a ~/.profile y ~/.bashrc, así cada terminal nueva ya tiene cargo; se actualiza con `rustup update`.
# El perfil minimal trae rustc y cargo sin la documentación (unos 900 MB); rustfmt, clippy, rust-analyzer y rust-src (que lo necesita) se agregan aparte.
# Quien quiera `rustup doc` la agrega con `rustup component add rust-docs`.
# El instalador es el `rustup-init` de una versión fija, comprobado con su SHA-256: no se ejecuta un script bajado al vuelo. Para subirlo, cambiar la versión
# y las sumas (https://static.rust-lang.org/rustup/archive/VERSIÓN/ARQUITECTURA/rustup-init.sha256). La cadena de herramientas sigue siendo la estable.
SOLH_RUSTUP_VERSION=1.29.3
case "$SOLH_ARCH" in
  amd64) SOLH_RUSTUP_ARQ=x86_64-unknown-linux-gnu SOLH_RUSTUP_SUMA=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55 ;;
  arm64) SOLH_RUSTUP_ARQ=aarch64-unknown-linux-gnu SOLH_RUSTUP_SUMA=9f608c142e0e38a78957d0661ba1dfaf0b6fb37184cfaa4b9a0aa57af6184282 ;;
esac
SOLH_RUSTUP_INIT="$SOLH_CACHE/rustup/rustup-init-$SOLH_RUSTUP_VERSION-$SOLH_RUSTUP_ARQ"
install -d "$SOLH_CACHE/rustup"
if [[ ! -f $SOLH_RUSTUP_INIT || $(sha256sum "$SOLH_RUSTUP_INIT" | cut -d' ' -f1) != "$SOLH_RUSTUP_SUMA" ]]; then
  curl --proto '=https' --tlsv1.2 -fsSL -o "$SOLH_RUSTUP_INIT.parcial" "https://static.rust-lang.org/rustup/archive/$SOLH_RUSTUP_VERSION/$SOLH_RUSTUP_ARQ/rustup-init"
  [[ $(sha256sum "$SOLH_RUSTUP_INIT.parcial" | cut -d' ' -f1) == "$SOLH_RUSTUP_SUMA" ]] || { rm -f "$SOLH_RUSTUP_INIT.parcial"; echo 'La suma de verificación de rustup-init no coincide.' >&2; exit 1; }
  mv -- "$SOLH_RUSTUP_INIT.parcial" "$SOLH_RUSTUP_INIT"
fi
# El nombre importa: rustup se comporta como instalador solo si se llama rustup-init.
install -D -m 0755 "$SOLH_RUSTUP_INIT" "$SOLH_FS/usr/local/lib/solh-construccion/rustup-init"
chroot "$SOLH_FS" runuser -u solh -- env HOME=/home/solh USER=solh /usr/local/lib/solh-construccion/rustup-init -y --profile minimal --component rustfmt --component clippy --component rust-analyzer --component rust-src
rm -rf -- "$SOLH_FS/usr/local/lib/solh-construccion"
chroot "$SOLH_FS" runuser -u solh -- env HOME=/home/solh sh -c '. "$HOME/.cargo/env" && cargo --version && rustc --version && rustfmt --version && cargo clippy --version && rust-analyzer --version' \
  || { echo 'Rust (rustup) no quedó instalado para el usuario solh.' >&2; exit 1; }
rm -rf -- "$SOLH_FS/home/solh/.rustup/downloads" "$SOLH_FS/home/solh/.rustup/tmp" "$SOLH_FS/home/solh/.cache" 2>/dev/null || true
fi
# Operaciones de energía exactas para el usuario de la sesión (por el grupo sudo: el instalador puede cambiarle el nombre a la cuenta).
printf '%%sudo ALL=(root) NOPASSWD: /usr/bin/systemctl poweroff, /usr/bin/systemctl reboot\n' > "$SOLH_FS/etc/sudoers.d/solh-energia"
# Ajustes de hora: solhd valida cada valor antes de llamar; timedatectl rechaza lo que no sea una zona real.
printf '%%sudo ALL=(root) NOPASSWD: /usr/bin/timedatectl set-timezone *, /usr/bin/timedatectl set-ntp true, /usr/bin/timedatectl set-ntp false, /usr/bin/timedatectl set-time *\n' > "$SOLH_FS/etc/sudoers.d/solh-hora"
chmod 0440 "$SOLH_FS/etc/sudoers.d/solh-hora"
chroot "$SOLH_FS" visudo -cf /etc/sudoers.d/solh-hora
# Repositorio apt de SOLH (https://solh.miraquehay.com/): de ahí salen los complementos que se instalan desde la Tienda (p. ej. solh-discos).
# La clave pública (solh.gpg) la genera y publica `solh-repo` (ver /var/www/html/SO/solh-repo): se copia a profiles/kiosk/repo/solh.gpg. Sin ella la imagen
# se construye igual, pero sin el repositorio (la Tienda solo ofrece lo que ya está en Debian).
if [[ -f "$SOLH_ROOT/profiles/kiosk/repo/solh.gpg" ]]; then
  install -Dm644 "$SOLH_ROOT/profiles/kiosk/repo/solh.gpg" "$SOLH_FS/usr/share/keyrings/solh.gpg"
  install -Dm644 "$SOLH_ROOT/profiles/kiosk/repo/solh.sources" "$SOLH_FS/etc/apt/sources.list.d/solh.sources"
else
  echo 'Aviso: falta profiles/kiosk/repo/solh.gpg; la imagen no trae el repositorio de SOLH (los complementos de la Tienda no se podrán instalar).' >&2
fi
# Tienda, Drivers, Impresoras e instalador: las únicas órdenes con privilegios que solhd puede pedir son de solh-admin, y sus reglas las trae solh-base
# (/etc/sudoers.d/solh-admin; ver base/preparar.sh), así un equipo ya instalado las recibe al actualizar. Aquí solo se comprueba que sean válidas.
chroot "$SOLH_FS" visudo -cf /etc/sudoers.d/solh-admin
# La VM sigue activa hasta que el usuario decida apagarla o reiniciarla.
mkdir -p "$SOLH_FS/etc/systemd/system"
for solh_objetivo in sleep suspend hibernate hybrid-sleep suspend-then-hibernate; do
  ln -s /dev/null "$SOLH_FS/etc/systemd/system/$solh_objetivo.target"
done
chmod 0440 "$SOLH_FS/etc/sudoers.d/solh-energia"
chroot "$SOLH_FS" visudo -cf /etc/sudoers.d/solh-energia
if [[ $SOLH_FORMATO == usb ]]; then
  # Con la raíz cifrada el kernel se arranca desde la partición EFI: este gancho lo mantiene al día cuando apt actualiza el kernel.
  install -d "$SOLH_FS/etc/kernel/postinst.d"
  ln -sf /usr/local/sbin/solh-admin "$SOLH_FS/etc/kernel/postinst.d/zz-solh-esp"
fi
install -Dm644 "$SOLH_ROOT/profiles/kiosk/wifi.conf" "$SOLH_FS/etc/NetworkManager/conf.d/30-solh-wifi.conf"
install -Dm644 "$SOLH_ROOT/profiles/kiosk/wifi.rules" "$SOLH_FS/etc/polkit-1/rules.d/50-solh-wifi.rules"
install -Dm644 "$SOLH_ROOT/profiles/kiosk/kiosk.conf" "$SOLH_FS/etc/solh/kiosk.conf"
if [[ $SOLH_FORMATO == usb ]]; then
  # El USB arranca directo al escritorio, sin pantalla de contraseña: la contraseña se pide una sola vez, al instalar SOLH en un disco (el instalador). Bloquear la
  # sesión (Super+L) sigue pidiéndola. Para volver a pedirla al arrancar, borra esta línea de /etc/solh/kiosk.conf.
  printf '\n# USB: arranca directo al escritorio (borra esta línea para pedir la contraseña al iniciar).\nSOLH_ACCESO=0\n' >> "$SOLH_FS/etc/solh/kiosk.conf"
fi
# La pantalla de contraseña (fondo y avatar), el shell y la configuración de labwc también son parte de solh-base.
install -Dm644 "$SOLH_ROOT/profiles/kiosk/tty1-autologin.conf" "$SOLH_FS/etc/systemd/system/getty@tty1.service.d/solh.conf"
if [[ $SOLH_VARIANTE == desarrollo ]]; then
  # Carpetas del anfitrión por 9P (solh.dev=1 en la línea del kernel): solo para desarrollar con ./solh.sh --dev-update.
install -Dm644 "$SOLH_ROOT/profiles/kiosk/tty1-dev.conf" "$SOLH_FS/etc/systemd/system/getty@tty1.service.d/solh-dev.conf"
install -Dm644 "$SOLH_ROOT/profiles/kiosk/solh-dev.service" "$SOLH_FS/etc/systemd/system/solh-dev.service"
fi
install -d "$SOLH_FS/mnt/solh-shell" "$SOLH_FS/mnt/solh-runtime"
# Home del anfitrión (lo comparte el lanzador por 9P): se monta en ~/Anfitrion; si la VM arranca sin él (USB, otro lanzador) el montaje falla sin molestar.
install -Dm644 "$SOLH_ROOT/profiles/kiosk/home-solh-Anfitrion.mount" "$SOLH_FS/etc/systemd/system/home-solh-Anfitrion.mount"
install -d "$SOLH_FS/home/solh/Anfitrion"
chroot "$SOLH_FS" chown solh:solh /home/solh/Anfitrion
chroot "$SOLH_FS" systemctl enable home-solh-Anfitrion.mount
install -Dm644 "$SOLH_ROOT/profiles/kiosk/solh-session.sh" "$SOLH_FS/etc/profile.d/solh-session.sh"
chroot "$SOLH_FS" systemctl enable getty@tty1.service
# Sin texto de bienvenida sobre el splash (aviso de último acceso y MOTD).
: > "$SOLH_FS/home/solh/.hushlogin"
chroot "$SOLH_FS" chown solh:solh /home/solh/.hushlogin
# Plymouth no se cierra al terminar el arranque del sistema: se «desactiva» (suelta la pantalla para que X pueda tomarla, pero deja su imagen puesta)
# y solh-sesion lo despide con `plymouth quit --retain-splash` cuando X ya mostró su propia imagen (splash.rs). Si se cerrara antes, la consola
# pintaba la pantalla de negro más de un segundo hasta que X dibujara algo. Sin esperar a que Plymouth termine, para que el login no se bloquee.
install -d "$SOLH_FS/etc/systemd/system/plymouth-quit.service.d" "$SOLH_FS/etc/systemd/system/plymouth-quit-wait.service.d"
printf '[Service]\nExecStart=\nExecStart=-/usr/bin/plymouth deactivate\n' > "$SOLH_FS/etc/systemd/system/plymouth-quit.service.d/solh.conf"
printf '[Service]\nExecStart=\nExecStart=/bin/true\n' > "$SOLH_FS/etc/systemd/system/plymouth-quit-wait.service.d/solh.conf"
# Red de seguridad: si la sesión gráfica nunca despide a Plymouth (X no arrancó), a los 40 s se cierra solo para dejar ver la consola.
printf '[Unit]\nDescription=Cerrar Plymouth si la sesion grafica no lo hizo\nAfter=multi-user.target\n\n[Service]\nType=simple\nExecStart=/bin/sh -c "sleep 40; plymouth quit --retain-splash"\n\n[Install]\nWantedBy=multi-user.target\n' > "$SOLH_FS/etc/systemd/system/solh-plymouth-seguro.service"
chroot "$SOLH_FS" systemctl enable solh-plymouth-seguro.service
printf 'solh\n' > "$SOLH_FS/etc/hostname"
printf '127.0.0.1 localhost\n127.0.1.1 solh\n::1 localhost ip6-localhost\n' > "$SOLH_FS/etc/hosts"
# Swap comprimido en RAM (zram, zstd): la mitad de la memoria con tope de 4 GiB. Vive solo en memoria: no toca ningún disco ni el USB. Con zram conviene
# swappiness alto (comprimir en RAM es mucho más barato que soltar la caché de archivos) y sin lectura anticipada de swap (page-cluster=0).
install -d "$SOLH_FS/etc/systemd" "$SOLH_FS/etc/sysctl.d" "$SOLH_FS/etc/modules-load.d"
printf '[zram0]\nzram-size = min(ram / 2, 4096)\ncompression-algorithm = zstd\nswap-priority = 100\nfs-type = swap\n' > "$SOLH_FS/etc/systemd/zram-generator.conf"
printf 'vm.swappiness = 100\nvm.page-cluster = 0\n' > "$SOLH_FS/etc/sysctl.d/90-solh-zram.conf"
printf 'zram\n' > "$SOLH_FS/etc/modules-load.d/solh-zram.conf"
if [[ $SOLH_FORMATO == usb ]]; then
  # La raíz la monta el initramfs con root=PARTUUID=… (la fija scripts/empaquetar-usb.sh) y rootflags=noatime. Sin entradas para otros discos.
  printf '# La raíz se monta desde la línea de comandos del kernel (root=PARTUUID=…). Nada más se monta aquí.\n' > "$SOLH_FS/etc/fstab"
  # Solo el USB propio: ningún disco que no esté en el bus USB se automonta ni se ofrece a udisks; sin swap ni hibernación en discos ajenos.
  install -d "$SOLH_FS/etc/solh" "$SOLH_FS/etc/udev/rules.d"
  : > "$SOLH_FS/etc/solh/usb"
  printf '# SOLH en USB: los discos internos no se montan ni se listan para montar.\nSUBSYSTEM=="block", ENV{ID_BUS}!="usb", ENV{UDISKS_IGNORE}="1"\n' > "$SOLH_FS/etc/udev/rules.d/80-solh-usb.rules"
  # Sin swap en discos: no hay entradas en fstab, `systemd.gpt_auto=0` (línea de arranque) impide que se active una partición swap ajena y
  # `noresume` evita la hibernación. Por eso ya no se enmascara swap.target: haría falta para el swap en memoria (zram, arriba), que no toca discos.
  # Un pendrive es chico y se desgasta al escribir (PLAN-USB.md, etapa 4): registros, caché de apt y registros con tope.
  install -d "$SOLH_FS/etc/systemd/journald.conf.d" "$SOLH_FS/etc/apt/apt.conf.d"
  printf '[Journal]\nSystemMaxUse=200M\nSystemKeepFree=1G\nRuntimeMaxUse=50M\nMaxFileSec=1week\n' > "$SOLH_FS/etc/systemd/journald.conf.d/solh-usb.conf"
  printf 'APT::Keep-Downloaded-Packages "false";\n' > "$SOLH_FS/etc/apt/apt.conf.d/90solh-usb"
else
  printf '/dev/vda / ext4 defaults 0 1\n' > "$SOLH_FS/etc/fstab"
fi
# El DHCP de Ethernet lo hace NetworkManager (ver 30-solh-wifi.conf); no se crea ningún *.network de networkd.
# NetworkManager usa systemd-resolved (dns=systemd-resolved), que publica el stub en este enlace.
ln -sf /run/systemd/resolve/stub-resolv.conf "$SOLH_FS/etc/resolv.conf"
printf 'SOLH — Debian mínimo\n\n' > "$SOLH_FS/etc/issue"
printf 'SOLH\nSesión gráfica automática en tty1 (Wayland con labwc + visor sobre CEF).\nRescate: Ctrl+Alt+F2. Apagar: sudo poweroff.\n' > "$SOLH_FS/etc/motd"
chroot "$SOLH_FS" dpkg-query -W -f='${binary:Package} ${Version}\n' > "$SOLH_WORK/packages.txt"
# Contraseña de solh (la que pide sudo): ver arriba, junto a la caché.
printf 'solh:%s\n' "$SOLH_PASSWORD" | chroot "$SOLH_FS" chpasswd
# Sin identificadores del equipo constructor; systemd los genera al primer arranque.
: > "$SOLH_FS/etc/machine-id"
# SSH: sin root ni claves del equipo constructor; las claves del servidor se generan en el primer arranque, así cada equipo tiene las suyas.
install -d "$SOLH_FS/etc/ssh/sshd_config.d" "$SOLH_FS/etc/systemd/system/ssh.service.d"
printf "PermitRootLogin no\nMaxAuthTries 3\nLoginGraceTime 30\n" > "$SOLH_FS/etc/ssh/sshd_config.d/solh.conf"
printf "[Service]\nExecStartPre=\nExecStartPre=/usr/bin/ssh-keygen -A\nExecStartPre=/usr/sbin/sshd -t\n" > "$SOLH_FS/etc/systemd/system/ssh.service.d/solh-claves.conf"
rm -f "$SOLH_FS"/etc/ssh/ssh_host_*_key "$SOLH_FS"/etc/ssh/ssh_host_*_key.pub
rm -f "$SOLH_FS/var/lib/dbus/machine-id" "$SOLH_FS/usr/sbin/policy-rc.d"
rm -rf "$SOLH_FS/var/lib/apt/lists/"*
# Pantalla de arranque (Plymouth): el tema se instala y se reconstruye el initramfs para que lo incluya.
install -d "$SOLH_FS/usr/share/plymouth/themes/solh"
install -m644 "$SOLH_ROOT"/profiles/kiosk/plymouth/{solh.plymouth,solh.script,fondo.png,pixel.png} "$SOLH_FS/usr/share/plymouth/themes/solh/"
mkdir -p "$SOLH_FS/etc/plymouth"
printf '[Daemon]\nTheme=solh\nShowDelay=0\nDeviceTimeout=8\n' > "$SOLH_FS/etc/plymouth/plymouthd.conf"
if [[ $SOLH_FORMATO == usb ]]; then
  # Todos los módulos (no solo los del equipo constructor): el initramfs debe poder leer la raíz por USB en cualquier PC.
  install -d "$SOLH_FS/etc/initramfs-tools/conf.d"
  printf 'MODULES=most\n' > "$SOLH_FS/etc/initramfs-tools/conf.d/solh-usb"
  # Incluir cryptsetup en el initramfs aunque no haya /etc/crypttab (el cifrado se decide al grabar cada medio, con cryptopts= en la línea de arranque).
  install -d "$SOLH_FS/etc/cryptsetup-initramfs"
  printf 'CRYPTSETUP=y\n' > "$SOLH_FS/etc/cryptsetup-initramfs/conf-hook"
fi
chroot "$SOLH_FS" update-initramfs -u -k all
SOLH_KERNEL=$(find "$SOLH_FS/boot" -maxdepth 1 -name 'vmlinuz-*' -type f | sort -V | tail -1)
[[ -n "$SOLH_KERNEL" ]] || { echo 'No se generó kernel.' >&2; exit 1; }
SOLH_VERSION=${SOLH_KERNEL##*/vmlinuz-}
if [[ $SOLH_FORMATO == usb ]]; then
  # La lista se guarda antes de buscar: con `pipefail`, `grep -q` cierra la tubería al primer acierto y haría fallar a lsinitramfs.
  SOLH_INITRD_ARCHIVOS=$(lsinitramfs "$SOLH_FS/boot/initrd.img-$SOLH_VERSION")
  for modulo in xhci-pci xhci-hcd usb-storage uas ext4 dm-crypt; do
    grep -Eq "/$modulo\.ko" <<<"$SOLH_INITRD_ARCHIVOS" || { echo "El initramfs no incluye $modulo: no arrancaría desde USB." >&2; exit 1; }
  done
  grep -Eq '(^|/)cryptsetup$' <<<"$SOLH_INITRD_ARCHIVOS" || { echo 'El initramfs no incluye cryptsetup: no podría abrir una raíz cifrada.' >&2; exit 1; }
fi
# ldconfig.service tiene ConditionNeedsUpdate=/etc: sin el sello corre en cada arranque (1,5 s), porque la instancia
# se recrea desde esta imagen. Con /etc/.updated más nuevo que /usr solo corre si después se instala un paquete.
touch "$SOLH_FS/etc/.updated"
# Desmontar antes de copiar el sistema: nunca incluir /dev, /proc, /sys o /run del anfitrión.
umount "$SOLH_FS/var/cache/apt/archives"
for target in run sys proc dev; do umount -R "$SOLH_FS/$target"; done
mkdir -p -- "$SOLH_OUT"
if [[ $SOLH_FORMATO == usb ]]; then
  cp -- "$SOLH_WORK/packages.txt" "$SOLH_OUT/packages.txt"
  bash "$SOLH_ROOT/scripts/empaquetar-usb.sh" "$SOLH_FS" "$SOLH_OUT/solh-usb.img"
  printf '{\n  "schema": 1,\n  "name": "SOLH",\n  "format": "usb",\n  "release": "trixie",\n  "arch": "amd64",\n  "files": {"solh-usb.img": "%s"}\n}\n' "$(cut -d' ' -f1 "$SOLH_OUT/solh-usb.img.sha256")" > "$SOLH_OUT/manifest.json"
  if [[ -n ${SUDO_UID:-} && -n ${SUDO_GID:-} ]]; then chown -R "$SUDO_UID:$SUDO_GID" "$SOLH_OUT" "$SOLH_CACHE"; fi
  rm -rf -- "$SOLH_FINAL"
  mv -- "$SOLH_OUT" "$SOLH_FINAL"
  SOLH_TERMINADO=true
  echo "Imagen USB creada: $SOLH_FINAL/solh-usb.img"
  echo "$SOLH_CLAVE_AVISO"
  exit 0
fi
cp -- "$SOLH_KERNEL" "$SOLH_OUT/vmlinuz"
cp -- "$SOLH_FS/boot/initrd.img-$SOLH_VERSION" "$SOLH_OUT/initrd.img"
LIBGUESTFS_BACKEND=direct virt-make-fs --type=ext4 --format=qcow2 --size="$SOLH_IMG_MARGEN" "$SOLH_FS" "$SOLH_OUT/base.qcow2"
cp -- "$SOLH_WORK/packages.txt" "$SOLH_OUT/packages.txt"
if [[ $SOLH_ARCH == amd64 ]]; then
  install -m 755 "$SOLH_ROOT/scripts/start-qemu-amd64.sh" "$SOLH_OUT/start.sh"
fi
[[ -x "$SOLH_ROOT/launcher/target/release/solh" ]] || { echo 'Falta el lanzador compilado: usar ./construirqemu.sh o ./construirusb.sh (compila con cargo).' >&2; exit 1; }
"$SOLH_ROOT/launcher/target/release/solh" --manifiesto "$SOLH_OUT" "$SOLH_ARCH" "$SOLH_PROFILE"
if [[ -n ${SUDO_UID:-} && -n ${SUDO_GID:-} ]]; then chown -R "$SUDO_UID:$SUDO_GID" "$SOLH_OUT" "$SOLH_CACHE"; fi
rm -rf -- "$SOLH_FINAL"
mv -- "$SOLH_OUT" "$SOLH_FINAL"
SOLH_TERMINADO=true
echo "Imagen creada: $SOLH_FINAL"
echo "$SOLH_CLAVE_AVISO"

