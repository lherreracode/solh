# Preparación de versión y empaquetado

Estado: **versión `1.1.7` lista para construir, sin publicar**. Contiene todo lo de la 2.0 (interfaz con seis modos, jefes y minijefes nuevos, seis aeronaves y audio nuevo, todo activado por omisión; `?clasico` vuelve a la 1.0). Se numera `1.1.7` y no `2.0.0-rc.1` porque `construir-deb.sh` solo acepta `X.Y.Z` y porque Debian ordena `2.0.0-rc.1` *después* de `2.0.0` (el guion es una revisión, no un prerelease); un candidato correcto sería `2.0.0~rc.1`. Declarar la `2.0.0` estable requiere autorización expresa. Publicar con `./publicar.sh` y subir con `./subir.sh` es decisión de quien mantiene el repositorio.

## Checklist real

| Punto | Estado |
|---|---|
| Nombre `solh-juego-piloto`, arquitectura `all`, sección `games` | Revisado en `paquete.json` |
| Dependencias y servicio | Ninguno: solo interfaz y manifiesto; encaja con `solo_en_solh` |
| Rutas | `ui/` → `usr/share/solh/shell/apps/piloto/`; manifiesto → `usr/share/solh/apps/piloto.json` |
| Persistencia al actualizar | Las claves v1 se migran a los perfiles v2; no se borran los récords reconocibles |
| Scripts de mantenimiento | No los necesita el juego; `solo_en_solh` los añade el empaquetador |
| Integración con SOLH | Manifiesto con `modulo`, `css`, `icono` y `version`; sin cambios en otros proyectos |
| Funcionamiento offline | Sin fuentes, módulos ni recursos remotos; todo se sirve desde el paquete |
| Archivos temporales y herramientas | `herramientas/`, `pruebas/` y `docs/` no entran en el `.deb`; `paquete.json` empaqueta solo `ui/` y el manifiesto |
| Recursos duplicados | `paquete.json` copia `ui/` entero, así que los originales de referencia bajo `ui/piloto/*/originals` y `audio/originales` **sí entran** en el `.deb`. **Decisión: no se excluye nada**; es un juego y puede pesar lo que pese (~150 MB) |
| Firmado del repositorio | No se ha tocado `solh-repo/gnupg/`; no se ha generado `InRelease` |
| Suma SHA-256 del `.deb` | **No existe**: no se ha construido el paquete final; no se inventa una suma |
| Instalación en Debian limpio | **Pendiente**: no se ha probado |
| Publicación en la Tienda | **Pendiente y no autorizada** |

## Antes de una futura versión candidata

1. Repetir `node --test pruebas/*.test.js` y todas las pruebas de navegador.
2. Revisar visualmente las capturas y jugar en SOLH; escuchar y ajustar el audio.
3. Los parámetros (`?minijefes`, `?jefes`, `?aviones`, `?interfaz`, `?audio`) ya vienen activados por omisión; `?clasico` los apaga todos y `?sin-audio`, `?sin-jefes`… apagan uno. Nada más que decidir.
4. Construir el `.deb` con `./construir-deb.sh --sin-subir-version` y guardar la suma SHA-256 real del artefacto.
5. Probar instalación, actualización desde `1.1.6`, desinstalación y conservación del progreso en un entorno Debian limpio o equivalente.
6. Solo después de la autorización: `./publicar.sh` y `./subir.sh` desde la raíz del espacio de trabajo.

El cambio de versión de `solh-base` notifica a la Tienda de los equipos instalados; este paquete no toca `solh-base`, pero cualquier publicación se coordina con el repositorio compartido.
