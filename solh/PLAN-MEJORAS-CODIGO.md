# Plan de mejoras de diseño y mantenibilidad

## Objetivo

Reducir el acoplamiento y el costo de cambiar el shell y los servicios de SOLH, preservando el comportamiento actual, las garantías de seguridad y los límites entre procesos. El plan responde a la revisión estática del código; no propone una reescritura general ni cambios de arquitectura sin una necesidad concreta.

## Criterios generales

- Mantener la composición de dependencias reales y simuladas en un punto claro. Los módulos de dominio no deben detectar por su cuenta si están en modo simulado.
- Extraer una responsabilidad cuando tenga estado, ciclo de vida o reglas propias; evitar dividir archivos solo para reducir su cantidad de líneas.
- Mantener la API HTTP, los manifiestos de complementos y el comportamiento visible compatibles, salvo que una etapa documente expresamente una corrección.
- Preservar las validaciones de `Host`, `Origin` y token, los límites de escritura de archivos y las órdenes privilegiadas permitidas.
- Hacer cambios pequeños, revisables y con pruebas de regresión específicas antes de avanzar a la etapa siguiente.

## Etapa 1: hacer recuperable la carga de CSS de complementos

**Problema:** `profiles/kiosk/shell/main.js`, función `cargarHojas`: la ruta se añade a `hojasCargadas` antes de conocer el resultado. Si falla la carga, un nuevo intento no vuelve a solicitarla.

**Trabajo:**

1. Representar cada CSS como pendiente, cargado o fallido, o mantener en el conjunto únicamente las rutas cargadas correctamente.
2. En `load`, registrar el éxito y resolver la espera. En `error`, retirar la ruta del registro para permitir un nuevo intento.
3. Definir el comportamiento del timeout: evitar que una hoja que sigue pendiente se marque como cargada. Si se conserva un límite de espera, el siguiente intento debe poder reintentarla.
4. Asegurar que dos aplicaciones que solicitan la misma hoja simultáneamente compartan una sola carga pendiente.
5. Agregar pruebas para éxito, error seguido de reintento y solicitudes concurrentes de la misma ruta.

**Criterio de cierre:** una hoja exitosa se carga una sola vez; una hoja fallida puede reintentarse; la carga de una aplicación no queda bloqueada indefinidamente.

## Etapa 2: paralelizar el descubrimiento inicial de aplicaciones

**Problema:** al inicio de `main.js`, las consultas de complementos, aplicaciones Linux y estado del instalador se esperan en serie aunque no dependen unas de otras.

**Trabajo:**

1. Confirmar que las tres consultas no dependen del resultado de otra.
2. Lanzarlas juntas con `Promise.all` (o `Promise.allSettled` si se necesita aislar fallos por consulta).
3. Conservar el comportamiento actual cuando una API no responde: esa categoría de aplicaciones queda vacía o no disponible, sin impedir que se muestren las demás.
4. Mantener la construcción del registro de mosaicos después de reunir los resultados, evitando que el orden de respuesta de red cambie el orden visual.
5. Agregar pruebas para fallo aislado, respuestas vacías y orden estable.

**Criterio de cierre:** las consultas independientes se ejecutan concurrentemente y el fallo de una no impide cargar las otras categorías.

## Etapa 3: separar las responsabilidades principales del shell

**Problema:** `profiles/kiosk/shell/main.js` coordina el descubrimiento de aplicaciones y también contiene lógica de dock, menús, ventanas, geometría y ciclo de vida. Esto concentra cambios no relacionados en un mismo módulo.

**Diseño propuesto:** conservar `main.js` como composición e inicialización, y mover responsabilidades a módulos del shell sin introducir un framework ni un proceso de compilación.

**Trabajo:**

1. Identificar las dependencias y el estado compartido de las secciones actuales antes de mover código.
2. Extraer primero el manejo de geometría, movimiento, redimensionado y maximización de ventanas a un módulo con una interfaz explícita.
3. Extraer después la creación/sincronización del dock y sus elementos, manteniendo separado el registro de aplicaciones si resulta útil para reducir dependencias.
4. Pasar dependencias necesarias como argumentos o mediante una interfaz pequeña; evitar que los nuevos módulos importen todo `main.js` o creen ciclos de importación.
5. Mantener la gestión de apertura/cierre de ventanas en un único dueño del estado. No duplicar mapas de ventanas ni reglas de foco.
6. Migrar y ampliar las pruebas existentes de ventanas, dock, menú y varios monitores para que cubran las nuevas fronteras.
7. Hacer una extracción por cambio, verificando que el shell siga cargando cada aplicación y complemento de la misma forma.

