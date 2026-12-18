# capturas-de-pantalla Specification

## Purpose

Permite guardar capturas PNG de la pantalla completa, de la ventana enfocada, de un rectángulo o de una región que elige el usuario, desde el panel o con Impr Pant.

## Requirements

### Requirement: Captura de pantalla completa
Mayús+Impr Pant y el panel MUST guardar un PNG con todo el escritorio (todos los monitores) en `Imágenes/Capturas de pantalla` o en la carpeta de imágenes configurada.

#### Scenario: Mayús+Impr Pant
- **WHEN** el usuario pulsa Mayús+Impr Pant
- **THEN** aparece un PNG nuevo con el tamaño total del escritorio en la carpeta de capturas

### Requirement: Captura de la ventana enfocada
Alt+Impr Pant MUST guardar solo la ventana enfocada (con su marco) cuando se la puede ubicar: maximizada o a pantalla completa, o con el marco del tema de SOLH, que labwc dibuja también en las aplicaciones de Xwayland. Si no se la puede ubicar, MUST guardar la salida principal entera e informar en la respuesta de la API que se entregó la salida completa.

#### Scenario: Navegador enfocado
- **WHEN** el Navegador SOLH tiene el foco y el usuario pulsa Alt+Impr Pant
- **THEN** el PNG tiene el tamaño de la ventana del Navegador, con su marco, y nada del resto del escritorio

#### Scenario: App de X11 enfocada
- **WHEN** una app de X11 que corre en Xwayland (por ejemplo una terminal) tiene el foco y el usuario pulsa Alt+Impr Pant
- **THEN** el PNG tiene el tamaño de la ventana de esa app, con su marco, y nada del resto del escritorio

#### Scenario: Ventana que no se puede ubicar
- **WHEN** la ventana enfocada no tiene el marco del tema y no ocupa la salida entera
- **THEN** el PNG contiene la salida principal y la respuesta informa que se entregó la salida completa

### Requirement: Captura de una región elegida
Impr Pant MUST dejar que el usuario marque un rectángulo con el ratón. Esc o el vencimiento del plazo MUST cancelar sin guardar nada.

#### Scenario: Región marcada
- **WHEN** el usuario pulsa Impr Pant y arrastra un rectángulo
- **THEN** se guarda un PNG con exactamente ese rectángulo

#### Scenario: Cancelación
- **WHEN** el usuario pulsa Impr Pant y luego Esc
- **THEN** no se guarda ningún archivo y la API informa que se canceló

### Requirement: Una captura no revela el escritorio bloqueado
Con la sesión bloqueada, una captura MUST NOT contener nada del escritorio ni de otras ventanas: como mucho, la pantalla de bloqueo.

#### Scenario: Captura durante el bloqueo
- **WHEN** la sesión está bloqueada y llega un pedido de captura de pantalla completa
- **THEN** el PNG resultante, si se guarda, solo muestra la pantalla de bloqueo

### Requirement: Captura simulada
Con `solhd --simular`, el cuerpo del pedido MUST validarse igual (JSON de hasta 4096 bytes) y la captura real MUST omitirse.

#### Scenario: Cuerpo demasiado grande en simulado
- **WHEN** `solhd --simular` recibe un pedido de captura con un cuerpo de más de 4096 bytes
- **THEN** lo rechaza igual que en el modo real
