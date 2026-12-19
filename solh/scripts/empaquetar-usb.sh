#!/usr/bin/env bash
# Empaqueta un sistema de archivos raíz ya construido como imagen de disco arrancable por UEFI (pendrive o SSD externo).
# No necesita root ni dispositivos de bucle: arma la tabla GPT, la partición EFI y la raíz como archivos y las junta.
#
#   scripts/empaquetar-usb.sh RAIZ SALIDA.img [TAMAÑO_RAÍZ_EN_MiB]
#
# Diseño (PLAN-USB.md, etapa 1):
#   - GPT: partición 1 = EFI FAT32 (512 MiB), partición 2 = raíz ext4 (el resto). Las dos con PARTUUID y UUID fijados aquí.
#   - GRUB UEFI en la ruta removible EFI/BOOT/BOOTX64.EFI, sin entradas en la NVRAM de la máquina. El ejecutable es mínimo: busca la raíz por
#     UUID y carga /boot/grub/grub.cfg de la raíz, así el kernel y las opciones se cambian desde el sistema sin regrabar la partición EFI.
#   - El kernel y el initramfs se cargan por /vmlinuz y /initrd.img (enlaces que mantiene Debian al actualizar el kernel).
set -Eeuo pipefail
export LC_ALL=C
PATH="$PATH:/usr/sbin:/sbin"
RAIZ=${1:?Falta la carpeta con el sistema raíz.}
SALIDA=${2:?Falta el archivo de salida (.img).}
SOLH_ESP_MIB=512
MIB=$((1024 * 1024))
for h in sfdisk mke2fs mkfs.vfat mcopy mmd uuidgen e2fsck; do
  command -v "$h" >/dev/null || { echo "Falta la herramienta: $h (paquetes: fdisk e2fsprogs dosfstools mtools shim-signed grub-efi-amd64-signed uuid-runtime)" >&2; exit 1; }
done
[[ -d $RAIZ/boot && -L $RAIZ/vmlinuz && -L $RAIZ/initrd.img ]] || { echo "La raíz no tiene /boot ni los enlaces /vmlinuz y /initrd.img." >&2; exit 1; }

# Tamaño de la raíz: lo ocupado más un margen (el medio real se amplía al preparar el USB).
USADO=$(du -sb --apparent-size "$RAIZ" | cut -f1)
RAIZ_MIB=${3:-$(( (USADO * 12 / 10) / MIB + 768 ))}
TOTAL_MIB=$(( 1 + SOLH_ESP_MIB + RAIZ_MIB + 1 ))   # 1 MiB inicial (alineación) y 1 MiB final para la GPT de respaldo

# Identificadores propios: nada depende del orden de los discos ni de la entrada de arranque del fabricante.
UUID_RAIZ=$(uuidgen)
PARTUUID_ESP=$(uuidgen)
PARTUUID_RAIZ=$(uuidgen)
# Número de serie del volumen FAT (8 dígitos hexadecimales).
SERIE_ESP=$(uuidgen | tr -d - | cut -c1-8 | tr a-f A-F)

TRABAJO=$(mktemp -d "${TMPDIR:-/var/tmp}/solh-usb.XXXXXXXX")
trap 'rm -rf -- "$TRABAJO"' EXIT
mkdir -p "$TRABAJO/efi/EFI/BOOT"

# grub.cfg de la raíz. Sin os-prober ni update-grub: es estático y nunca ve otros discos.
mkdir -p "$RAIZ/boot/grub"
cat > "$RAIZ/boot/grub/grub.cfg" <<GRUBCFG
# Generado por scripts/empaquetar-usb.sh. Cambia las opciones aquí; la partición EFI no se toca.
set timeout=0
set default=0
insmod all_video
terminal_output console
# Las rutas /vmlinuz e /initrd.img son de esta partición, aunque el cargador haya llegado desde la partición EFI.
search --no-floppy --fs-uuid --set=root $UUID_RAIZ
# Arranque directo y silencioso: sin menú ni el aviso «Booting …» de GRUB (se imprime al arrancar una entrada de menú), y con loglevel=0 el kernel no
# escribe nada en pantalla (con quiet solo todavía muestra los errores, p. ej. los de la ACPI de la BIOS) y con systemd.show_status=false systemd no
# escribe sus líneas «[ OK ] …» ni al arrancar ni al apagar o reiniciar. Para el menú y el modo seguro, mantén pulsada Mayús
# al arrancar (si el equipo lo permite; si no, arranca directo siempre).
if keystatus --shift; then
    set timeout=-1
    menuentry 'SOLH' {
        linux /vmlinuz root=PARTUUID=$PARTUUID_RAIZ rw rootflags=noatime rootwait quiet splash loglevel=0 systemd.show_status=false rd.systemd.show_status=false vt.global_cursor_default=0 noresume systemd.gpt_auto=0
        initrd /initrd.img
    }
    menuentry 'SOLH (modo seguro, sin splash)' {
        linux /vmlinuz root=PARTUUID=$PARTUUID_RAIZ rw rootflags=noatime rootwait noresume systemd.gpt_auto=0 nomodeset
        initrd /initrd.img
    }