**Criterio de cierre:** `main.js` inicializa los componentes y conecta eventos, mientras cada módulo extraído controla una responsabilidad con estado y entradas/salidas claras.

## Etapa 4: acotar el contexto de dependencias de `solhd`

**Problema:** `solhd/src/main.rs` es el punto de composición correcto para construir servicios reales o simulados, pero la estructura `Config` agrupa adaptadores de varios dominios y algunos grupos de rutas reciben varios de ellos individualmente.

**Trabajo:**

1. Mantener en `main.rs` la creación de adaptadores reales y simulados; no mover esa decisión a los módulos de rutas.
2. Revisar por uso qué rutas necesitan qué capacidades y agrupar solo las que formen un contexto cohesivo (por ejemplo, capacidades de Ajustes o de archivos), sin pasar el `Config` completo a todos los handlers.
3. Preferir referencias a interfaces/adaptadores existentes antes que agregar un contenedor genérico de servicios o dependencias globales.
4. Mantener explícito el orden de precedencia entre rutas propias y complementos.
5. Agregar pruebas de construcción real/simulada y de enrutamiento que demuestren que cada handler recibe solo las capacidades requeridas y conserva las respuestas actuales.
6. Documentar las razones si un grupo necesita deliberadamente más de una capacidad (por ejemplo, una ruta que combina brillo y detección de equipo).

**Criterio de cierre:** los handlers dependen de las capacidades que usan, el armado real/simulado permanece centralizado y no se debilitan las validaciones comunes de entrada.

## Etapa 5: revisar los módulos grandes por responsabilidad

**Candidatos iniciales:**

- `visor/src/navegador.rs` y sus módulos relacionados.
- `visor/src/webapps.rs`.
- `sesion/src/drivers.rs`.
- `solhd/src/tienda.rs`.
- Otros módulos grandes de dominios con cambios frecuentes, según evidencia del historial y del uso.

**Trabajo para cada candidato:**

1. Separar visualmente código de pruebas para entender el tamaño real de la implementación y no confundir volumen de pruebas con responsabilidades de producción.
2. Dibujar las responsabilidades y sus dependencias actuales antes de extraer código.
3. Buscar mezclas concretas, como política de negocio junto con invocación de procesos, protocolo junto con persistencia, o presentación de errores junto con operaciones del sistema.
4. Extraer primero funciones puras o adaptadores con una interfaz estable; conservar las reglas de dominio en un único sitio.
5. Evitar módulos genéricos sin dueño claro y abstracciones añadidas solo por cumplir una interpretación mecánica de SOLID.
6. Añadir pruebas de regresión alrededor del límite elegido y verificar que las llamadas externas se sigan haciendo con argumentos restringidos.

**Criterio de cierre:** cada módulo extraído tiene una responsabilidad descrita, dependencias explícitas y pruebas propias; el módulo original queda como coordinador si el dominio necesita coordinación.

## Orden y entregables

1. Etapas 1 y 2: correcciones acotadas del shell, con bajo riesgo y beneficio inmediato.
2. Etapa 3: refactorización incremental del shell, una responsabilidad por cambio.
3. Etapa 4: ajuste de dependencias en `solhd`, conservando el punto de composición.
4. Etapa 5: refactorizaciones por módulo, priorizadas por cambios frecuentes o defectos observados.

Cada etapa debe dejar un cambio revisable, pruebas automatizadas que cubran el comportamiento tocado y una nota breve de compatibilidad si cambia un límite entre módulos. No ejecutar constructores de imágenes ni operaciones que publiquen o alteren medios durante estas tareas.

## Fuera de alcance

- Reescribir el servidor HTTP o introducir un framework web.
- Crear un workspace de Cargo como parte de esta refactorización.
- Cambiar el protocolo de complementos, la API o el formato de manifiestos sin una necesidad independiente.
- Cambiar reglas de seguridad, permisos, sudoers o comportamiento de instalación.
- Reducir archivos basándose únicamente en un límite arbitrario de líneas.
