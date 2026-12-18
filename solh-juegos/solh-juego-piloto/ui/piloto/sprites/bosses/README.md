# Jefes principales — etapa 14

Cuatro encuentros experimentales para los niveles 5, 10, 15 y 20. Se activan solo con `?jefes` (o `crearJuego({ jefes: true })`); sin esa opción el juego carga los cuatro jefes originales y no pide ninguno de estos archivos.

## Estructura

```
bosses/
├── originals/            referencias del ZIP, sin modificar
│   ├── poseidon.png  coloso.png  anubis.png  omega.png
│   └── composicion.png  README.txt
├── b01-poseidon/         definition.json + animations.json + PNG
├── b02-coloso/
├── b03-anubis/
├── b04-omega/
├── shared/               definition.json + animations.json + piezas reutilizables
└── README.md
```

Las 16 referencias de la etapa 13 siguen intactas en `../minibosses/originals/referencias/`.

Cada carpeta de jefe contiene:

- **14 PNG de estado**: `esperando`, `advertencia`, `entrada`, `presentacion`, `preparacion`, `combate`, `transicionFase`, `transformacion`, `danoCritico`, `derrota`, `destruccion`, `recompensa`, `finalizacionNivel` y `eliminacion`.
- **6 PNG de capa**: `capa-casco.png`, `capa-torretas.png`, `capa-motores.png`, `capa-nucleo.png`, `capa-escudo.png` y `capa-danos.png`.
- **Alias del pedido**: `body.png`, `armor.png`, `components.png`, `turrets.png`, `engines.png`, `core.png`, `damaged.png`, `critical.png`, `transformation.png` y `destruction.png`. No son animaciones nuevas: copias legibles de las capas y estados anteriores para respetar los nombres del pedido sin duplicar cuadros ni cambiar el orden de dibujo.
- **`definition.json`** y **`animations.json`**: las 14 animaciones y las 6 capas; los alias no aparecen en `animations.json` a propósito.

Correspondencia de los alias:

| Nombre del pedido | Archivo real | Uso |
|---|---|---|
| `body.png` | `capa-casco.png` | silueta y blindaje principal |
| `armor.png` | `capa-escudo.png` | envolvente de escudo |
| `components.png`, `turrets.png` | `capa-torretas.png` | torretas y módulos visibles |
| `engines.png` | `capa-motores.png` | propulsión |
| `core.png` | `capa-nucleo.png` | núcleo y puntos débiles |
| `damaged.png`, `critical.png` | `danoCritico.png` | daño localizado |
| `transformation.png` | `transformacion.png` | fase de transformación |
| `destruction.png` | `destruccion.png` | secuencia final |

`shared/` contiene `body`, `turrets`, `engines`, `components`, `core`, `shield`, `armor`, `warning`, `energy` y `debris`, todos en `animations.json` con dos cuadros. La carga en producción usa los seis primeros para los componentes; los cuatro últimos están preparados para advertencias, energía y restos.

## Originales y recursos generados

Los PNG de `originals/` son las referencias recibidas en el ZIP de la etapa 14: tienen fondo, iluminación y efectos incorporados, y en algunos casos perspectiva. **No se recortan ni se modifican**. Se conservan como documentación y como muestra de paleta; las siluetas definitivas se pintan aparte, de forma determinista, en `b01-…/…png`.

Los recursos generados tienen transparencia real: el canal alfa solo vale 0 o 255. Las referencias con alfa parcial están únicamente en `originals/`. Los sprites no incluyen textos, escenarios ni interfaces. El tamaño lógico de cada jefe sale de `definition.json` y es independiente del tamaño del PNG; las hitboxes se definen en el registro `ui/piloto/jefes.js`, no se derivan de la imagen.

Se generan con:

```bash
node herramientas/generar-jefes.mjs
python3 herramientas/pintar-jefes.py
```

## Decisiones y límites

- **Anubis**: el ZIP trae orugas, pero el pedido describe seis patas mecánicas. Se sigue el pedido; la divergencia queda documentada y la referencia original se conserva sin cambios.
- Las siluetas son **provisionales**: no hay fotogramas definitivos de transformación ni capas separadas en los originales. Las transformaciones se resuelven con capas independientes y escalado de Canvas sobre la simulación, sin inventar cuadros en los originales.
- No hay música nueva. `sonido.js` prepara identificadores de eventos `jefe:*` y el registro reserva cuatro músicas de combate; la producción de audio corresponde a la etapa 17.
- Las líneas indicadoras y los destellos se dibujan sobre la escena y avisan antes de los patrones especiales; no cambian colisiones ni trayectorias.
- Los efectos respetan los perfiles gráficos, la tecla F (efectos reducidos) y la opción de vibración. Solo se activan con `?jefes`.
- La campaña por omisión, los 16 minijefes de la etapa 13 y los cuatro jefes originales siguen intactos. La huella de la simulación original no cambia.
- Sin revisión visual humana ni pruebas manuales en SOLH con `?jefes`: las capturas se generan en Chromium sin ventana y solo se han comprobado por píxeles y por pruebas automáticas.
