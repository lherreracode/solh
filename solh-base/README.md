# solh-base

Piezas mínimas que comparten `solh/solhd`, `solh/comun` y los complementos de SOLH. Antes estaban copiadas en cada proyecto (PLAN-MEJORAS, C5).

| Módulo | Para qué |
|---|---|
| `bloquear` | Toma un `Mutex` aunque otro hilo haya fallado con él tomado |
| `procesos` | Esperar, vigilar y matar un proceso hijo con todo su grupo |
| `ordenes` | Órdenes externas detrás de un trait: `Reales` las ejecuta, `Simuladas` las anota (modo simulado y pruebas) |
| `entorno` | Entorno inyectable por hilo (`HOME`, XDG…): las pruebas lo aíslan con `con_casa` / `con_vars` sin tocar el proceso |
| `espacio` | `espacio_libre` y `falta_espacio`; el mensaje de error lo arma cada programa |
| `seguridad` | Solo con la característica `secretos`. Secretos en disco: clave maestra 0600 por dominio (nunca se reemplaza una que esté), cifrado ChaCha20-Poly1305 con AAD por dominio, escritura privada atómica y carpetas temporales privadas. La usan los complementos y las contraseñas FTP de `solhd` |

Sin características solo depende de `libc`: sin `serde`, sin cifrado y sin `catch_unwind`, porque la usan programas con `panic=abort` y con `panic=unwind`.
Características: `secretos` (el módulo `seguridad`, con `chacha20poly1305`, `base64` y `getrandom`) y `aislar-pruebas` (solo para `[dev-dependencies]`: ningún hilo sin entorno inyectado ve la carpeta personal real).
Lo que no está duplicado, o que depende de más cosas (tipos HTTP, el servidor del socket), queda en `solh-complemento` o en `solh/comun`.

Pruebas: `cargo test --all-features` y `cargo clippy --all-targets --all-features -- -D warnings` (sin `--all-features` no se compilan `seguridad` ni el aislamiento; `verificar.sh` ya las pasa).
