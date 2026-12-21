# solh-cef

CEF (Chromium Embedded Framework) para el escritorio de SOLH. Reemplaza al WebKit de SOLH (`solh-webkit`) como motor web del visor (ver `../PLAN-CHROMIUM.md`). Se instala en `/usr/lib/solh-cef`.

- Es la distribución *minimal* oficial de CEF, sin compilar nada: `libcef.so` sin símbolos, SwiftShader, los `.pak`, ICU, la instantánea de V8 y las traducciones `es`, `es-419` y `en-US`. Ocupa unos 320 MB.
- Trae `LICENSE.txt` (CEF) y `CREDITS.html` (las licencias de Chromium).
- Trae el diccionario de español de Chromium en `Dictionaries/es-ES-3-0.bdic`. Chromium lo busca en la carpeta del perfil (`<root_cache_path>/Dictionaries/`) y, si no está, lo baja de Google. El visor tiene que copiarlo ahí al arrancar.
- `arbol/` (lo que se instala) y `descargas/` no se versionan. `preparar.sh` los arma.

## Construir

**Lo hace el usuario.**

```
./construir-deb.sh            # o ../construir-deb.sh cef (publica también solh-base, que pide esta versión exacta)
dpkg-deb -c ../dist/pool/main/s/solh-cef/solh-cef_*.deb
```

`construir-deb.sh` ejecuta `preparar.sh`, que hace esto:

1. Baja el archivo de CEF de `cef-builds.spotifycdn.com` y el diccionario.
2. Verifica el SHA-256 de los dos contra `paquete.json`. Si no coincide, no sigue.
3. Arma `arbol/`.

Para no bajar los 325 MB de nuevo en la máquina de desarrollo, se puede usar el archivo que bajó `cef-rs`:

```
SOLH_CEF_ARCHIVO=~/.local/share/cef/158.0.7/cef_binary_158.0.7+g8900448+chromium-158.0.8127.108_linux64_minimal.tar.bz2 ./construir-deb.sh
```

Necesita `curl`, `sha256sum`, `tar`, `bzip2` y `strip` (binutils), además de lo que pide todo `construir-deb.sh`.

## CEF con H.264 y AAC (compilación propia)

La distribución oficial (Spotify) **no trae códecs propietarios**: el motor no puede reproducir H.264 ni AAC, que es lo que usan los videos de WhatsApp Web (en `~/.local/share/solh/chrome_debug.log` sale `DEMUXER_ERROR_NO_SUPPORTED_STREAMS`). No hay una distribución de CEF ya compilada con ellos (CEF las publica sin códecs por las patentes), así que hay que compilarla. `../compilar-cef-codecs.sh` lo prepara; **lo ejecuta el usuario**.

**Licencias (orientativo, lo valida Legales):** distribuir un decodificador H.264/AAC puede requerir licencias de patentes según el país, y activar los códecs no las reemplaza. Resolverlo antes de publicar este paquete.

