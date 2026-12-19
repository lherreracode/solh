# solh-correo

Correo para **SOLH**: varias cuentas IMAP/SMTP, bandeja que se lee sin conexión, cola de salida con reintentos, OAuth2 (PKCE), libreta de contactos, reglas, firmas múltiples, importar y exportar EML y mbox.

Es un proyecto **independiente** de `solh/`, pero **solo funciona dentro de SOLH**: la interfaz se instala en el shell y el servicio lo arranca `solhd`. Se distribuye como paquete `.deb` desde el repositorio de SOLH y se instala desde la **Tienda**. Usa la biblioteca [`solh-complemento`](../solh-complemento).

## Qué lleva

| Pieza | Dónde queda en el sistema |
|---|---|
| `solh-correo` (servicio, Rust; `src/correo/` es el motor: MIME, HTML seguro, cuentas, OAuth, almacén SQLite, IMAP, SMTP) | `/usr/bin/solh-correo` |
| Interfaz (`ui/correo.js`, `ui/correo.css`) | `/usr/share/solh/shell/apps/correo/` |
| Manifiesto (`manifiesto.json`) | `/usr/share/solh/apps/correo.json` |

Depende de `libssl3t64`, `zlib1g`, `libzstd1`, `ca-certificates`, `xdg-utils` (para abrir adjuntos), `python3` y `libnss3` (para leer los respaldos de Thunderbird).

## Cómo funciona

`solhd` valida el token y el origen y le pasa las peticiones de `/api/correo/*` al servicio por un socket privado. El manifiesto declara `"al_iniciar": true`: `solhd` lo arranca unos segundos después de empezar, para que la **cola de salida** se siga reintentando cada minuto aunque nadie tenga Correo abierto. El servicio **no se apaga mientras haya una sincronización en curso o envíos esperando** y, si no, después de una hora sin uso.

Los datos quedan donde siempre: cuentas cifradas en `~/.config/solh/correo/` y mensajes en SQLite en `~/.local/share/solh/correo/`. Instalar o quitar el paquete no los toca.

## Copias de configuración

En **Importar configuración**, puedes restaurar un JSON de SOLH Correo o importar de Thunderbird: **Elegir carpeta…** abre el selector para señalar la carpeta `.thunderbird` o el perfil que contiene `prefs.js` (una carpeta oculta se ve con «Mostrar ocultos»); también se puede escribir la ruta de un ZIP. La marca de cada cuenta omitida aparece al terminar. Se migran las cuentas IMAP compatibles, las firmas definidas en las preferencias, la libreta y las contraseñas IMAP recuperables. Las cuentas POP3 se pueden pasar a IMAP (SOLH Correo lo pregunta; el servidor debe tener IMAP activo) o dejar en Thunderbird. Las reglas, los perfiles de OAuth, las firmas de archivo y el correo local quedan en Thunderbird.

**Exportar configuración** guarda un JSON de SOLH Correo con cuentas, firmas, contactos, reglas y credenciales. El archivo es privado y las credenciales se guardan sin cifrar para que se puedan restaurar en otro equipo.

## Construir

```bash
cargo test                  # 60 pruebas del motor
./construir-deb.sh          # sube la versión, arma el .deb y deja el repositorio firmado en ../dist/ (ver solh-discos/README.md)
```

## Probar sin instalar

```bash
cargo build --release
SOLH_SIMULAR=1 target/release/solh-correo servir /tmp/solh-correo.sock   # sin red: carpetas y mensajes de ejemplo, OAuth de demostración
```
