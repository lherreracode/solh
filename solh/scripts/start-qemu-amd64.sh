#!/bin/sh
set -eu

error() {
    printf '%s\n' "$*" >&2
    exit 1
}

con_privilegios() {
    if [ "$(id -u)" -eq 0 ]; then
        "$@"
    else
        command -v sudo >/dev/null 2>&1 || error "Necesitás sudo para instalar QEMU."
        sudo "$@"
    fi
}

qemu_con_ventana() {
    command -v qemu-system-x86_64 >/dev/null 2>&1 &&
        qemu-system-x86_64 -display help | grep -qx "$pantalla"
}

instalar_qemu() {
    printf '%s\n' "Instalando QEMU con soporte gráfico…"
    if [ "$pantalla" = cocoa ]; then
        command -v brew >/dev/null 2>&1 ||
            error "Instalá Homebrew para que start.sh pueda instalar QEMU."
        brew install qemu
    elif command -v apt-get >/dev/null 2>&1; then
        con_privilegios apt-get update
        con_privilegios apt-get install qemu-system-x86 qemu-system-gui
    elif command -v dnf >/dev/null 2>&1; then
        con_privilegios dnf install qemu-system-x86 qemu-ui-gtk
    elif command -v pacman >/dev/null 2>&1; then
        con_privilegios pacman -S --needed qemu-desktop
    else
        error "Instalá qemu-system-x86_64 con soporte GTK y volvé a ejecutar start.sh."
    fi
}

cd "$(dirname "$0")"
for archivo in base.qcow2 vmlinuz initrd.img; do
    [ -f "$archivo" ] && [ -r "$archivo" ] && [ -s "$archivo" ] ||
        error "Falta $archivo, está vacío o no se puede leer."
done

case "$(uname -s)" in
    Linux) pantalla=gtk ;;
    Darwin) pantalla=cocoa ;;
    *) error "Este script requiere Linux o macOS." ;;
esac

if ! qemu_con_ventana; then
    instalar_qemu
    qemu_con_ventana || error "QEMU no está disponible con soporte gráfico ($pantalla)."
fi

set -- -accel tcg -cpu max
if [ "$(uname -m)" = x86_64 ]; then
    if [ "$pantalla" = gtk ] && [ -r /dev/kvm ] && [ -w /dev/kvm ]; then
        set -- -accel kvm -accel tcg
    elif [ "$pantalla" = cocoa ]; then
        set -- -accel hvf -accel tcg
    fi
fi

exec qemu-system-x86_64 "$@" -name SOLH -machine q35 -m 4096 -smp 2 \
    -kernel vmlinuz -initrd initrd.img \
    -append 'root=/dev/vda rw rootfstype=ext4 quiet splash console=tty0' \
    -drive file=base.qcow2,format=qcow2,if=virtio,discard=unmap,detect-zeroes=unmap \
    -display "$pantalla" -vga none -device virtio-vga \
    -device qemu-xhci -device usb-tablet -device virtio-rng-pci \
    -nic user,model=virtio-net-pci
