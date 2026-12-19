# AGENTS.md

Este directorio es el repositorio único de SOLH (un solo git en la raíz) y a la vez su espacio de trabajo. Tiene el núcleo (`solh/`), los complementos que se instalan desde la Tienda (`solh-*`) y los scripts que publican todo en el repositorio apt. Entra al subdirectorio correcto antes de trabajar.

## Principios de ingeniería (obligatorios en todo cambio)

Todo código, dependencia o decisión de diseño en SOLH tiene que cumplir esto. Si un cambio no lo cumple, se corrige antes de entregarlo.

### 1. Cada cosa tiene que estar justificada

- **Nada se agrega «por si acaso».** Una función, dependencia, servicio, proceso en segundo plano, efecto visual o paquete de la imagen solo entra si se puede decir en una frase para qué sirve y qué cuesta (memoria, CPU, arranque, tamaño, superficie de ataque, mantenimiento).
- **Dependencias:** antes de sumar una (crate, paquete de npm, paquete de Debian), comprobá que la biblioteca estándar o el código que ya existe no lo resuelven. Si entra, justificá por qué y qué reemplaza. Al tocar código existente, quitá lo que quede sin uso.
- **El motivo queda por escrito** donde corresponda: en el mensaje del commit, en un comentario si no es evidente, o en `openspec/` si es una decisión de diseño. «Porque sí» no es un motivo.
- **No hagas más de lo pedido:** sin refactors, abstracciones ni «mejoras» que nadie necesite en este cambio.

### 2. Optimización de recursos

- SOLH prioriza un sistema **rápido, fluido y liviano**: arranque corto, poca memoria, poco disco, poca CPU en reposo. Es un criterio de diseño, no un extra.
- **Medí antes de optimizar** y **compará después**: no se optimiza por intuición ni se justifica una complejidad nueva sin un número. Anotá el resultado de la medición (en el commit o en `solh/openspec/`) para que se pueda comparar después.
- Preferí lo que no consume en reposo: nada de sondeos (`polling`) si hay eventos, ni hilos o procesos que sigan vivos sin hacer nada, ni cargas anticipadas que el usuario quizá no use. Lo opcional se carga bajo demanda.
- Cuidá las asignaciones y las copias en los caminos calientes, liberá recursos (archivos, sockets, hilos) y acotá todo lo que pueda crecer (cachés, colas, registros).
- El shell sigue siendo HTML, CSS y JavaScript planos, sin paso de compilación de frontend. Una imagen o un recurso nuevo se achica y se carga de forma diferida si no es visible de entrada.

### 3. SOLID

Aplicalo con criterio, en Rust (traits) y en JavaScript (módulos), sin inventar capas que no hacen falta:

- **S, responsabilidad única:** un módulo, tipo o función hace una cosa y tiene una sola razón para cambiar. Si un archivo mezcla temas, dividilo.
- **O, abierto/cerrado:** extendé agregando (un complemento, una implementación de un trait, un manifiesto) en lugar de modificar lo que ya funciona.
- **L, sustitución de Liskov:** cualquier implementación de un trait tiene que poder reemplazar a otra sin que quien la usa lo note. La real y la simulada (`--simular`) cumplen el mismo contrato.
- **I, segregación de interfaces:** traits y APIs chicos y específicos. Nadie debería depender de métodos que no usa.
- **D, inversión de dependencias:** el código de alto nivel depende de abstracciones (`ServidorX`, `crate::ordenes`, la capa de simulación), no de `Command::new` ni de detalles del sistema directamente. Eso es lo que permite probarlo sin tocar la máquina.

### 4. Buenas prácticas

