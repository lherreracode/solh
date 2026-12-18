# solh-repo

Arma los paquetes `.deb` de SOLH y mantiene su **repositorio apt firmado**, que se publica en `https://solh.miraquehay.com/`. Es independiente de `solh/`: sirve para cualquier proyecto que traiga un `paquete.json` (el primero es [`solh-discos`](../solh-discos)).

No tiene dependencias de Rust: usa `dpkg-deb`, `apt-ftparchive`, `gzip`, `xz`, `gpg` y `sha256sum` del sistema.

## Uso

```bash
cargo build --release
./target/release/solh-repo clave-crear         # UNA vez: crea la clave que firma el repositorio
cd ../solh-discos
../solh-repo/target/release/solh-repo construir .    # compila y arma el .deb en ../dist/pool/
../solh-repo/target/release/solh-repo limpiar --conservar 3   # opcional: borra del pool las versiones viejas (deja las 3 más nuevas de cada paquete)
../solh-repo/target/release/solh-repo indice         # genera Packages, Release, InRelease, Release.gpg y solh.gpg
../solh-repo/target/release/solh-repo verificar      # comprueba firmas, tamaños y sumas como un cliente
```

Después se sube **toda** la carpeta `dist/` a `https://solh.miraquehay.com/` (con `rsync`, SFTP o lo que use el sitio; son archivos estáticos).

La raíz del subdominio ES el repositorio (no hay una carpeta `solh/` adentro). Conviene subir en este orden, para que ningún cliente vea un índice que apunta a un `.deb` que todavía no está:

```bash
rsync -av dist/pool/ USUARIO@HOST:RUTA/pool/
rsync -av --delete dist/dists/ USUARIO@HOST:RUTA/dists/
rsync -av dist/solh.gpg dist/solh.asc USUARIO@HOST:RUTA/
```

| Variable | Qué fija |
|---|---|
| `SOLH_REPO_DIR` | Carpeta del repositorio (por omisión `../dist`) |
| `SOLH_REPO_GNUPG` | Llavero con la clave de firma (por omisión `gnupg/` dentro de `solh-repo/`, ignorada por git) |
| `SOLH_REPO_CLAVE` | Huella de la clave, si el llavero tiene más de una |
| `SOLH_REPO_SIN_RED` | Compila con `cargo --offline` |

## El `construir-deb.sh` de cada proyecto

Lo común está en [`construir-comun.sh`](construir-comun.sh). El `construir-deb.sh` de cada proyecto solo define `AQUI` y lo carga; si necesita comprobar algo propio antes de tocar nada, define la función `comprobaciones_del_proyecto`.

## El índice caduca

`indice` firma el índice con 90 días de validez (`Valid-Until`), y los equipos tampoco aceptan uno más viejo que eso (`Valid-Until-Max` en su `solh.sources`). **Hay que publicar al menos una vez cada 90 días** o dejan de recibir actualizaciones. Para renovar la fecha sin construir paquetes: `./publicar.sh --refirmar` desde la carpeta común; `./publicar.sh` avisa cuando quedan menos de 30 días.

## La clave

`clave-crear` genera una clave RSA 4096 **sin contraseña y sin vencimiento** en `solh-repo/gnupg/`. **Guardá una copia de esa carpeta en un lugar seguro y privado**: quien la tenga puede firmar paquetes que las imágenes de SOLH van a aceptar, y sin ella no se pueden publicar actualizaciones (habría que repartir una clave nueva). Nunca se sube al sitio; lo que se publica es solo la parte pública (`solh.gpg` y `solh.asc`).

`solh.gpg` también hay que copiarlo a `solh/profiles/kiosk/repo/solh.gpg` para que la imagen de SOLH lo instale en `/usr/share/keyrings/` (ver el README de esa carpeta).

## Estructura del repositorio

```text
dist/
  solh.gpg  solh.asc                    clave pública (binaria y en texto)
  dists/trixie/{InRelease,Release,Release.gpg}
  dists/trixie/main/binary-amd64/{Packages,Packages.gz,Packages.xz}
  pool/main/<inicial>/<paquete>/<paquete>_<versión>_<arq>.deb
```

Suite `trixie`, componente `main`, arquitecturas `amd64` y `arm64`. En el cliente: `profiles/kiosk/repo/solh.sources` de SOLH.

## `paquete.json`

```json
{ "paquete": "solh-discos", "version": "1.0.0", "arquitectura": "amd64",
  "mantenedor": "Nombre <correo>", "descripcion": "una línea", "detalle": "texto largo",
  "depende": ["udisks2"], "solo_en_solh": true,
  "cargo": { "binario": "solh-discos", "destino": "usr/bin/solh-discos" },
  "archivos": [ { "origen": "ui/discos.js", "destino": "usr/share/solh/shell/apps/discos/discos.js" } ] }
```

Se validan nombre, versión, arquitectura, dependencias y que ningún destino salga de la raíz del paquete. Con `solo_en_solh` el paquete lleva un `preinst` que se niega a instalarse si no existe `/usr/share/solh/shell/index.html`.

## Pruebas

`cargo test` arma un paquete de mentira con una clave de usar y tirar, lo indexa, lo firma y lo verifica, y comprueba que un `.deb` o un `Release` alterados no pasan. Además se probó a mano que `apt-get update` acepta el repositorio firmado y rechaza uno al que se le cambia un byte.
