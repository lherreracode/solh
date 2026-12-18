# solh-discos

Discos para **SOLH**: lista y formatea pendrives, tarjetas SD y discos USB (FAT32, exFAT, NTFS, ext4; cifrado LUKS2 opcional), crea **USB arrancables** de Linux, Windows y otros sistemas, y **busca archivos borrados** en una imagen de un disco, sin salir del escritorio.

Es un proyecto **independiente** de `solh/`, pero **solo funciona dentro de SOLH**: la interfaz se instala en el shell de SOLH y el servicio lo arranca `solhd`. Se distribuye como paquete `.deb` desde el repositorio de SOLH y se instala desde la **Tienda**.

## Qué lleva

| Pieza | Dónde queda en el sistema |
|---|---|
| `solh-discos` (servicio, Rust) | `/usr/bin/solh-discos` |
| Interfaz (`ui/discos.js`, `ui/discos.css`) | `/usr/share/solh/shell/apps/discos/` |
| Manifiesto (`manifiesto.json`) | `/usr/share/solh/apps/discos.json` |
| Regla de polkit (`polkit/50-solh-discos.rules`) | `/etc/polkit-1/rules.d/50-solh-discos.rules` |

Depende de `udisks2`, `dosfstools`, `exfatprogs`, `ntfs-3g`, `xz-utils`, `zstd`, `wimtools`, `dmg2img`, `testdisk` (PhotoRec) y `sleuthkit` (para recuperar archivos, por contenido y con nombres).

## Cómo funciona

`solhd` es la única puerta de entrada: valida el token de sesión y el origen de cada petición a `/api/discos/*` y se la pasa a `solh-discos` por un socket Unix privado (`$XDG_RUNTIME_DIR/solh-discos.sock`, modo 0600). Lo arranca cuando hace falta (`solh-discos servir`) y el servicio se apaga solo después de 3 minutos sin uso ni formateos en curso. No escucha en la red.

Las barreras de seguridad están en el servicio y se vuelven a comprobar al ejecutar: cualquier disco (USB o interno) salvo el del sistema y los de solo lectura, hay que escribir el nombre del dispositivo y su tamaño y número de serie deben coincidir, nada pasa por una shell, un solo formateo a la vez y las claves no se registran.

## USB arrancable

«Crear USB arrancable…» (en el disco elegido o en su menú contextual) graba un sistema operativo en un dispositivo entero. Ofrece las imágenes de Descargas, Escritorio y la carpeta personal, o acepta una ruta escrita. Qué hacer se decide por el contenido del archivo, no por su extensión (`src/discos/imagen.rs`):

- **Imagen tal cual** (Linux, BSD, ChromeOS Flex, Raspberry Pi y casi todos los demás): ISO híbridas (con MBR o GPT en su área de sistema) e imágenes de disco, también comprimidas con xz, gzip o zstd, y `.dmg` (por `dmg2img`). Se escriben byte a byte en el disco abierto con udisks2 (`Block.OpenDevice`, de uso exclusivo) y, si no se desmarca, se vuelven a leer y se comparan con la imagen.
- **Windows** (UEFI): una ISO no híbrida con UDF se monta de solo lectura en un dispositivo de bucle (`Manager.LoopSetup`). Si trae `sources/install.wim` (o `.esd`) y `efi/boot/bootx64.efi`, el disco recibe una tabla GPT y una partición FAT32 con los archivos; un `install.wim` de más de 4 GB se parte en `.swm` con `wimlib-imagex split`. Todo se comprueba antes de tocar el disco. No arranca en BIOS antiguas.
- **macOS**: el instalador oficial solo se puede crear desde una Mac (`createinstallmedia`). Un `.dmg` se graba como cualquier imagen de disco.
- Una ISO no híbrida sin UDF (solo para CD o DVD) se rechaza.

Se aplican las mismas barreras que al formatear (no del sistema, nombre escrito, tamaño y serie), sobre el disco entero, nunca sobre una partición. Abrir un disco para escribirlo es la acción de polkit `org.freedesktop.udisks2.open-device`, que udisks2 reserva al administrador. Por eso el paquete instala una regla que permite abrir, formatear, eliminar particiones y montar cualquier disco conectado, interno o extraíble (`open-device`, `modify-device`, `filesystem-mount` y sus variantes `-system`) y tomar posesión de sus archivos (`filesystem-take-ownership`), a un miembro del grupo `sudo` en su sesión local activa, desde cualquier programa de esa sesión. polkitd corre sin privilegios y no puede leer `/proc/<pid>/exe` de otro usuario, así que no hay forma fiable de limitarlo al servicio de Discos (la versión anterior lo intentaba y negaba siempre los discos internos). Nunca se permite sobre el disco del sistema. Si SOLH corre desde un USB, ese disco es extraíble para udisks2: la regla lo reconoce con `lsblk` (lleva `/`, `/boot`, `/usr`, `/var`, `/home` o memoria de intercambio) y no lo permite, ni a sus particiones; si no puede comprobarlo, tampoco.

