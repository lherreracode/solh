# solh-bd

Bases de datos para **SOLH**: cliente de PostgreSQL, MySQL/MariaDB y SQLite. Explorar, consultar (**solo lectura por omisión**, impuesta por el propio motor), editar celdas y estructura con confirmación, importar y exportar SQL y CSV, diagrama de relaciones y conexiones cifradas.

Es un proyecto **independiente** de `solh/`, pero **solo funciona dentro de SOLH**: la interfaz se instala en el shell y el servicio lo arranca `solhd`. Se distribuye como paquete `.deb` desde el repositorio de SOLH y se instala desde la **Tienda**. Usa la biblioteca [`solh-complemento`](../solh-complemento).

## Qué lleva

| Pieza | Dónde queda en el sistema |
|---|---|
| `solh-bd` (servicio, Rust; drivers `postgres`, `mysql` y `rusqlite`) | `/usr/bin/solh-bd` |
| Interfaz (`ui/bd.js`, `ui/bd.css` y `ui/bd/*.js`) | `/usr/share/solh/shell/apps/bd/` |
| Manifiesto (`manifiesto.json`) | `/usr/share/solh/apps/bd.json` |

Depende de `libssl3t64`, `zlib1g`, `libzstd1` y `ca-certificates`. Su identificador es `bd` porque la API es `/api/bd/*`.

## Cómo funciona

`solhd` valida el token y el origen y le pasa las peticiones de `/api/bd/*` al servicio por un socket privado. Las contraseñas de conexión que **no** se guardan viven solo en la memoria de este servicio, así que no se apaga mientras haya una consulta en curso y espera **4 horas** sin uso antes de hacerlo (apagarlo antes obligaría a escribirlas de nuevo). Las conexiones guardadas siguen en `~/.config/solh/bases.json` (0600), con las contraseñas cifradas si se pidió guardarlas.

## Construir

```bash
cargo test                  # 9 pruebas
./construir-deb.sh          # sube la versión, arma el .deb y deja el repositorio firmado en ../dist/ (ver solh-discos/README.md)
```

## Preparar conexiones desde DBeaver

Herramienta de desarrollo (no se instala): `cargo run --release --example cifrar_conexiones -- --dbeaver ORIGEN.json SALIDA.json` convierte las conexiones exportadas de DBeaver y las cifra (Argon2id + ChaCha20-Poly1305) para cargarlas con «Importar». La contraseña del archivo va en `SOLH_CLAVE_EXPORT`. Más opciones en el encabezado de `examples/cifrar_conexiones.rs`.

## Conexión segura

Una conexión nueva a este equipo (`localhost`, `127.x`, `::1`) va sin cifrar; a cualquier otro servidor, **cifra y verifica el certificado**. Si el servidor usa una CA propia, indica su `.pem`; también se puede elegir a mano otra opción. Las conexiones ya guardadas o importadas conservan la que tenían.

## Solo lectura

En PostgreSQL y MySQL/MariaDB cada sentencia va sola en una transacción de solo lectura que siempre se deshace, y el servidor confirma que es una sola. Solo se admiten consultas (`SELECT`, `WITH`, `VALUES`, `TABLE`, `SHOW`, `EXPLAIN`, y `DESCRIBE` o `PRAGMA` según el motor), así que un `SET` no se conserva entre sentencias: para eso hay que activar la escritura. SQLite abre el archivo en solo lectura.

**No reemplaza los permisos de la base.** Una función con efectos fuera de la transacción (`dblink`, `pg_terminate_backend`, `INTO OUTFILE`) depende de lo que el usuario pueda hacer. En bases importantes, conectá con un rol de solo lectura.

Pruebas contra servidores desechables:

```sh
docker run --rm -d --name solh-pg -e POSTGRES_PASSWORD=solh -e POSTGRES_DB=solh -p 127.0.0.1:55432:5432 postgres:17
docker run --rm -d --name solh-my -e MARIADB_ROOT_PASSWORD=solh -e MARIADB_DATABASE=solh -p 127.0.0.1:53306:3306 mariadb:11
SOLH_BD_PG_PUERTO=55432 SOLH_BD_MYSQL_PUERTO=53306 cargo test --release no_deja_escribir -- --ignored
docker stop solh-pg solh-my
```

## Probar sin instalar

```bash
cargo build --release
target/release/solh-bd servir /tmp/solh-bd.sock
```


## Importar y exportar conexiones de DBeaver

En **Importar… → DBeaver (.dbp)**, elegí un archivo de proyecto. Se añaden las conexiones PostgreSQL, MySQL/MariaDB SQLite y Oracle compatibles con el complemento, con sus carpetas, usuarios y contraseñas disponibles. Los perfiles de red y otros motores no admitidos aparecen en el resumen de conexiones omitidas. Para SQLite se conserva la ruta al archivo de datos. Los scripts, los archivos de datos y los metadatos del proyecto quedan en el respaldo original.

En **Exportar… → DBeaver (.dbp)**, elegí una ruta dentro de tu carpeta personal. Podés incluir las contraseñas disponibles. DBeaver Community usa una clave de formato pública para estas credenciales. Si necesitás proteger la copia con tu propia contraseña, elegí **SOLH cifrado (.json)**.

En DBeaver, usá **Archivo → Importar → DBeaver → Proyectos** para abrir el .dbp.


## Oracle

El paquete instala `python3-oracledb` de Debian y usa el modo Thin. La conexión pide servidor, puerto, usuario y nombre del servicio Oracle. Se puede usar TCP o TCPS con los certificados de confianza del sistema. Las conexiones por SID, wallet o túnel quedan fuera de esta implementación.

Desde el explorador se pueden listar los esquemas, tablas y vistas accesibles. Las consultas Oracle se ejecutan de a un `SELECT` en una transacción de solo lectura. Los valores LOB se indican en la grilla con una etiqueta.
