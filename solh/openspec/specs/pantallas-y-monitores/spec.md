# pantallas-y-monitores Specification

## Purpose

Permite ver y cambiar las pantallas conectadas (modo, rotación, disposición y monitor principal) desde Ajustes y al arrancar la sesión, con el mismo resultado en X11 y en Wayland.

## Requirements

### Requirement: Listado de salidas
Ajustes MUST mostrar cada salida conectada con su nombre, fabricante y modelo (si el EDID los da), modos disponibles con su frecuencia, modo actual, rotación y si está en uso.

#### Scenario: Monitor con EDID
- **WHEN** hay un monitor conectado que informa su EDID
- **THEN** Ajustes → Pantalla lo muestra con fabricante, modelo y la lista de modos con frecuencia

### Requirement: Cambio de modo y rotación
El usuario MUST poder cambiar el modo y la rotación de una salida, y el cambio MUST verse sin reiniciar la sesión. Una salida o un modo inexistente MUST rechazarse con un error 400 sin tocar la configuración.

#### Scenario: Cambiar resolución
- **WHEN** el usuario elige otro modo admitido para una salida
- **THEN** la salida pasa a ese modo y el escritorio se redibuja con el tamaño nuevo

#### Scenario: Modo inexistente
- **WHEN** llega un pedido con un modo que la salida no admite
- **THEN** la API responde 400 y la salida sigue como estaba

### Requirement: Disposición y monitor principal
Al arrancar y al conectar o quitar un monitor, la sesión MUST acomodar los monitores según `~/.config/solh/pantalla-distribucion` (o en una fila si no existe) y MUST respetar el principal de `~/.config/solh/pantalla-principal`. El shell MUST dibujar el fondo en cada monitor y los menús solo en el principal.

#### Scenario: Monitor conectado en caliente
- **WHEN** con la sesión abierta se conecta un segundo monitor
- **THEN** se acomoda según la distribución recordada y el escritorio se extiende sobre él sin reiniciar

#### Scenario: Cambio de principal
- **WHEN** el usuario elige otro monitor como principal en Ajustes
- **THEN** el panel y los menús pasan a ese monitor y la elección se recuerda para el próximo arranque

### Requirement: Escritorio sobre todos los monitores
La ventana del escritorio MUST cubrir todos los monitores en uso, sin huecos ni solapes, y la API MUST informar la posición y el tamaño de cada monitor en las mismas coordenadas que usa el shell.

#### Scenario: Dos monitores de distinto tamaño
- **WHEN** hay un monitor de 1920×1080 a la izquierda y uno de 1280×1024 a la derecha
- **THEN** la API informa `x=0` y `x=1920` respectivamente, y el shell dibuja un fondo completo en cada uno

### Requirement: Modo simulado
Con `solhd --simular`, los pedidos de pantalla MUST validarse igual que en el modo real y MUST NOT cambiar ninguna salida real.

#### Scenario: Cambio simulado
- **WHEN** `solhd` corre con `--simular` y recibe un cambio de modo válido
- **THEN** responde como si lo hubiera aplicado y ninguna salida real cambia
