# portapapeles Specification

## Purpose

Define el historial opcional de texto copiado y cómo se conserva lo copiado cuando la app que lo copió se cierra, sin escribir nunca el contenido a disco.

## Requirements

### Requirement: Historial opcional y solo en memoria
El historial MUST estar apagado por omisión. Encendido, MUST guardar solo texto, como máximo 50 elementos de hasta 100 000 bytes, sin duplicados y con el más reciente primero, y MUST NOT escribir el contenido a disco. Apagarlo MUST borrar lo guardado.

#### Scenario: Copiar con el historial encendido
- **WHEN** el historial está encendido y el usuario copia un texto en el Navegador SOLH
- **THEN** el texto aparece primero en el historial del panel

#### Scenario: Apagar el historial
- **WHEN** el usuario apaga el historial
- **THEN** la lista queda vacía y no hay ningún rastro del contenido en disco

### Requirement: Textos de gestores de contraseñas
Lo copiado con la marca `x-kde-passwordManagerHint` MUST NOT registrarse en el historial.

#### Scenario: Contraseña copiada
- **WHEN** un gestor de contraseñas copia un texto con esa marca
- **THEN** el texto se puede pegar pero no aparece en el historial

### Requirement: Pegar desde el historial
Elegir un elemento del historial MUST dejarlo como contenido actual del portapapeles para cualquier app de la sesión.

#### Scenario: Pegar un elemento anterior
- **WHEN** el usuario elige un elemento viejo del historial y pulsa Ctrl+V en el Navegador SOLH
- **THEN** el Navegador pega ese texto

### Requirement: Reposición al cerrar la app dueña
Con el historial encendido, si la app que copió el texto se cierra, el último texto copiado MUST seguir disponible para pegar.

#### Scenario: Copiar y cerrar
- **WHEN** el usuario copia un texto en el Navegador SOLH, cierra el Navegador y pega en el Editor
- **THEN** se pega el texto copiado