- **Simple primero (KISS) y sin repetir (DRY):** la solución más simple que cumple el requisito. Si algo se repite tres veces, extraelo; si se usa una sola vez, no lo abstraigas.
- **Seguridad por defecto:** menor privilegio, validar toda entrada, no confiar en datos externos y no ampliar la superficie de ataque (ver las garantías de `solhd` más abajo). Nunca secretos en el código.
- **Errores:** nada de `unwrap`/`expect` ni pánicos en el camino de producción. Los errores se devuelven con un mensaje útil en español. Un fallo no debe tumbar la sesión.
- **Pruebas y verificación:** un cambio de comportamiento se prueba o se verifica de forma reproducible. Si no se pudo comprobar, se dice así en la entrega y no se afirma que funciona.
- **Claridad:** nombres que dicen lo que hacen, funciones cortas, comentarios que explican el *porqué* y no el *qué*. Documentación, textos de interfaz y commits en español.
- **Cambios pequeños y reversibles:** un commit por idea, sin mezclar formato, refactor y funcionalidad.

## Qué está en el repositorio público y qué no

El repositorio público (`github.com/lherreracode/solh`) **no incluye**, por decisión del proyecto: los `*.sh` de publicación y mantenimiento (`publicar.sh`, `subir.sh`, `verificar.sh`, `endurecer-equipo.sh`, `publicardesarrollo.sh` y los de `solh-ia`; los de construcción sí se versionan: ver las excepciones `!` del `.gitignore`), `docs/`, `openspec/` (la del espacio de trabajo), `.githooks/`, `solh-web/`, `dist/`, `cache/`, `imagenes/`, `configuraciones/`, `hlpiloto/`, `solh-prueba/`, `solh-repo/gnupg/` ni `publicar.conf`. Esas carpetas y archivos existen en la máquina de trabajo y siguen descritos abajo, pero **no se commitean**: no los saques del `.gitignore`. `solh-oficina/solh-documentos/` y `solh-oficina/solh-hojas/` son repositorios independientes y tampoco se versionan aquí. Las pruebas están en el repositorio para `solhd`, `solh-correo`, `solh-bd`, `solh-oficina` (salvo `documento` y `escribir_hoja`, cuyo ayudante `pruebas_comunes` se perdió), `solh-base`, `solh-complemento` y las de JavaScript del shell (`solh/scripts/probar-shell`), de `solh-bd` y de los juegos. Los demás proyectos Rust no tienen pruebas; la copia de las borradas está en `so-tests-respaldo.tar.gz`, fuera del repositorio. Un cambio en un módulo con pruebas tiene que mantenerlas verdes (`cargo test --release` en el crate; `cargo test --features secretos` en `solh-base`), y lo nuevo que sea crítico suma las suyas en un `pruebas.rs` junto al módulo. Para los commits se usa el correo `noreply` de GitHub, nunca uno personal, y antes de publicar se escanea con `gitleaks`.

## Mapa

