# editor-solapas-web
Objetivo: en el Editor, YouTube, Teams y WhatsApp abren cada uno su propia solapa web; si ya está abierta, se trae al frente (una por sitio).
Rama: feat/equipos-enlazados · Entrega: ask-on-risk · Pruebas: cargo test (visor, lo corre el usuario), node scripts/probar-shell. Espejo Engram: pendiente (servidor no disponible).

## Specs
- S1: «cada botón abre su solapa y, si ya está abierta, la trae al frente (una por sitio»
- S2: «se tienen que abrir en pestañas separadas no en la misma»
- S3 (supuesto): el «+» sigue abriendo una solapa web genérica; el perfil (cookies) se comparte, para no perder la sesión de WhatsApp existente.
- S4 (supuesto): tope de solapas web simultáneas.

## Tasks
- T1 (S1,S2,S3,S4) visor: `instancia` en los mensajes, clave por instancia, perfil compartido. Ruta: inline. Estado: código escrito, sin compilar (lo compila el usuario)
- T2 (S1,S2) shell: una vista por solapa (vista_web.js, editor.js, webapp.js `vigilar` con `instancia`/`activa`). Ruta: inline. Estado: escrito, sin probar
- T3 (S1,S2) pruebas de Rust (webapps.rs), scripts/probar-shell/pasos/editor.mjs, README. Ruta: inline. Estado: escrito, sin correr

## Log
- L1 (2026-12-06): «tambien ... en el editor aparecen los tres botones de youtube teams y whatsaap y andan bien pero se tienen que habrir en pestañas separadas no en la misma»
- L2 (2026-12-06): «cada botón abre su solapa y, si ya está abierta, la trae al frente (una por sitio»
- Mapa del visor/shell: ver informe del explorador (claves por Def.id en webapps.rs:331-336, 431-434; un solo huecoWeb/vistaWeb en vista_web.js).
