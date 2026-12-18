# SOLH

**SOLH es un entorno de desarrollo completo, con herramientas hechas a medida, que corre como un sistema operativo propio.**

Es un Linux basado en **Debian 13 (trixie)** que arranca directo a un escritorio propio: una sola ventana con **CEF** (el Chromium embebido) sobre **Wayland** con `labwc`, que muestra un shell web servido por `solhd`, un servicio local escrito en **Rust**. Se ejecuta en **QEMU** (Linux, Windows y macOS) o desde un **pendrive o SSD externo UEFI** en una PC real, con archivos y ajustes persistentes.

> **Criterio del proyecto:** instalar solo lo mínimo necesario y priorizar un sistema rápido, fluido y agradable. Cada dependencia, servicio y efecto visual tiene que justificar su utilidad y su consumo.

## Para qué sirve

SOLH junta en un solo escritorio las herramientas del día a día de quien desarrolla y administra sistemas. Casi todas están escritas desde cero para este proyecto, en lugar de envolver programas de terceros.

| Herramienta | Qué hace |
|---|---|
| **Editor** | Editor de código (CodeMirror 6) con Git, servidores de lenguaje (LSP), mapa de código, vigilancia de archivos y vista web de proyectos |
| **Terminal** | Shells reales en un pseudoterminal, con pestañas, y el comando `edit .` para abrir un proyecto en el Editor |
| **Agentes de IA** | Panel del Editor que lanza **Claude Code**, **Codex** y **OpenCode**, más los agentes propios que agregues. También se instalan **OpenSpec**, **Gentle AI** y **REA** desde la Tienda |
| **IA LH** | Motor propio en Rust + Vulkan para correr modelos de lenguaje en la GPU local (en desarrollo) |
| **Rust incluido** | `rustup`, `clippy`, `rustfmt` y `rust-analyzer` listos en la imagen de desarrollo |
| **Docker** | Gestor de contenedores sobre el motor de `docker.io` |
| **Bases de datos** | Explora y consulta PostgreSQL, MySQL/MariaDB y SQLite |
| **Winbox LH** | Administración de routers MikroTik por la API RouterOS |
| **Archivos** | Gestor de archivos con FTP/SFTP, arrastre entre ventanas y visores |
| **Correo, Calendario, Documentos y Hojas** | Ofimática propia (IMAP/SMTP, agenda con clima, DOCX/ODT y XLSX) |
| **Tienda** | Instala y actualiza programas y el propio SOLH desde un repositorio apt firmado |

La lista completa está en [`solh/PROGRAMAS.md`](solh/PROGRAMAS.md).

## Cómo está armado

- **Escritorio:** `solh-visor` (CEF Views sobre Wayland, sin GTK) muestra el shell web, escrito en HTML, CSS y JavaScript planos, sin paso de compilación de frontend.
- **Servicio local:** `solhd` escucha solo en `127.0.0.1`, exige un token de sesión, valida `Host` y `Origin`, y es la única puerta de entrada de los complementos.
- **Sesión:** `solh-sesion` (arranque, acceso, bloqueo) y `solh-admin` (tareas con privilegios) reemplazan al gestor de inicio de sesión tradicional.
- **Complementos:** programas independientes (`solh-*`) que se instalan desde la Tienda como paquetes `.deb` y hablan con `solhd` por un socket.
- **Seguridad:** cortafuegos `nftables` con entrada denegada por defecto, ajustes de endurecimiento del kernel y actualizaciones de seguridad de Debian automáticas.

## Contenido del repositorio

| Carpeta | Qué es |
|---|---|
| [`solh/`](solh/) | **El núcleo:** `solhd`, `solh-sesion`, `solh-visor`, el lanzador de QEMU, la biblioteca de Wayland, el Editor, Docker y el shell web. Su [README](solh/README.md) es la documentación completa |
| `solh-base/` | Piezas mínimas compartidas por `solhd`, `comun` y los complementos |
| `solh-complemento/` | Biblioteca para escribir complementos (servidor por socket, secretos cifrados) |
| `solh-repo/` | Arma los `.deb` y mantiene el repositorio apt firmado |
| `solh-cef/` | Empaquetado del motor web CEF |
| `solh-bd/`, `solh-correo/`, `solh-discos/`, `solh-oficina/`, `solh-vpn/`, `solh-winbox/` | Complementos: Bases de datos, Correo, Discos, Documentos y Hojas, VPN, Winbox LH |
| `solh-ia/` | IA LH: inferencia local de modelos de lenguaje |
| `solh-juegos/` | Juegos de LH: Corre y Salta, Mundo, Piloto y Kombat |

## Qué incluye (y qué no) este repositorio

Este repositorio contiene **el código fuente y los recursos del proyecto**. No incluye:

- **Los scripts de construcción (`*.sh`):** `construirqemu.sh`, `solh.sh`, `construirusb.sh`, `publicar.sh` y similares no están publicados. El README de `solh/` los menciona porque es la documentación del proyecto completo, pero no están en este repositorio.
- **Imágenes de disco, cachés y paquetes `.deb`** ya construidos.
- **El CEF con códecs H.264/AAC** (más de 300 MB). Si falta, el empaquetado baja el CEF oficial, que no reproduce esos códecs.
- **Claves y credenciales** de firma o publicación.

## Desarrollo asistido por IA

Este proyecto se desarrolló con ayuda de agentes de IA para programar: **Claude Code** (Anthropic), **Codex** (OpenAI) y **OpenCode**. Las decisiones de diseño y la revisión del código son del autor. SOLH también trae esos mismos agentes integrados en su Editor, así que se usa a sí mismo como entorno de desarrollo. El archivo [`AGENTS.md`](AGENTS.md) les explica la estructura del proyecto y sus reglas de trabajo.

## Estado

El proyecto está en desarrollo activo. Parte de la documentación (por ejemplo `AGENTS.md` y algunos planes) es de trabajo interno y puede quedar desactualizada respecto del código.

## Licencia

[GNU General Public License v3.0](LICENSE). Copyright (c) 2026 Lucas Herrera. Las dependencias de terceros (Debian, CEF/Chromium, lan-mouse y otras) conservan sus propias licencias.