| Ruta | Qué es |
|---|---|
| `solh/` | **Proyecto principal.** Debian 13 (trixie) en QEMU/USB: escritorio propio (shell HTML/JS en CEF, el Chromium embebido) + servicios Rust. Su paquete es `solh-base`. |
| `solh-complemento/` | Biblioteca Rust común de los complementos: servidor del socket Unix que `solhd` reenvía, tipos HTTP, entorno inyectable, secretos cifrados. |
| `solh-discos/` | Complemento Discos: formatear pendrives, SD y discos USB (FAT32, exFAT, NTFS, ext4; LUKS2 opcional). |
| `solh-correo/` | Complemento Correo: IMAP/SMTP, varias cuentas, lectura sin conexión, cola de salida, OAuth2. |
| `solh-bd/` | Complemento Bases de datos: PostgreSQL, MySQL/MariaDB y SQLite (solo lectura por omisión). |
| `solh-vpn/` | Complemento VPN: conecta a Cisco AnyConnect, GlobalProtect, Pulse y otras envolviendo OpenConnect (servicio + ayudante con sudo + interfaz). |
| `solh-winbox/` | Complemento Winbox LH: administra routers MikroTik por la API RouterOS. |
| `solh-oficina/solh-documentos/` | Complemento Documentos (DOCX/ODT) con interfaz y manifiesto propios. |
| `solh-oficina/solh-hojas/` | Complemento Hojas (XLSX) con interfaz y manifiesto propios. |
| `solh-oficina/` | Motor Rust, servicio, recursos comunes y pruebas de Documentos y Hojas. Plan: `PLAN-OFICINA.md`. |
| `solh-juegos/` | Repositorios separados para Corre, Mundo, Piloto y Kombat (este último aún sin paquete). |
| `solh-repo/` | Arma los `.deb` a partir de un `paquete.json` y mantiene el repositorio apt firmado. **`solh-repo/gnupg/` tiene la clave privada de firma.** |
| `solh-ia/` | Complemento IA LH (Rust): corre modelos de lenguaje en la GPU local con un motor propio en Rust + Vulkan; se usa desde el Editor y desde la consola (`solh-ia …`). Detalle en su `AGENTS.md` y `PLAN-IA.md`. Notas sueltas en `miIA.txt` y `miIA2.txt`. Verificación: `PATH=$HOME/.cargo/bin:$PATH ./verificar.sh` (el cargo de `/usr/bin` es viejo). Antes de armar su `.deb`: `herramientas/preparar-python.sh` (el paquete trae `tokenizers`; ningún modelo). |
| `solh-cef/` | CEF oficial (*minimal*), el único motor web, instalado en `/usr/lib/solh-cef`. `solh-base` depende de su versión exacta, que tiene que coincidir con el crate `cef` de `solh/visor`. Cómo actualizarlo: `solh-cef/README.md`. |
| `hlpiloto/` | Etapas numeradas (texto + imagen) del rediseño de LH Piloto. Es material de trabajo, no código. |
| `construir-deb.sh`, `publicar.sh`, `subir.sh` | Construyen los `.deb` elegidos, publican el repositorio en `dist/` y lo suben al servidor (ver «Publicar»). |
| `dist/` | El repositorio apt generado (`pool/`, `dists/`, clave pública). No es código. `.dist.estado` es el estado de `publicar.sh`. |
| `imagenes/` | Imágenes que construye `solh/` (QEMU y USB, varios GB). No es código. |
| `cache/` | Caché de construcción de `solh/` (apt, debootstrap, Node, npm y `solh-base`). No es código. |
| `configuraciones/` | Copias privadas de credenciales (FTP, bases de datos, conexiones). No es código. |
| `openspec/` | Configuración de OpenSpec del espacio de trabajo, sin cambios ni specs. `solh/openspec/` es la del proyecto. |
| `PLAN-WAYLAND.md` | El plan original de la migración a Wayland. **Ya es historia**: lo vigente está en `solh/openspec/changes/archive/2026-11-30-migrar-sesion-a-wayland/` (archivado; propuesta, diseño, tareas, specs y `medicion-wayland.md`). |
| `solh/PROMPT-IA-MVP.txt` | Ideas sueltas. No es código. |

## Reglas del espacio de trabajo

- Todo este árbol es un único repositorio git en la raíz `so/`: los commits se hacen ahí. Lo que está en `.gitignore` (`imagenes/`, `cache/`, `dist/`, los `*.sh`, la documentación interna y los planes) no se publica y no está en el repositorio; no lo des por existente.
- Credenciales: no leas, copies, muestres ni commitees `configuraciones/`, `solh-repo/gnupg/` (clave privada de firma) ni los `publicar.conf` de cada proyecto, si existen (los `publicar.conf.ejemplo` sí se pueden leer). Sus archivos tienen modo 0600, pero las carpetas son listables y `gnupg/private-keys-v1.d` es legible por el grupo.
- No busques dentro de `imagenes/`, `cache/`, `dist/`, `target/`, `node_modules/` ni `build/`: son artefactos pesados o generados.
- Documentación, comentarios, textos de UI y mensajes de commit en español.
- No hay CI ni `opencode.json`: la fuente de verdad son los scripts y el README de cada proyecto. Si un README discrepa con un script, manda el script.