else
    linux /vmlinuz root=PARTUUID=$PARTUUID_RAIZ rw rootflags=noatime rootwait quiet splash loglevel=0 systemd.show_status=false rd.systemd.show_status=false vt.global_cursor_default=0 noresume systemd.gpt_auto=0
    initrd /initrd.img
    boot
fi
GRUBCFG

# Arranque cifrado: si la raíz está cifrada con LUKS, GRUB no puede leerla, así que el kernel y el initramfs van también en la partición
# EFI (EFI/solh/). Solo si caben; si no, la imagen no declara ARRANQUE_CIFRADO y `usb grabar --cifrar` la rechaza.
ARRANQUE_CIFRADO=0
KERNEL_REL=$(readlink "$RAIZ/vmlinuz"); INITRD_REL=$(readlink "$RAIZ/initrd.img")
KERNEL_ESP="$RAIZ/$KERNEL_REL"; INITRD_ESP="$RAIZ/$INITRD_REL"
if [[ -f $KERNEL_ESP && -f $INITRD_ESP ]] && (( ($(stat -c%s "$KERNEL_ESP") + $(stat -c%s "$INITRD_ESP")) / MIB + 24 < SOLH_ESP_MIB )); then
  ARRANQUE_CIFRADO=1
  mkdir -p "$TRABAJO/efi/EFI/solh"
  cp -- "$KERNEL_ESP" "$TRABAJO/efi/EFI/solh/vmlinuz"
  cp -- "$INITRD_ESP" "$TRABAJO/efi/EFI/solh/initrd.img"
else
  echo 'Aviso: el kernel y el initramfs no caben en la partición EFI: esta imagen no podrá arrancar con la raíz cifrada.' >&2
fi

# Cargador mínimo: encuentra la raíz por UUID y sigue con su grub.cfg. Si no la encuentra (raíz cifrada), usa el kernel de la partición EFI,
# y el initramfs pide la contraseña y abre la raíz (cryptopts) antes de montarla.
cat > "$TRABAJO/embebido.cfg" <<EMBEBIDO
set timeout=1
set default=0
if search --no-floppy --fs-uuid --set=raiz $UUID_RAIZ; then
    # root también: el grub.cfg de la raíz carga /vmlinuz e /initrd.img relativos a \$root (si no, los busca en la partición EFI).
    set root=\$raiz
    set prefix=(\$raiz)/boot/grub
    configfile (\$raiz)/boot/grub/grub.cfg
fi
if search --no-floppy --file --set=esp /EFI/solh/vmlinuz; then
    menuentry 'SOLH (cifrado)' {
        linux (\$esp)/EFI/solh/vmlinuz root=/dev/mapper/solh-raiz cryptopts=target=solh-raiz,source=PARTUUID=$PARTUUID_RAIZ,key=none,luks rw rootflags=noatime rootwait quiet splash noresume systemd.gpt_auto=0
        initrd (\$esp)/EFI/solh/initrd.img
    }
    # El par anterior lo deja «solh-admin esp sincronizar» al actualizar el kernel: por si el nuevo no arranca.
    if [ -f (\$esp)/EFI/solh/vmlinuz.anterior ]; then
        menuentry 'SOLH (cifrado, kernel anterior)' {
            linux (\$esp)/EFI/solh/vmlinuz.anterior root=/dev/mapper/solh-raiz cryptopts=target=solh-raiz,source=PARTUUID=$PARTUUID_RAIZ,key=none,luks rw rootflags=noatime rootwait quiet splash noresume systemd.gpt_auto=0
            initrd (\$esp)/EFI/solh/initrd.img.anterior
        }
    fi
fi
EMBEBIDO