Requisitos (de la guía oficial de CEF, <https://chromiumembedded.github.io/cef/master_build_quick_start>): 16 GB de RAM como mínimo (32 recomendados), 200 GB de disco y Ubuntu 20.04+ o Debian 10+; Debian 13 no figura como probado. La guía estima unas 4 horas con 16 núcleos: en una máquina de 4 núcleos serán **muchas más** (sin medir). Con menos de 32 GB de RAM conviene tener swap, porque el enlace final de `libcef.so` consume mucha memoria.

```
../compilar-cef-codecs.sh comprobar       # RAM, disco, herramientas: no toca nada
../compilar-cef-codecs.sh dependencias    # una vez: paquetes de compilación de Chromium (sudo, pide confirmación)
../compilar-cef-codecs.sh compilar        # dentro de tmux: baja Chromium y CEF, compila y deja el resultado en cef-propio/
../compilar-cef-codecs.sh estado          # avance de la compilación
../compilar-cef-codecs.sh verificar       # ¿el libcef.so trae los códecs?
```

- Fija **CEF 158.0.7 sobre Chromium 158.0.8127.108**, la versión que pide el crate `cef = "=158.1.1"` del visor. Si el crate cambia, cambian `CEF_COMMIT` y `CHROMIUM_TAG` del script.
- `GN_DEFINES` es el de la guía oficial para Linux (`is_official_build=true use_sysroot=true symbol_level=1 is_cfi=false`) más `proprietary_codecs=true ffmpeg_branding=Chrome`. Esas dos opciones salen de las discusiones de CEF y Chromium (<https://github.com/chromiumembedded/cef/issues/3559>), **no** de la guía oficial. Si el enlace se queda sin RAM: `SOLH_CEF_GN_EXTRA="use_thin_lto=false" ../compilar-cef-codecs.sh compilar`.
- El script baja `automate-git.py` de la rama 8127 y comprueba su SHA-256 antes de ejecutarlo; si CEF lo cambia, se detiene. `dependencias` baja `install-build-deps.py` de la misma etiqueta de Chromium. Si se corta, volver a correr `compilar` retoma el trabajo.
- `verificar` es una **heurística**: la compilación sin códecs lleva el aviso «Proprietary codecs not enabled in this Chromium build» y la que los trae no. Comprobada con el libcef oficial (da «sin códecs»); el caso «con códecs» solo se confirma reproduciendo un video H.264 en la Vista web.

Empaquetar el resultado (en la máquina de SOLH, con `../compilar-cef-codecs.sh`, que también sirve para compilar en otra máquina):

```
# 1. copiar cef-propio/*.tar.bz2 y su .sha256 desde la otra máquina a ../cef-propio/ (el script imprime el SHA-256 al terminar de compilar)
../compilar-cef-codecs.sh integrar [ARCHIVO] [SHA256]
```

`integrar` hace, en orden: compara el SHA-256 con el que mostró la otra máquina; comprueba con `verificar` que trae códecs; lo copia a `cef-propio/` (no se versiona); actualiza `detalle` de `paquete.json`; corre `preparar.sh`; revisa `depende` contra las bibliotecas de `arbol/libcef.so` (`../compilar-cef-codecs.sh depende` lo hace solo) y se detiene si falta algún paquete; y construye el `.deb` con `../construir-deb.sh cef`. No sube `version`: la suben solos `construir-deb.sh` y `publicar.sh`.

Queda lo que solo hace una persona: instalar el `.deb` local y **reproducir un video H.264 de WhatsApp Web** (es la prueba real; `verificar` es una heurística). Si funciona, `../publicar.sh cef base`.

`preparar.sh`, sin variables, usa el archivo más reciente de `cef-propio/`; con `SOLH_CEF_PROPIO` usa el que se le diga, y con `SOLH_CEF_ARCHIVO` vuelve a la distribución oficial. Verifica el `.sha256` de al lado y rechaza el archivo si `verificar` dice que no trae códecs.

## Actualizar CEF

La versión de CEF tiene que ser la que usa el crate `cef` del visor. Por ejemplo, `cef = "=158.1.1"` corresponde a CEF 158.0.7: es lo que va después del `+` en la versión de `cef-dll-sys` (`158.1.1+158.0.7`), y es lo que baja en `~/.local/share/cef/`.

1. Buscar la versión nueva en `https://cef-builds.spotifycdn.com/index.json`: plataforma `linux64`, el archivo de tipo `minimal`, con `name` y `sha1`.
2. El sitio solo publica SHA-1: bajar el archivo, comprobar que `sha1sum` coincide con ese valor y recién entonces copiar el nombre a `cef_archivo` y la salida de `sha256sum` a `cef_sha256` en `paquete.json`. Cambiar la versión de CEF en `descripcion` y `detalle`.
3. Revisar las dependencias: `LC_ALL=C readelf -d arbol/libcef.so arbol/libvk_swiftshader.so | grep NEEDED`, y por cada biblioteca `dpkg -S`. Actualizar `depende`.
4. `./construir-deb.sh` y probar el visor.

Para cambiar el diccionario, actualizar `diccionario_url` y `diccionario_sha256`. Chromium arma la URL así: `https://redirector.gvt1.com/edgedl/chrome/dict/<idioma>-<versión>.bdic`, en minúsculas.

## Por qué así

- **Quita `solh-webkit` al instalarse**, con `Breaks` y `Replaces`. Es lo que recomienda Debian para reemplazar un paquete, y `solh-repo` no genera `Conflicts`. La Tienda lo permite: `CRITICOS`, en `../solh/sesion/src/tienda.rs`, deja quitar WebKit solo si la misma operación instala `solh-cef`. La actualización usa `full-upgrade`, que sí puede quitar paquetes.
- **Sin `Provides: solh-motor-web`:** el plan lo pedía, pero `solh-repo` no genera `Provides` y nada depende todavía de ese nombre.
- **Sin `chrome-sandbox`:**
  - El sandbox de Chromium usa espacios de nombres de usuario sin privilegios: `kernel.unprivileged_userns_clone=1`, lo normal en Debian 13.
  - En la etapa 0 se comprobó que los procesos de dibujo corren aislados y con seccomp (`../medicion-cef.md`).
  - Si alguna vez la imagen apaga esa opción, hay que agregar `chrome-sandbox` con SUID root.
