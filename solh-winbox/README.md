# solh-winbox

Winbox LH para **SOLH**: administra routers **MikroTik** por la API RouterOS (puerto 8728, o 8729 con TLS; login moderno y MD5 antiguo): explorador de menús, tablas con filtro y vista en vivo, alta, edición y borrado, ping, traceroute y monitor de tráfico.

Es un proyecto **independiente** de `solh/`, pero **solo funciona dentro de SOLH**. Se distribuye como `.deb` desde el repositorio de SOLH y se instala desde la **Tienda** (usa [`solh-complemento`](../solh-complemento)).

| Pieza | Dónde queda |
|---|---|
| `solh-winbox` (servicio, Rust: API RouterOS y menús) | `/usr/bin/solh-winbox` |
| Interfaz del shell (`ui/winbox.js`, `ui/winbox.css`) | `/usr/share/solh/shell/apps/winbox/` |
| La aplicación web (`ui/web/`, se muestra en un marco) | `/usr/share/solh/shell/apps/winbox/web/` |
| Manifiesto | `/usr/share/solh/apps/winbox.json` |

Depende de `libssl3t64` y `ca-certificates`.

**Certificado del router:** la conexión usa API-SSL por defecto. Como los certificados de los routers son autofirmados, se recuerda el de la primera conexión a cada dirección (`~/.config/solh/winbox-huellas.json`) y, si cambia, no se envía la contraseña hasta que confirmes el nuevo. La primera conexión no se puede comprobar sola: compará la huella con `/certificate print detail` en el router. Para activar API-SSL en el router hacen falta un certificado y el servicio:

```
/certificate add name=api common-name=router key-usage=tls-server
/certificate sign api
/ip service set api-ssl certificate=api disabled=no
```

**Cómo funciona:** `solhd` valida el token y el origen y le pasa `/api/winbox/*` al servicio por un socket privado; la página `web/` usa el token del shell (mismo origen). `solhd` solo permite enmarcar `/apps/winbox/web/`. Las credenciales del router viven solo en la memoria del servicio: no se apaga mientras haya una conexión abierta y, si no, tras 30 minutos sin uso. Con `--simular` se ven los menús pero ninguna acción llega a una red.

```bash
cargo test                  # 8 pruebas (con un router simulado)
./construir-deb.sh
```
