# sesion-grafica Specification

## Purpose

Define cómo arranca, se elige y se mantiene viva la sesión gráfica de SOLH (compositor, placa de video, teclado y rescate), sea X11 o Wayland.

## Requirements

### Requirement: Elección de la sesión gráfica
El sistema MUST arrancar siempre la sesión Wayland (labwc), sin Xorg ni `xinit`. El ajuste `SOLH_SESION` de `/etc/solh/kiosk.conf` MUST ignorarse; si vale `x11`, `kiosk.log` MUST registrar que esa sesión ya no existe.

#### Scenario: Arranque sin ajuste
- **WHEN** `kiosk.conf` no tiene `SOLH_SESION` y el usuario inicia sesión en tty1
- **THEN** arranca el compositor Wayland y el escritorio de SOLH aparece a pantalla completa

#### Scenario: Sesión Wayland pedida
- **WHEN** `kiosk.conf` tiene `SOLH_SESION=wayland` y el usuario inicia sesión en tty1
- **THEN** arranca el compositor Wayland sin Xorg ni `xinit`, y el escritorio de SOLH aparece a pantalla completa

#### Scenario: Valor desconocido
- **WHEN** `kiosk.conf` tiene `SOLH_SESION=otra`
- **THEN** arranca la sesión Wayland, porque el ajuste se ignora

#### Scenario: Ajuste viejo que pide X11
- **WHEN** `kiosk.conf` tiene `SOLH_SESION=x11`
- **THEN** arranca la sesión Wayland y `kiosk.log` registra que la sesión X11 ya no existe

### Requirement: Reintentos y consola de rescate
Si el compositor o el escritorio fallan 5 veces seguidas en menos de 10 s, la sesión MUST dejar de reintentar, sin entrar en bucle, y MUST dejar la consola de tty1 con el motivo en el registro. Ctrl+Alt+F2 MUST seguir dando una consola de rescate.

#### Scenario: Compositor que no arranca sin X11
- **WHEN** labwc sale con error 5 veces seguidas en menos de 10 s
- **THEN** la sesión deja de reintentar, queda la consola de tty1 y el motivo figura en `~/.local/state/solh/kiosk.log`

#### Scenario: Compositor que no arranca con X11 disponible
- **WHEN** labwc sale con error 5 veces seguidas en menos de 10 s en un equipo que todavía tiene Xorg instalado
- **THEN** la sesión no vuelve a X11: deja de reintentar, queda la consola de tty1 y el motivo figura en `~/.local/state/solh/kiosk.log`

#### Scenario: Consola de rescate
- **WHEN** el usuario pulsa Ctrl+Alt+F2 con la sesión gráfica abierta o detenida
- **THEN** aparece una consola de login en tty2

### Requirement: Placa de video utilizable
Con varias placas de video, la sesión MUST usar la que tiene driver cargado y monitor conectado, aunque la placa primaria del firmware no tenga driver.

#### Scenario: NVIDIA sin módulo junto a una integrada
- **WHEN** la placa primaria es una NVIDIA sin driver cargado y hay una integrada con monitor
- **THEN** la sesión arranca en la integrada y lo registra en `kiosk.log`

### Requirement: Distribución de teclado
La sesión MUST aplicar la distribución y la variante de `~/.config/solh/teclado`, y MUST rechazar valores con caracteres que no sean letras, números o `_`.

#### Scenario: Teclado latinoamericano
- **WHEN** `~/.config/solh/teclado` contiene `latam`
- **THEN** al iniciar la sesión el teclado escribe con la distribución latinoamericana

#### Scenario: Valor inválido
- **WHEN** `~/.config/solh/teclado` contiene `us;rm`
- **THEN** se ignora el valor y se usa la distribución por omisión

### Requirement: Visor y navegador nativos en Wayland
En la sesión Wayland, `solh-visor` (también como Navegador SOLH) MUST correr como cliente Wayland nativo. Solo los programas que no soporten Wayland MAY usar XWayland.

#### Scenario: Navegador bajo demanda
- **WHEN** en la sesión Wayland el usuario abre un enlace externo
- **THEN** el Navegador SOLH abre como cliente Wayland nativo y el escritorio sigue en primer plano al cerrarlo

### Requirement: Compositor en los equipos ya instalados
Actualizar SOLH desde la Tienda MUST instalar el compositor Wayland y Xwayland en un equipo que no los tenga, sin necesitar una imagen nueva.

#### Scenario: Equipo instalado con una imagen anterior
- **WHEN** un equipo sin `labwc` actualiza todo desde la Tienda
- **THEN** quedan instalados `labwc` y `xwayland`, y la siguiente sesión arranca en Wayland
