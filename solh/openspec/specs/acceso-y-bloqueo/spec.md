# acceso-y-bloqueo Specification

## Purpose

Garantiza que el escritorio solo se vea con la contraseña de `solh`, al arrancar y tras un bloqueo, y que la pantalla se apague por inactividad, en cualquiera de las dos sesiones gráficas.

## Requirements

### Requirement: Pantalla de acceso antes del escritorio
Con `SOLH_ACCESO=1`, el escritorio MUST permanecer oculto e inaccesible hasta que PAM valide la contraseña de `solh`. Si la pantalla de acceso no puede mostrarse, la sesión MUST cerrarse en vez de dejar pasar.

#### Scenario: Contraseña correcta
- **WHEN** el usuario escribe la contraseña correcta y pulsa Enter
- **THEN** la pantalla de acceso desaparece y se muestra el escritorio

#### Scenario: Contraseña incorrecta
- **WHEN** el usuario escribe una contraseña incorrecta y pulsa Enter
- **THEN** el campo se pone rojo, se vacía y el escritorio sigue oculto

#### Scenario: Falla la pantalla de acceso
- **WHEN** `SOLH_ACCESO=1` y la pantalla de acceso termina con error antes de validar
- **THEN** la sesión se cierra sin mostrar el escritorio

### Requirement: Bloqueo que no se puede esquivar
Mientras la sesión esté bloqueada, ninguna ventana (escritorio, Navegador u otra) MUST recibir teclado ni ratón ni verse en pantalla. Si el bloqueador termina sin desbloquear, la sesión MUST seguir bloqueada.

#### Scenario: Bloqueador que muere
- **WHEN** la sesión está bloqueada y el proceso del bloqueador termina de forma inesperada
- **THEN** la pantalla sigue cubierta y no hay ninguna ventana con entrada hasta que un bloqueador nuevo valide la contraseña

#### Scenario: Atajos durante el bloqueo
- **WHEN** la sesión está bloqueada y el usuario pulsa Alt+Tab o Alt+F4
- **THEN** no cambia el foco ni se cierra ninguna ventana

### Requirement: Fuentes de bloqueo
La sesión MUST bloquearse con el candado del panel, Super+L, Ctrl+Alt+L, `loginctl lock-session` y la inactividad configurada en `~/.config/solh/bloqueo` (0, 1, 2, 5, 10, 15, 30 o 60 minutos; 0 = nunca; 10 por omisión). Solo MUST existir un bloqueo a la vez.

#### Scenario: Inactividad
- **WHEN** `~/.config/solh/bloqueo` vale `5` y no hay entrada durante 5 minutos
- **THEN** la sesión se bloquea

#### Scenario: Doble pedido
- **WHEN** la sesión ya está bloqueada y llega `loginctl lock-session`
- **THEN** no aparece un segundo bloqueador

### Requirement: Varios monitores en acceso y bloqueo
La pantalla de acceso y la de bloqueo MUST cubrir todos los monitores, y MUST dibujar el avatar y el campo de contraseña en el monitor principal.

#### Scenario: Dos monitores
- **WHEN** hay dos monitores conectados y se bloquea la sesión
- **THEN** ambos quedan cubiertos con el fondo y solo el principal muestra el avatar y el campo

### Requirement: Validación sin depender de i3lock
La contraseña MUST validarse con un servicio PAM propio de SOLH. Quitar el paquete `i3lock` MUST NOT afectar el acceso ni el bloqueo.

#### Scenario: Imagen sin i3lock
- **WHEN** la imagen no tiene `i3lock` instalado
- **THEN** la pantalla de acceso y el bloqueo validan la contraseña correctamente

### Requirement: Apagado de pantalla por inactividad
Tras la inactividad configurada, los monitores MUST apagarse, y MUST encenderse otra vez con cualquier tecla o movimiento del ratón.

#### Scenario: Despertar
- **WHEN** los monitores se apagaron por inactividad y el usuario mueve el ratón
- **THEN** los monitores se encienden y se ve la pantalla de bloqueo si correspondía bloquear
