# Mediciones de referencia

Línea base para comparar antes y después de cada optimización (ver los principios de [`AGENTS.md`](../AGENTS.md)). Cada medición lleva su fecha y el commit sobre el que se hizo. Al cambiar algo que afecte un número, se vuelve a medir y se agrega una fila nueva: no se sobrescribe la anterior.

- **Fecha:** 2026-12-18
- **Commit:** `d3965b3`
- **Equipo de construcción:** Intel Core i5-11400H, 15 GB de RAM, Debian 13

## Tamaño de la imagen

Imágenes construidas con `./construirqemu.sh` y `./construirusb.sh` (producción, Debian 13 trixie, amd64).

| Imagen | Paquetes | En disco | Comprimida (zip) |
|---|---|---|---|
| QEMU (`amd64-kiosk`) | 682 | 3,7 GiB reales (disco virtual de 7,9 GiB) | 1,52 GiB (1 628 738 629 bytes) |
| USB (`amd64-usb`) | 703 | 6,2 GiB (`solh-usb.img`: 6,6 GB, 6 625 951 744 bytes) | 1,80 GiB (1 929 041 079 bytes) |

Detalle de la imagen QEMU: `base.qcow2` 3,7 GiB reales, `initrd.img` 52 MiB y `vmlinuz` 12 MiB.

Notas:

- El `qcow2` solo ocupa lo que se escribió; su tamaño virtual (7,9 GiB) es el máximo del disco.
- La imagen USB es un disco completo con partición EFI y raíz ext4, por eso pesa más.
- «Paquetes» es el número de líneas de `packages.txt` de cada imagen: todos los de Debian instalados, no solo los de SOLH.

## Arranque y memoria en reposo

**Pendiente de medir.** Necesitan SOLH corriendo y no se pueden sacar construyendo.

Cómo medirlos, dentro de la VM (`./solh.sh`), con el escritorio ya en pantalla y sin abrir aplicaciones:

```bash
systemd-analyze                  # tiempo hasta el login: kernel + espacio de usuario
systemd-analyze blame | head     # qué servicios tardan más
free -m                          # memoria usada en reposo (columna «used»)
ps -eo rss,comm --sort=-rss | head -10   # los procesos que más memoria usan
```

Anotá también cuánta RAM y cuántos núcleos tenía asignada la VM (`solh.json`) y si usaba KVM.

| Dato | Valor |
|---|---|
| Tiempo de arranque (`systemd-analyze`) | _pendiente_ |
| Memoria usada en reposo (`free -m`) | _pendiente_ |
