# ventanas-externas Specification

## Purpose

Define cómo el shell abre, trae al frente o minimiza ventanas nativas fuera del escritorio (hoy, el Navegador SOLH: `solh-visor --navegador`, WebKitGTK) sin que el escritorio pierda su lugar.

## Requirements

### Requirement: Abrir enlaces externos en el Navegador SOLH
`POST /api/navegador/abrir` con una URL http o https válida y origen permitido MUST entregar la dirección al Navegador SOLH (abierto o nuevo) y traer su ventana al frente. Un origen no permitido MUST recibir 403.

#### Scenario: Navegador ya abierto
- **WHEN** el Navegador SOLH ya tiene una ventana abierta y el shell pide abrir una URL externa
- **THEN** la URL se abre en ese Navegador y su ventana pasa al frente con el foco

#### Scenario: Origen no permitido
- **WHEN** llega el pedido con un `Origin` que no es el del shell
- **THEN** la API responde 403 y el Navegador no se inicia

### Requirement: Alternar la ventana nativa del Navegador
El botón del globo del Navegador MUST abrir el Navegador SOLH si no está abierto, traerlo al frente si está abierto sin foco y minimizarlo si ya tiene el foco. Un segundo clic mientras arranca MUST NOT abrir otro.

#### Scenario: Ventana con foco
- **WHEN** el Navegador tiene el foco y el usuario pulsa el botón del globo
- **THEN** el Navegador se minimiza y el escritorio queda visible

#### Scenario: Ventana sin foco
- **WHEN** el Navegador está abierto detrás del escritorio y el usuario pulsa el botón del globo
- **THEN** el Navegador pasa al frente con el foco

#### Scenario: Doble clic al arrancar
- **WHEN** el usuario pulsa dos veces el botón mientras el Navegador todavía no mostró su ventana
- **THEN** solo hay un proceso del Navegador

### Requirement: Ubicación de cada tipo de ventana
La ventana del escritorio MUST mostrarse sin marco y cubriendo la pantalla. Las ventanas del Navegador SOLH MUST mostrarse con marco y centradas, con su tamaño inicial de 1100 × 740. Los enlaces que abre `xdg-open` MUST ir al mismo Navegador.

#### Scenario: Navegador
- **WHEN** el usuario abre el Navegador con el botón del globo
- **THEN** el Navegador aparece con marco y centrado en la pantalla

#### Scenario: Enlace abierto por xdg-open
- **WHEN** una terminal abre un enlace con `xdg-open`
- **THEN** el enlace se abre en el Navegador SOLH (en una pestaña nueva si ya estaba abierto) y su ventana pasa al frente

### Requirement: Navegador simulado
Con `solhd --simular`, el pedido MUST validarse igual (método, origen y URL) y MUST NOT iniciar el Navegador.

#### Scenario: Pedido simulado válido
- **WHEN** `solhd --simular` recibe un pedido válido
- **THEN** responde `{"estado": "simulado"}` y no se inicia ningún proceso
