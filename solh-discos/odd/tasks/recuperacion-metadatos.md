# Recuperación por metadatos (Etapa 3 del plan de recuperación)
Objetivo: recuperar archivos borrados con su nombre y carpeta original (Sleuth Kit: `mmls` + `tsk_recover`) sobre la copia/imagen, sin tocar el original.
Rama: la actual de `solh-discos`. Entrega: `ask-on-risk`. Pruebas: `cargo test --release` (las corre el usuario; no se compila desde el asistente).

## Specs
- S1. Método nuevo «nombres»: `tsk_recover` sobre la imagen (solo lectura), una partición por orden, sin shell, `env -i`, `prlimit`, plazo y presupuesto de salida como PhotoRec.
- S2. El índice conserva el nombre y la ruta originales (saneados); `$OrphanFiles` se ignora; el método por firmas no cambia.
- S3. API: `metodo` en el plan (`firmas` por omisión, `nombres`); `capacidad` informa los métodos disponibles; la dependencia es el paquete `sleuthkit`.
- S4. UI: elegir «Buscar archivos borrados con sus nombres» y ver nombre/carpeta en los resultados; avisar que FAT32 pierde el primer carácter del nombre.
- S5. Exportar con el nombre original, sin sobrescribir (un nombre repetido recibe « (2)»).
- S6. README y PLAN-RECUPERACION-DATOS.md (§5/§7) actualizados; licencias de Sleuth Kit (CPL/IPL/GPL) a validar por Legales.

## Tasks
- [x] T1 (S1,S2,S5) motor y salida: `recuperacion/metadatos.rs`, índice v2, exportar. inline. Verificado: rustfmt y sintaxis; `pruebas/recuperacion_nombres.py` OK con Sleuth Kit real. `cargo test` pendiente (lo corre el usuario).
- [x] T2 (S3) plan/capacidad/herramientas/paquete. inline (sin compilar)
- [x] T3 (S4) interfaz. inline (`node --check` OK; falta verla en el visor)
- [x] T4 (S6) docs. inline (README, plan §5/§7)

## Log
- L1 (2026-12-06) usuario: «segui con la etapa 3»; «sí, usá sleuthkit».
- L2 Espejo Engram pendiente: el servidor engram no conecta (ENOENT).
- L3 Sin commits todavía: el usuario no los pidió en esta etapa.