## Recuperar archivos

«Recuperar archivos…» (botón de la columna lateral) busca archivos borrados, o de un disco reformateado, **en una imagen** (Etapa 1 del [plan de recuperación](../docs/solh-discos/PLAN-RECUPERACION-DATOS.md)) o, desde el detalle de un dispositivo extraíble, **en una copia que SOLH hace del dispositivo** (Etapa 2, abajo). El análisis nunca corre sobre el dispositivo. Es «intentar recuperar»: lo sobrescrito no vuelve y no se promete ningún porcentaje.

1. **Elegir imagen y tipos.** Una imagen local sin comprimir (IMG, RAW o ISO) y los tipos PNG, JPEG, PDF, ZIP, Word (DOC y DOCX), Excel (XLS y XLSX) y RAR. DOCX y XLSX se buscan con el detector de ZIP de PhotoRec (por eso al elegirlos también aparecen ZIP) y XLS con el de DOC; la extensión final la pone PhotoRec según el contenido. Se rechazan los enlaces simbólicos, las carpetas, las tuberías y los archivos vacíos o comprimidos. El plan guarda la identidad del archivo (dispositivo, inodo, tamaño y fecha), vale 10 minutos y se gasta una vez; si la imagen cambia antes de empezar o durante el análisis, no se acepta o el trabajo queda «fallido».
2. **Analizar.** PhotoRec corre sin shell, con `env -i`, límites de `prlimit` (archivos abiertos, tamaño de archivo, sin volcado de memoria), plazo y un tope de bytes de salida; cancelar mata su grupo de procesos. El avance sale de los archivos y bytes que ya hay en disco, no del texto de PhotoRec. Uno solo a la vez; el servicio no se apaga mientras corre.
3. **Revisar y exportar.** Los resultados son **candidatos**, con nombres generados (`recuperado-00001.png`), paginados de a 50. No se abren ni se muestran. Se exportan a la carpeta personal o a una unidad en `/run/media`, con descriptores relativos al destino, sin seguir enlaces, sin sobrescribir y con permisos 0600.

### Desde un dispositivo extraíble (Etapa 2)

Botón «Recuperar archivos…» del detalle del dispositivo. Elige una carpeta existente en tu carpeta personal o en otra unidad montada en `/run/media`. Discos crea una carpeta privada `solh-recuperacion-<id>` en ese destino. Dentro guarda la **copia** del dispositivo entero a `imagen.raw` en la carpeta del trabajo y los archivos que encuentre al analizarla. Estados: `adquiriendo` → `analizando` → `terminado` (o `cancelando` → `cancelado`, `parcial`, `fallido`).