SHIM=/usr/lib/shim/shimx64.efi.signed
MM=/usr/lib/shim/mmx64.efi.signed
GRUB_FIRMADO=/usr/lib/grub/x86_64-efi-signed/grubx64.efi.signed
if [[ -r $SHIM && -r $GRUB_FIRMADO && ${SOLH_SIN_SECUREBOOT:-0} != 1 ]]; then
  # Secure Boot: shim (firmado por Microsoft) carga el GRUB firmado por Debian, que solo acepta kernels firmados. El GRUB firmado busca
  # su configuración en EFI/debian/grub.cfg de la partición EFI: ahí va el mismo salto a la raíz por UUID.
  SOLH_ARRANQUE=secureboot
  mkdir -p "$TRABAJO/efi/EFI/debian"
  cp -- "$SHIM" "$TRABAJO/efi/EFI/BOOT/BOOTX64.EFI"
  cp -- "$GRUB_FIRMADO" "$TRABAJO/efi/EFI/BOOT/grubx64.efi"
  [[ -r $MM ]] && cp -- "$MM" "$TRABAJO/efi/EFI/BOOT/mmx64.efi"
  cp -- "$TRABAJO/embebido.cfg" "$TRABAJO/efi/EFI/debian/grub.cfg"
else
  command -v grub-mkstandalone >/dev/null && [[ -d /usr/lib/grub/x86_64-efi ]] || { echo 'Faltan shim-signed y grub-efi-amd64-signed (o grub-efi-amd64-bin para la variante sin firma).' >&2; exit 1; }
  echo 'Aviso: sin shim-signed y grub-efi-amd64-signed (o con SOLH_SIN_SECUREBOOT=1) el cargador no está firmado y exige Secure Boot desactivado.' >&2
  SOLH_ARRANQUE=sin-firma
  grub-mkstandalone --format=x86_64-efi --output="$TRABAJO/efi/EFI/BOOT/BOOTX64.EFI" \
    --modules='part_gpt part_msdos fat ext2 normal linux search search_fs_uuid configfile all_video keystatus echo test' \
    --locales='' --themes='' "boot/grub/grub.cfg=$TRABAJO/embebido.cfg"
fi

# Partición EFI (FAT32) y raíz (ext4), cada una en su archivo.
truncate -s "${SOLH_ESP_MIB}M" "$TRABAJO/esp.img"
mkfs.vfat -F 32 -n SOLH-EFI -i "$SERIE_ESP" "$TRABAJO/esp.img" >/dev/null
MTOOLS_SKIP_CHECK=1 mcopy -s -i "$TRABAJO/esp.img" "$TRABAJO/efi/EFI" ::/

truncate -s "${RAIZ_MIB}M" "$TRABAJO/raiz.img"
# -d copia la carpeta con propietarios, enlaces y atributos extendidos sin montar nada. Sin reservado para root: el medio es de uso personal.
mke2fs -q -t ext4 -L solh-raiz -U "$UUID_RAIZ" -m 1 -E lazy_itable_init=0,root_owner=0:0 -d "$RAIZ" "$TRABAJO/raiz.img"
e2fsck -fn "$TRABAJO/raiz.img" >/dev/null 2>&1

# Disco completo: GPT con las dos particiones a MiB exactos y los PARTUUID fijados.
truncate -s "${TOTAL_MIB}M" "$TRABAJO/disco.img"
sfdisk --quiet "$TRABAJO/disco.img" <<TABLA
label: gpt
unit: sectors
first-lba: 2048

start=2048, size=$((SOLH_ESP_MIB * 2048)), type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, uuid=$PARTUUID_ESP, name="SOLH-EFI"
start=$(( (1 + SOLH_ESP_MIB) * 2048 )), size=$((RAIZ_MIB * 2048)), type=0FC63DAF-8483-4772-8E79-3D69D8477DE4, uuid=$PARTUUID_RAIZ, name="SOLH-RAIZ"
TABLA
dd if="$TRABAJO/esp.img" of="$TRABAJO/disco.img" bs=1M seek=1 conv=notrunc status=none
dd if="$TRABAJO/raiz.img" of="$TRABAJO/disco.img" bs=1M seek=$((1 + SOLH_ESP_MIB)) conv=notrunc status=none
rm -f "$TRABAJO/esp.img" "$TRABAJO/raiz.img"

mv -- "$TRABAJO/disco.img" "$SALIDA"
( cd "$(dirname -- "$SALIDA")" && sha256sum "$(basename -- "$SALIDA")" > "$(basename -- "$SALIDA").sha256" )
printf 'RAIZ_UUID=%s\nRAIZ_PARTUUID=%s\nESP_PARTUUID=%s\nARRANQUE_CIFRADO=%s\n' "$UUID_RAIZ" "$PARTUUID_RAIZ" "$PARTUUID_ESP" "$ARRANQUE_CIFRADO" > "$SALIDA.ids"
echo "Imagen USB ($SOLH_ARRANQUE): $SALIDA (${TOTAL_MIB} MiB; raíz ${RAIZ_MIB} MiB)"