## solh

### Arquitectura

- `solhd/`: servicio HTTP local en `127.0.0.1:7878`. Sirve el shell estático y la API `/api/*`, exige token de sesión y valida `Host`/`Origin`. Solo escribe en la carpeta personal y en unidades montadas por el usuario. Es la única puerta de los complementos: les reenvía su parte de la API por un socket Unix.
- `sesion/`: biblioteca con dos binarios. `solh-sesion` (usuario, `/usr/local/bin`) maneja el kiosco (labwc), acceso, bloqueo y splash. `solh-admin` (root, `/usr/local/sbin`) hace Tienda, drivers, impresoras, instalador, initramfs y la partición EFI. Es el **único binario de SOLH en sudoers** (`/etc/sudoers.d/solh-admin`, lo trae solh-base).
- `launcher/`: `solh` gestiona QEMU, manifiestos e instancias.
- `visor/`: `solh-visor`, la ventana del escritorio (CEF Views sobre Wayland, sin GTK). También dibuja las páginas del Navegador SOLH, que es una ventana del shell (`shell/navegador.js` + `visor/src/navegador.rs`); `xdg-open` y `solh-sesion navegador` le llegan por un socket (`comun/src/navegador.rs`). La imagen no trae Chromium.
- `comun/`: lo que comparten los crates (`solh-comun`: procesos, drivers, impresoras, URLs externas) y el empaquetador del shell.
- `editor/`: servicio del Editor (Git, LSP, mapa, vigilancia), parte de `solh-base`. Su interfaz vive en `profiles/kiosk/shell/apps/editor/` y se anuncia con `profiles/kiosk/apps/editor.json`.
- `docker/`: servicio de Docker (API del motor de docker.io), también parte de `solh-base`. Interfaz en `profiles/kiosk/shell/apps/docker/`, manifiesto en `profiles/kiosk/apps/docker.json`.
- Agentes de IA: no hay app ni servicio aparte. La lista (Claude Code, Codex, OpenCode y propios en `~/.config/solh/agentes.json`) vive en `solhd/src/agentes.rs` (`/api/agentes/*`) y se usa desde el panel del Editor (Ctrl+I). La imagen trae Claude Code, Codex y OpenCode (los baja `scripts/build-debian.sh`). OpenSpec, Gentle AI y REA se instalan **desde la Tienda**: son entradas con `"herramienta"` en el catálogo, se instalan como el usuario y sin sudo.
- `wayland/`: biblioteca de acceso directo al compositor (pantallas, monitores, capturas, ventanas, portapapeles, energía, bloqueo, superficies propias). Usa `wayland-client` (Rust puro) y carga `libxkbcommon` al ejecutar (`xkbcommon-dl`). Lo que no depende del protocolo (modos, EDID, disposición de monitores, recorte de capturas) vive en `comun/` (`solh_comun::pantalla` y `::captura`). **No hay crate `x11/`**: la sesión X11 se quitó (`solh/openspec/changes/archive/2026-11-30-quitar-sesion-x11/`).
- **Sesión gráfica:** siempre Wayland. `solh-sesion kiosk` arranca `labwc -S "solh-sesion wsession" -C /etc/solh/labwc`; un `SOLH_SESION=x11` viejo en `kiosk.conf` solo se anota en el registro. `wsession` escribe `$XDG_RUNTIME_DIR/solh-sesion.env` (`WAYLAND_DISPLAY` y el `DISPLAY` de Xwayland), que `solhd` importa al arrancar y heredan los complementos. `solhd` usa `WaylandReal` o el simulado detrás del rasgo `ServidorX` (`servidor_x.rs`; el nombre es de cuando había X11). Xwayland sigue: lo exige `labwc` y deja correr programas X11 sueltos. Historia: `solh/openspec/changes/archive/2026-11-30-migrar-sesion-a-wayland/` y `archive/2026-11-30-quitar-sesion-x11/`.
- El shell es HTML/CSS/JS plano en `profiles/kiosk/shell/`, sin build de frontend. CodeMirror está vendorizado.