- **Solo lectura.** Se abre con `Block.OpenDevice("r")` y `O_EXCL`; el descriptor se comprueba con `fcntl` (`O_RDONLY`) y se marca `FD_CLOEXEC`. No se monta, formatea, repara ni escribe nada. No hay escritura posible desde recuperación: el rasgo `Origen` solo expone `Read` y el tamaño. **Permisos (polkit, `50-solh-discos.rules`):** cualquier proceso de la sesión abre cualquier disco, interno o extraíble (polkit no recibe el modo de apertura, así que también podría abrirlo para escribir). En ningún caso se autoriza el disco del sistema. El servicio solo abre internos en `"r"`, y formatear y grabar se ofrecen en cualquier disco que no sea el del sistema ni de solo lectura (`Disco::permitido`).
- **Sirve cualquier disco conectado** (extraíble o interno, también protegido contra escritura), excepto lo siguiente. **Se rechaza** (se revisa al preparar el plan y otra vez al arrancar): el disco del sistema en marcha (también si SOLH arrancó desde ese USB), el disco que guardaría los resultados (no se copia un disco sobre sí mismo), un dispositivo sin medio, una partición suelta (se elige el dispositivo completo), un tamaño o una serie distintos de los que viste y cualquier dispositivo con algo montado o un volumen cifrado abierto, incluida una segunda partición. Mientras dura el trabajo, formatear y grabar quedan bloqueados (hay un solo trabajo a la vez en todo Discos).
- **Espacio.** Se reserva el doble del dispositivo más 64 MiB (la imagen y, en el peor caso, otro tanto de resultados, en el mismo volumen). Los bloques de ceros quedan como huecos del archivo.
- **Errores.** Ante el primer error de lectura la copia se detiene (no reintenta ni salta sectores), borra la imagen incompleta y el trabajo queda `fallido` con código `origen_error` (`origen_corto` si el dispositivo se desconectó, `escritura` si no se pudo guardar). Cancelar también borra la copia parcial. Con un medio dañado conviene un servicio especializado: la imagen tolerante a errores es la Etapa 4.
- **El respaldo completo se conserva** en el destino elegido, aunque el análisis falle o se cancele después de la copia. Puedes volver a analizar `imagen.raw` sin leer el dispositivo otra vez. Los clientes antiguos que no envían `destino` mantienen la limpieza automática.
- **Probarlo en un USB descartable** (no corre en `cargo test`): `python3 pruebas/origen_solo_lectura.py hash /dev/sdb` antes y después de recuperar desde la interfaz (los SHA-256 tienen que coincidir y escribir en el descriptor tiene que fallar); `… rechazado /dev/vda` (disco del sistema) y `… rechazado /dev/sdb` con una partición montada, que el sistema tiene que negar.

### Con nombres y carpetas (Etapa 3)

Al preparar el plan se elige el método (`metodo` en `POST plan`; la interfaz solo lo pregunta si el sistema ofrece los dos): **por contenido** (`firmas`, PhotoRec, el de siempre) o **con nombres** (`nombres`, Sleuth Kit). El segundo lee los metadatos del sistema de archivos de la misma imagen o copia: `mmls` detecta las particiones (solo lectura; no se escribe ninguna tabla; sin tabla se usa la imagen entera) y `tsk_recover -o <sector>` deja los archivos borrados de cada una en `archivos/p<N>/`, con su carpeta y su nombre. Corre con las mismas garantías que PhotoRec (sin shell, `env -i`, `prlimit`, plazo, tope de bytes, cancelar mata el grupo).

- **Qué cambia en los resultados.** Cada candidato lleva `original` (carpeta y nombre del disco, saneados: sin separadores ni caracteres de control, solo se muestran como texto) y se exporta con ese nombre; si ya hay uno igual en el destino queda «nombre (2).ext», nunca se sobrescribe. `$OrphanFiles` (entradas sin carpeta madre) no se indexa. El índice acepta solo rutas `archivos/p<N>/…` sin `.`, `..`, separadores ni controles.
- **Límites conocidos.** En FAT32 un archivo borrado pierde la primera letra de su nombre. Si el disco se reformateó o se escribió encima suele no quedar nada que leer: ahí sigue sirviendo la búsqueda por contenido. Sleuth Kit no entiende LUKS/BitLocker (hay que descifrar antes), ni los sistemas que no soporta: esa partición se omite y las demás se recuperan. Por nombres no se filtra por tipo. ext4 se ofrece igual, pero con menos garantías (extensiones borradas por el kernel): solo se prometen FAT32, NTFS y exFAT hasta validar más sistemas.
- **Licencias.** Sleuth Kit se publica bajo CPL/IPL/GPL según el componente; la redistribución como dependencia del paquete la tiene que validar Legales.
- **Probarlo:** `python3 -I pruebas/recuperacion_nombres.py` (FAT32 con tabla MBR, un archivo borrado en una carpeta: vuelve con su carpeta y su contenido, SHA-256 igual, imagen intacta; se salta si faltan las herramientas).

Los trabajos viven en `~/.local/share/solh/recuperacion/<id>/` (0700) con su estado y su índice, así que sobreviven a que el servicio se apague; no hay reanudación: un análisis que figuraba en curso al reiniciar queda «fallido (interrumpido)». «Eliminar el trabajo» borra la carpeta local. Si elegiste un destino, «Olvidar el trabajo» solo borra la referencia local, no el respaldo ni los resultados. Para volver a consultar el trabajo tras un reinicio del servicio, la misma unidad debe estar montada en la misma ruta. API (todo bajo `/api/discos/recuperacion/`): `GET capacidad`, `GET dispositivos` (los discos que se pueden elegir), `POST plan` (`{imagen}` o `{dispositivo, tamano, serie, destino?}`, y opcional `metodo`: `firmas` o `nombres`), `POST trabajos`, `GET trabajo?id=`, `POST cancelar`, `GET resultados?id=&cursor=&limite=`, `POST exportar`, `POST eliminar`. Límites conocidos: no hay aislamiento por espacios de nombres (solo los límites de arriba), no se validan los formatos (todo es «candidato») y la matriz de qué recupera de verdad está en `pruebas/recuperacion_formateo.py`.

