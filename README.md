<div align="center">
  <img src="capturas/logo.jpg" alt="Logo de SOLH" width="480">
  <h1>SOLH</h1>
  <p><strong>Un entorno de desarrollo completo que corre como un sistema operativo propio.</strong></p>
  <p>
    <a href="https://www.debian.org/releases/trixie/"><img src="https://img.shields.io/badge/Debian-13%20Trixie-A81D33?logo=debian&logoColor=white" alt="Debian 13 Trixie"></a>
    <img src="https://img.shields.io/badge/Rust-servicios-orange?logo=rust&logoColor=white" alt="Servicios en Rust">
    <img src="https://img.shields.io/badge/Wayland-escritorio-4A86CF?logo=wayland&logoColor=white" alt="Escritorio Wayland">
    <a href="LICENSE"><img src="https://img.shields.io/badge/licencia-GPL--3.0-blue?logo=gnu&logoColor=white" alt="Licencia GPL 3.0"></a>
    <a href="https://solh.miraquehay.com/"><img src="https://img.shields.io/badge/web-solh.miraquehay.com-74e2f4?logo=googlechrome&logoColor=white" alt="Sitio web de SOLH"></a>
  </p>
  <a href="https://solh.miraquehay.com/"><img src="capturas/escritorio.jpg" alt="El escritorio de SOLH, con barra superior, monitor del sistema y dock" width="860"></a>
</div>

SOLH es un Linux basado en **Debian 13 (trixie)** que arranca directo a un escritorio propio: una sola ventana con **CEF** (el Chromium embebido) sobre **Wayland** con `labwc`. El shell web lo sirve `solhd`, un servicio local escrito en **Rust**. Se ejecuta en **QEMU** (Linux, Windows y macOS) o desde un **pendrive o SSD externo UEFI** en una PC real, con archivos y ajustes persistentes.

> **Criterio del proyecto:** instalar solo lo mínimo necesario y priorizar un sistema rápido, fluido y agradable. Cada dependencia, servicio y efecto visual tiene que justificar su utilidad y su consumo.

## Un vistazo

<table>
  <tr>
    <td width="50%"><img src="capturas/dock.jpg" alt="El dock de SOLH con las aplicaciones"><br><sub><b>El dock.</b> Acceso rápido a Archivos, Navegador, Terminal, Editor, Docker y más.</sub></td>
    <td width="50%"><img src="capturas/lanzador.jpg" alt="El lanzador de aplicaciones de SOLH"><br><sub><b>El lanzador.</b> Todas las aplicaciones, a un clic.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="capturas/archivos.jpg" alt="La ventana Archivos de SOLH"><br><sub><b>Archivos.</b> Carpetas, unidades y conexiones FTP/SFTP en una sola ventana.</sub></td>
    <td width="50%"><img src="capturas/escritorio-lago.jpg" alt="El escritorio de SOLH con el monitor del sistema"><br><sub><b>A simple vista.</b> Red, procesador, memoria y almacenamiento siempre visibles.</sub></td>
  </tr>
</table>

## Contenidos

- [Un vistazo](#un-vistazo)
- [Para qué sirve](#para-qué-sirve)
- [Cómo está armado](#cómo-está-armado)
- [Contenido del repositorio](#contenido-del-repositorio)
- [Qué incluye el repositorio](#qué-incluye-y-qué-no-este-repositorio)
- [Desarrollo asistido por IA](#desarrollo-asistido-por-ia)
- [Estado y licencia](#estado)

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

```mermaid
flowchart TB
    A["<b>Escritorio y aplicaciones</b><br/>Shell web: HTML · CSS · JavaScript"]
    B["<b>CEF + servicios en Rust</b><br/>solh-visor · solhd · solh-sesion"]
    C["<b>Debian 13 + Wayland</b><br/>Linux y compositor labwc"]
    P["<b>Complementos</b> (paquetes .deb de la Tienda)<br/>Correo · Bases de datos · Discos · Documentos · Hojas · VPN · Winbox"]
    A --> B --> C
    P -. "socket local, a través de solhd" .-> B
```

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

- **Los scripts de publicación y de mantenimiento** (`publicar.sh`, `subir.sh`, `endurecer-equipo.sh`, los de verificación y los de documentación de terceros). Sí están los necesarios para construir y arrancar SOLH: `solh/solh.sh`, `solh/construirqemu.sh`, `solh/construirusb.sh`, `solh/scripts/`, los `construir-deb.sh` de cada proyecto y `compilar-cef-codecs.sh`.
- **Imágenes de disco, cachés y paquetes `.deb`** ya construidos.
- **El CEF con códecs H.264/AAC** (más de 300 MB). Si falta, el empaquetado baja el CEF oficial, que no reproduce esos códecs.
- **Claves y credenciales** de firma o publicación.

## Desarrollo asistido por IA

Este proyecto se desarrolló con ayuda de agentes de IA para programar: **Claude Code** (Anthropic), **Codex** (OpenAI) y **OpenCode**. Las decisiones de diseño y la revisión del código son del autor. SOLH también trae esos mismos agentes integrados en su Editor, así que se usa a sí mismo como entorno de desarrollo. El archivo [`AGENTS.md`](AGENTS.md) les explica la estructura del proyecto y sus reglas de trabajo.

## Estado

El proyecto está en desarrollo activo. Parte de la documentación (por ejemplo `AGENTS.md` y algunos planes) es de trabajo interno y puede quedar desactualizada respecto del código.

## Licencia

[GNU General Public License v3.0](LICENSE). Copyright (c) 2026 Lucas Herrera. Las dependencias de terceros (Debian, CEF/Chromium, lan-mouse y otras) conservan sus propias licencias.
