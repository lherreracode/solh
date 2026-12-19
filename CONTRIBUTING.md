# Cómo contribuir

Gracias por el interés. SOLH es un proyecto personal en desarrollo: los cambios son bienvenidos, pero se revisan con calma.

## Antes de empezar

1. Abre un *issue* contando qué quieres cambiar, sobre todo si es grande.
2. Lee los **principios de ingeniería** de [`AGENTS.md`](AGENTS.md): cada cosa justificada, uso mínimo de recursos, SOLID y buenas prácticas. Un cambio que no los cumple se rechaza o se pide corregir.

## Reglas básicas

- Cambios pequeños, un tema por *pull request*.
- Sin dependencias nuevas salvo que estén justificadas (qué resuelven y qué cuestan).
- Sin `unwrap`/`expect` en el camino de producción de Rust.
- El shell sigue siendo HTML, CSS y JavaScript planos, sin paso de compilación.
- Documentación, textos de interfaz y mensajes de commit en español.
- Si tocas `solhd`, `solh-correo`, `solh-bd`, `solh-oficina`, el cifrado de secretos (`solh-base`) o la API de complementos (`solh-complemento`), corre sus pruebas con `cargo test` (en `solh-base/` con `--features secretos`). Para el shell: `node --test scripts/probar-shell/*.test.mjs` dentro de `solh/`.
- Nunca incluyas secretos, claves ni datos personales. El repositorio se escanea con `gitleaks`.

## Licencia

Al contribuir aceptas que tu aporte se publique bajo la **GPL v3** del proyecto (ver [`LICENSE`](LICENSE)).

## Nota sobre la construcción

Los scripts para construir y arrancar SOLH están en el repositorio. Los de publicación al servidor y de verificación interna no (ver el README). Si tu cambio toca un script, indica cómo lo probaste.