## Revisar superficie y reparar sectores

«Revisar superficie…» (botón del detalle de un disco y menú contextual) hace tres cosas. El código está en `src/discos/superficie.rs`.

- **SMART**: lee de udisks2 (`Drive.Ata`) los sectores reasignados (5), pendientes (197) e incorregibles (198), la temperatura y las horas de uso, y da un veredicto: bien, atención o cambiar el disco. Pendrives, lectores de tarjetas y discos NVMe no lo informan por este medio.
- **Revisión de superficie**: lee el disco entero en solo lectura (`OpenDevice("r")`, uso exclusivo) por trozos de 1 MiB. Un trozo que falla se relee de a 4 KiB para ubicar los sectores ilegibles, y la revisión sigue. El mapa tiene hasta 2000 cuadros; cada uno muestra lo peor de su tramo: sin leer, se lee bien, lento (más de 300 ms: el disco reintentó), reparado o ilegible. Se puede cancelar.
- **Reparar (opcional)**: escribe ceros **solo** en los sectores ilegibles (`OpenDevice("rw")`) y los relee. Al escribirlos, el disco los reemplaza por sectores de reserva; lo que tenían ya no se podía leer. Pide escribir el nombre del disco. Ningún programa repara un sector físicamente: si los reasignados siguen subiendo, hay que copiar los datos y cambiar el disco.

Barreras: nunca el disco del sistema; el disco entero, no una partición; nada montado; tamaño y serie iguales a los que viste; un solo trabajo a la vez en todo Discos.

## Solo en SOLH

El paquete se niega a instalarse si no encuentra SOLH (`/usr/share/solh/shell/index.html`): ver `preinst` generado por `solh-repo` (campo `solo_en_solh` de `paquete.json`).

## Construir y publicar

El script del proyecto hace todo:

```bash
./construir-deb.sh                      # sube la versión, compila, arma el .deb y deja en ../dist/ el repositorio apt COMPLETO y firmado
./construir-deb.sh --publicar           # además lo sube por rsync/SSH (opcional; ver publicar.conf) y comprueba lo publicado
./construir-deb.sh --publicar --simular # muestra qué subiría por rsync, sin subir nada
```

**Publicar a mano por FTP:** corrés `./construir-deb.sh` y subís **todo el contenido de `/var/www/html/SO/dist/`** a la raíz web de `https://solh.miraquehay.com/`: primero la carpeta `pool/`, después `dists/` y al final `solh.gpg` y `solh.asc` (así ningún cliente ve un índice que apunta a un `.deb` que todavía no está). Sobrescribí lo que ya exista y no borres las versiones viejas de `pool/`. Esa carpeta es la raíz del repositorio y se comparte con los demás proyectos de SOLH (otra ubicación: `SOLH_DIST=/ruta`); lo que contiene es sólo público: la clave de firma vive en `solh-repo/gnupg/`, fuera de `dist/`.

**La versión sube sola.** Cada vez que corrés el script, el último número sube uno (`1.0.0` → `1.0.1`) y se escribe igual en `paquete.json`, `manifiesto.json`, `Cargo.toml` y `Cargo.lock`, así apt siempre ve una actualización. Si el build falla, las cuatro vuelven a la versión anterior. Para otro número: `--version 1.2.0` (sube minor o major a mano); para repetir el build sin cambiar nada: `--sin-subir-version`. Antes de indexar, el script **limpia las versiones viejas**: deja en `dist/pool/` las **3 más nuevas** de cada paquete (`--conservar N` cambia el número, `--no-limpiar` no borra nada); apt elige siempre la más nueva. Ojo: subir por FTP no borra lo que ya está en el servidor, así que los `.deb` viejos que limpiaste localmente siguen allí hasta que los borres a mano (es inofensivo: el índice ya no los lista).