### Comandos

```sh
./construirqemu.sh             # imagen QEMU de producción → ../imagenes/amd64-kiosk/ (pide sudo)
scripts/construir-imagen.sh --usb                # solo construye la imagen UEFI de producción → ../imagenes/amd64-usb/ (sin grabar)
scripts/construir-imagen.sh --usb --desarrollo   # solo construye la de desarrollo (cmake, ninja, Rust) → ../imagenes/amd64-usb-desarrollo/
./solh.sh                      # arranca la imagen existente en QEMU
./solh.sh --dev                # desarrollo: shell por 9P (solo lectura) + disco persistente
./solh.sh --dev-update         # recompila y publica solhd, solh-sesion, solh-visor y la configuración de labwc en la VM abierta
./construir-base-deb.sh --solo-deb DIR   # arma DIR/solh-base.deb sin firmar ni subir (no pide root)

PATH=$HOME/.cargo/bin:$PATH cargo test --release --manifest-path solhd/Cargo.toml   # y lo mismo con sesion, comun, visor, launcher, wayland, editor, docker
PATH=$HOME/.cargo/bin:$PATH cargo test --release --manifest-path solhd/Cargo.toml <filtro>   # un solo test por nombre
bash -n scripts/build-debian.sh scripts/construir-imagen.sh construirqemu.sh construirusb.sh construirusbdesarrollo.sh
CEF_PATH=$HOME/.local/share/cef PATH=$HOME/.cargo/bin:$PATH cargo build --release --manifest-path visor/Cargo.toml   # el visor necesita CEF; para sus pruebas, además LD_LIBRARY_PATH=$CEF_PATH/<versión>/cef_linux_x86_64
scripts/probar-shell/probar.sh   # el shell en el solh-visor real, por CDP (labwc sin pantalla), contra solhd --simular (necesita solhd y visor compilados, CEF, labwc y node ≥ 22)
sh -n solh.sh profiles/kiosk/solh-session.sh
```

### Trampas

