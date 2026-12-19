#!/usr/bin/env bash
# Preparación única del anfitrión Linux para acelerar QEMU.
set -Eeuo pipefail
[[ $(uname -s) == Linux ]] || { echo 'Solo para Linux.' >&2; exit 1; }
[[ $EUID == 0 ]] || { echo 'Ejecutar: sudo ./scripts/habilitar-kvm.sh' >&2; exit 1; }
SOLH_USER=${SUDO_USER:-}
[[ -n "$SOLH_USER" && "$SOLH_USER" != root ]] || { echo 'Ejecutar desde tu usuario normal usando sudo.' >&2; exit 1; }
if grep -qw vmx /proc/cpuinfo; then
  modprobe kvm_intel
elif grep -qw svm /proc/cpuinfo; then
  modprobe kvm_amd
else
  echo 'No se expone virtualización de CPU. Revisar BIOS/UEFI o virtualización anidada.' >&2
  exit 1
fi
[[ -c /dev/kvm ]] || { echo 'El módulo no creó /dev/kvm. Revisar BIOS/UEFI y registros del kernel.' >&2; exit 1; }
getent group kvm >/dev/null || groupadd --system kvm
usermod -aG kvm "$SOLH_USER"
echo 'KVM habilitado. Cierra sesión y vuelve a entrar para aplicar el grupo kvm.'
echo 'Después ejecuta ./solh.sh. No ejecutar QEMU como root.'
