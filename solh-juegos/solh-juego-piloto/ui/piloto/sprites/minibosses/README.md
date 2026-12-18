# Minijefes de la etapa 13

Dieciséis minijefes exclusivos (`m01-barracuda` … `m16-nemesis`) con sprites propios por estado, definición de datos y animaciones. Se cargan solo con la configuración experimental `?minijefes`: la campaña original no los usa ni paga estas hojas. El registro de comportamiento está en `ui/piloto/minijefes.js` y la integración en `ui/piloto/mundo.js`.

## Contenido

- `originals/`: archivos del ZIP sin modificar (`original-composicion.png`, 16 referencias `referencias/minijefe-XX.png` y `README.txt`). Son recortes de una composición con fondo y efectos incorporados; el README del ZIP advierte que no son sprites definitivos y que sus diseños no coinciden con el catálogo del pedido, que es la fuente de verdad. **No se recortan ni se sobrescriben.**
- `m01-barracuda/` … `m16-nemesis/`: diez PNG (uno por estado: `esperando`, `entrada`, `presentacion`, `combate`, `transicionFase`, `danoCritico`, `derrota`, `destruccion`, `recompensa` y `eliminacion`), `definition.json` (id, nombre, nivel, anclas, componentes, hitboxes, fases, recompensas, efectos y sonidos) y `animations.json` (archivo, fila, cuadros, pasos por cuadro y ciclo).
- `shared/`: cuatro piezas reutilizables (`body`, `turrets`, `engines`, `components`) con dos cuadros cada una y sus JSON. La vida y los puntos de cada pieza los lleva la simulación, no el atlas.

## Correspondencia con el pedido

El pedido nombra cuatro láminas (`maritime.png`, `jungle.png`, `desert.png`, `night.png`) y ocho archivos por minijefe (`body`, `damaged`, `components`, `turrets`, `engines`, `destruction`, `animations.json`, `definition.json`). El ZIP recibido **no trae esas cuatro láminas**: trae una composición y 16 recortes de referencia opacos, que se conservan tal cual en `originals/`. La implementación prefiere la máquina de estados de diez estados del pedido (sección 6) a los ocho nombres de archivo de la sección 3, que son orientativos («cuando corresponda»):

| Archivo sugerido | Estado usado |
|---|---|
| `body.png` | `combate.png` |
| `damaged.png` | `danoCritico.png` |
| `destruction.png` | `destruccion.png` |
| `components.png`, `turrets.png`, `engines.png` | cuatro piezas en `shared/` + componentes dibujados en `dibujo.js` |

Cada estado tiene además `entrada`, `presentacion`, `transicionFase`, `derrota`, `recompensa`, `eliminacion` y `esperando`, con sus cuadros declarados en `animations.json`. Las paletas ya están diferenciadas por capítulo (mar, selva, desierto y noche).

## Generación

```bash
node herramientas/generar-minijefes.mjs
python3 herramientas/pintar-minijefes.py
```

Los PNG son de 160×160 px por cuadro (80×80 lógicos a escala 2), con **alfa binaria** (solo 0 o 255): 164 archivos nuevos, 1.753.245 píxeles opacos y ninguno semitransparente, verificados en `pruebas/minijefes13.test.js`. Las siluetas son provisionales y se pueden sustituir sin tocar la lógica ni los estados.

## Convenciones

- El ancla de cada hoja es el centro de la celda; el minijefe se dibuja a escala 0,5 sobre la lógica 240×320.
- Los avisos, marcadores de fase y barras de componentes se dibujan aparte, en `dibujo.js`: no forman parte del PNG.
- `m13-fantasma` usa el estado `eliminacion` con alfa reducido para simular ocultación; el colapso real lo decide `mundo.js`.
- Las fases y los patrones se leen de `definition.json`; los patrones están implementados en `armas.js` y usan proyectiles ya existentes.

## Verificación

`node --test pruebas/minijefes13.test.js` comprueba los diez estados PNG por minijefe, la alfa, el registro, las fases, los componentes, el premio único y el determinismo. `node pruebas/navegador.mjs minijefes13` carga las 16 hojas en Chromium, dibuja cada minijefe y sus fases y guarda las capturas en `docs/capturas/`. El laboratorio de desarrollo es `herramientas/minijefes13.html` (no se instala en el paquete).