- **Usa el cargo de rustup** (`PATH=$HOME/.cargo/bin:$PATH`): el de `/usr/bin` es 1.85 y no compila solhd.
- **No hay Cargo workspace.** Cada crate tiene su `Cargo.toml` y `Cargo.lock`; compila y prueba con `--manifest-path`. `cargo test` no compila el binario: para probar `target/release/solhd` hace falta `cargo build --release`.
- `./construirqemu.sh` (y `scripts/construir-imagen.sh`, que lo hace todo) compila `solhd`, `sesion` y `launcher` y después entra en un chroot con `debootstrap`. Es lento y pide root y red: no lo uses para validar código. Solo reemplaza la imagen si termina bien, y cachea los `.deb` en `../cache/`.
- `./construirusb.sh` **además borra y graba un USB**. Nunca lo ejecutes solo para construir: usa `scripts/construir-imagen.sh --usb` (o `./construirusb.sh --sin-reconstruir` solo si de verdad hay que grabar). `./construirusbdesarrollo.sh` hace lo mismo con la imagen de desarrollo y también graba.
- `profiles/kiosk/packages.txt`, `packages-usb.txt` y `packages-dev.txt` (solo la imagen de desarrollo) son la **entrada** de paquetes. `imagenes/*/packages.txt` lo genera `dpkg-query` durante la construcción: no lo edites.
- Editar el shell no necesita reconstruir: en `--dev` se lee `profiles/kiosk/shell/` y F5 recarga. Solo `solhd`, la sesión, la configuración de labwc, paquetes, kernel o servicios requieren `--dev-update` o `construir.sh`. `--dev` necesita una imagen construida al menos una vez.
- `--dev-update` **no** publica `solh-admin` ni sus reglas de sudo (vienen con solh-base). En una imagen anterior a la separación, Tienda, Drivers, Impresoras e instalador fallan hasta instalar el solh-base nuevo en la VM.
- Las reglas de sudo de los ayudantes van en el paquete (`base/preparar.sh` → `/etc/sudoers.d/solh-admin`), no en la imagen, para que un equipo instalado las reciba al actualizar. El `postinst` de solh-base quita las reglas viejas que nombran `solh-sesion`.
- La contraseña de `solh` (la de `sudo`) es `admin` por defecto; se cambia con `SOLH_PASSWORD=otra ./construirqemu.sh`.
- `comun/` (`empaquetar-shell`) concatena los CSS en `shell-pack.css` **solo dentro de la imagen**. No edites ese archivo generado ni lo esperes en el repo.
- El constructor ya elimina documentación, manuales y locales sobrantes. No repitas ese recorte.
- Mantén las garantías de seguridad al tocar la API: token, `Host`/`Origin`, rutas limitadas a la carpeta personal y a las unidades montadas, y las órdenes exactas de sudoers (solo `solh-admin` y sus subcomandos).
- **`solh-base` depende de `labwc` y `xwayland`**: un equipo con una imagen anterior los recibe al actualizar desde la Tienda (`apt-get full-upgrade`, simulado antes: si quitaría algo de `CRITICOS` en `sesion/src/tienda.rs` no se hace; WebKit solo se puede quitar si la misma operación instala `solh-cef`). Su configuración viaja en `solh-base` (`/etc/solh/labwc/`, de `profiles/kiosk/labwc/`), igual que el servicio PAM propio (`/etc/pam.d/solh`, de `profiles/kiosk/pam/`).
- **Probar Wayland sin instalar nada:** `apt-get download labwc libwlroots-0.18 libsfdo0 libseat1 libliftoff0 libxcb-ewmh2 libxcb-errors0 xwayland`, `dpkg-deb -x` cada uno en una carpeta y `LD_LIBRARY_PATH=<carpeta>/usr/lib/x86_64-linux-gnu <carpeta>/usr/bin/labwc -C <config vacía> -S <script>` (anidado en tu sesión, o con `WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=2 WLR_RENDERER=pixman` para tener salidas sin ventana). Los clientes de prueba están en `wayland/examples/` (`probar`, `salidas`, `capturar`, `bloquear`, `portapapeles`, `ventana_grande`; ver `wayland/README.md`). Para probar la sesión entera: una capa `qcow2` sobre `../imagenes/amd64-kiosk/base.qcow2` (`qemu-img create -b`, la base no se toca), `guestfish` para subir binarios y `kiosk.conf`, QEMU con `-accel kvm -display none`, `hostfwd` al puerto 22 con una llave SSH desechable y teclas, ratón y capturas por QMP (`send-key`, `input-send-event`, `screendump`).
- **Ojo al probar con capturas:** el `screendump` de QEMU puede mostrar un cuadro viejo del framebuffer (p. ej. tras morir el bloqueador); para saber qué dibuja el compositor, usa `wlr-screencopy` (`wayland/examples/capturar`).
- **El autologin de tty1 no usa `agetty`** (`profiles/kiosk/tty1-autologin.conf`: `login -f solh` con `StandardInput=tty`): con Plymouth vivo, `agetty` esperaba 1,25 s en cada arranque. Si se vuelve a `agetty`, ese tiempo vuelve.
- **`pkill -f` por SSH mata a su propia shell** si el patrón está en la línea de órdenes: usa el PID.
- **`vigilancia::avisa_cambios…` de `editor/` falla en esta máquina** también en el último commit (inotify); no es una regresión de lo que toques.
- **`--simular`:** `main.rs` es el único lugar que mira el modo. Ahí arma, real o simulada, cada pieza del sistema y la guarda en `Config`:
  - órdenes externas (`ordenes`), el compositor (`servidor_x`, `portapapeles`), D-Bus (`perfiles`, `wifi`);
  - lecturas de `/sys`, `/etc` y `/var/lib` (`lecturas`), el brillo (`retroiluminacion`) y el navegador integrado sin ventana (`web::Web`, CEF).
  Los módulos no preguntan por el modo, y `simulado()` solo informa a la interfaz. Una orden externa nueva va por `crate::ordenes` (`Orden` + `sis.ejecutar/seguir/soltar/vigilar`, con `si_simula` para la salida de ejemplo), no con `Command::new`. La política está en `solhd/src/simulacion.rs`.
