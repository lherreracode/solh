# Destino para la recuperación física
Rama: feat/destino-recuperacion · Entrega: ask-on-risk · Pruebas: cargo test · Previsión: ~330 líneas

## Specs

- S1. «quiero que me permita elegir donde guardar ese respaldo»: elegir una carpeta antes de preparar la recuperación de un dispositivo; comprobar allí el espacio y no escribir en el disco de origen.
- S2. «si ambos» y «si» a «¿Quieres que la imagen quede guardada como respaldo permanente en la carpeta elegida, junto con los archivos recuperados?»: conservar la imagen completa y los resultados en el destino elegido. No dejar imágenes incompletas como respaldos.

## Tasks

- T1 · S1–S2 · inline · implementado y verificado localmente, revisión nativa pendiente · feat(discos): guardar la recuperación en el destino elegido · validar destino, persistir ubicación, seleccionar desde el asistente y verificar. Riesgo: 1 y 2 (datos recuperados y escrituras en volúmenes elegidos por el usuario).

## Log

- L1. en so/solh-discos quiero que me permita elegir donde guardar ese respaldo @"/home/solh/Imágenes/Capturas de pantalla/Captura de pantalla 2026-12-09 12-20-27.png"
- Confirmaciones del usuario: «si ambos» y «si» a conservar el respaldo permanente.
- Engram no disponible; espejo pendiente.
- RED: el respaldo completo desaparecía tras el análisis. GREEN: `CARGO_NET_OFFLINE=true cargo test --quiet`: 69 correctas, 1 ignorada.
- Verificador independiente: S1 y S2 correctas con datos sintéticos; sin bloqueos. Se incorporaron sondas de sustitución del destino y eliminación de copias incompletas.
- `cargo fmt --check`, `node --check ui/discos.js`, `git diff --check`: correctos. `python3 -I pruebas/recuperacion_nombres.py`: mismo SHA-256, imagen intacta.
- Prueba gráfica y dispositivo físico: no ejecutadas. Reversión: revertir la unidad completa para recuperar la ubicación y limpieza anteriores; no borra los respaldos externos ya creados.