Para `--publicar` hace falta un `publicar.conf` (copiá `publicar.conf.ejemplo`; no se versiona) con el destino de rsync (`usuario@host:/raíz/web/`), la URL pública, el puerto SSH y la clave privada de subida. Al terminar baja cada archivo por la URL y compara su SHA256 con el local; si algo no coincide (caché, CDN, permisos), termina con error.

Por debajo usa la herramienta [`solh-repo`](../solh-repo) (también independiente de `solh/`):

```bash
cargo test                                    # pruebas del servicio
node --test polkit/probar-regla.mjs           # pruebas de la regla de polkit
cargo test -- --ignored                       # además, monta una imagen de prueba con udisks2 de verdad (sin tocar ningún disco)
../solh-repo/target/release/solh-repo construir .   # compila y arma el .deb en el repositorio
../solh-repo/target/release/solh-repo indice        # regenera y firma el índice apt
```

Después se sube la carpeta del repositorio a `https://solh.miraquehay.com/`. En SOLH, la Tienda ya trae la entrada «Discos» (catálogo de `solh/profiles/kiosk/tienda/catalogo.json`).

## Probar sin instalar

```bash
cargo build --release
SOLH_SIMULAR=1 target/release/solh-discos servir /tmp/solh-discos.sock   # no toca ningún disco
```

## Prueba técnica de recuperación

La recuperación ya está en la aplicación para imágenes (ver arriba); esta prueba mide lo que PhotoRec recupera de verdad. Esta prueba del
[plan de recuperación](../docs/solh-discos/PLAN-RECUPERACION-DATOS.md) usa archivos temporales:
no requiere privilegios, no monta imágenes y no acepta rutas a dispositivos.

```bash
# Necesita mtools, e2fsprogs, exfatprogs y ntfs-3g (herramientas de /sbin): comprueba las imágenes.
python3 pruebas/recuperacion_formateo.py --solo-fixtures

# Con PhotoRec (paquete testdisk) también disponible: ejecuta la prueba completa (~25 s).
python3 pruebas/recuperacion_formateo.py
```

Crea una imagen de 64 MiB por caso con un PNG, un JPEG, un PDF, un ZIP, un DOCX, un XLSX, un RAR, un DOC y un XLS sintéticos, de
FAT32, exFAT, NTFS y ext4, y la reformatea con el mismo sistema y con otro (FAT32→ext4,
exFAT→NTFS, NTFS→exFAT, ext4→FAT32). Imprime una matriz con, por archivo, si sus bytes
sobreviven al formateo y cuántas coincidencias SHA-256 recupera PhotoRec; el control con los
rangos sobrescritos debe dar 0. Falla si PhotoRec modifica una imagen, si un control devuelve
algo o si un fixture es inválido; que PhotoRec no recupere un archivo se informa, no falla.
Si falta una herramienta, devuelve 77. No mide la seguridad de abrir un disco físico. En exFAT los archivos se colocan directamente en el área de datos porque no hay
herramienta que copie sin montar: prueba el reformateo, no el borrado.

Los límites que la prueba anterior no cubre los mide `pruebas/recuperacion_limites.py`
(`sectores`, `tablas`, `cancelacion`; sin argumentos corre las tres, unos minutos). Resultados
medidos el 05/12/2026 con testdisk/PhotoRec 7.2-0.1, sobre imágenes sintéticas:

- **Sectores de 4096** (FAT32, NTFS y exFAT reformateados con el mismo sistema): se recuperan
  los 4 archivos con `blocksize` 512 (el que usa el servicio) y con 4096; los controles dan 0.
- **Tabla de particiones** GPT o MBR (ext4 y FAT32) intacta, borrada, reemplazada o sin MBR
  protector: se recuperan los 4 archivos en todos los casos, porque el análisis por firmas
  (`partition_none` + `wholespace`) no lee la tabla. Vale mientras los datos sigan en su sitio.
- **Cancelación**: PhotoRec muere con SIGTERM (0,6 s, código 0) y con SIGKILL (inmediato) al
  grupo de procesos; deja archivos completos y algunos truncados (los truncados no son fiables)
  y un `photorec.ses`; la imagen no cambia. Su salida es una pantalla de texto con secuencias
  de escape, no datos estructurados: el progreso real se obtiene contando archivos.
- **Licencia**: testdisk/PhotoRec 7.2-0.1 es GPL-2.0-or-later. Se invoca como programa
  separado (no se enlaza). Lectura orientativa: la validación formal corresponde a Legales.