- Las pruebas de solhd corren con una carpeta personal temporal (`entorno.rs`). Una prueba que necesite su propia casa usa `con_casa`. Nunca asumas que `HOME` es el real.
- `scripts/probar-shell/probar.sh` no depende de lo instalado: toma el catálogo y los manifiestos de `profiles/kiosk/` (`SOLH_CATALOGO`, `SOLH_APPS`). Falla si aparece un error en la consola del shell.
- Para inspeccionar una imagen sin root: `guestfish --ro -a ../imagenes/amd64-usb/solh-usb.img -m /dev/sda2 ...` (partición 2 = raíz ext4; partición 1 = EFI).
- `README.md` describe el comportamiento esperado, pero arrastra detalles viejos. La estructura actual (traits, `solh-admin`, manifiestos) se ve en el código y en `solh/openspec/`.

## Complementos (`solh-*`)

- Cada uno es independiente de `solh/`. Tiene su `manifiesto.json` (cómo aparece en SOLH), su `paquete.json` (cómo se empaqueta con `solh-repo`), su `construir-deb.sh` y, si tiene servicio, un crate Rust que depende de `../solh-complemento`. La interfaz está en `ui/` y se instala en `apps/<id>/` del shell.
- `solhd` valida el manifiesto (`solh/solhd/src/complementos.rs`): id, módulo y CSS dentro de `apps/<id>/`, ejecutable en `/usr/bin` o `/usr/lib/solh`, y `prefijos` de API propios. Además acepta dos campos:
  - `"atiende"`: los pedidos `solh:*` del shell que atiende, con método, argumento, condición y extensiones (lo lee `profiles/kiosk/shell/pedidos.js`);
  - `"precarga"`: una ruta de su propia API que despierta el servicio al arrancar.
- Con el shell actual, Discos, Documentos y Hojas necesitan un paquete que ya traiga `"atiende"`. Si no, «Formatear…» y abrir un .docx/.xlsx desde Archivos no los encuentran.
- Pruebas:
  - `cargo test --manifest-path solh-<x>/Cargo.toml` en los que tienen Rust; `solh-oficina` además tiene `scripts/verificar-oficina.sh`.
  - LH Piloto (dentro de `solh-juegos/solh-juego-piloto/`): `node --test pruebas/*.test.js` y `node pruebas/navegador.mjs integracion`.
  - Corre y Mundo: `node --test pruebas/*.test.js` dentro del directorio de cada juego.

## Publicar

- `./construir-deb.sh [nombres]` construye los `.deb` elegidos en `dist/`, sin subir nada. Nombres cortos: `discos correo bd winbox juego-corre juego-mundo juego-piloto juegos oficina-motor documentos hojas oficina ia cef base`.
- `./publicar.sh` muestra qué cambió, construye lo elegido y deja el repositorio apt completo y firmado en `dist/`. `./subir.sh` sube `dist/` al servidor por SSH. **Las dos cosas publican para todos los equipos: no las corras sin que el usuario lo pida.**
- `base` es `solh-base` (`solh/construir-base-deb.sh`). Subir su versión hace que la Tienda de los equipos instalados pida reiniciar la sesión.
