// Geometría de las ventanas del escritorio: mover con la barra de título, cambiar el tamaño por los bordes, maximizar y restaurar, la cascada de las que abren
// nuevas y la reubicación cuando cambian los monitores. No sabe qué ventanas existen ni cuál tiene el foco: eso es de main.js, que le pasa los nodos.
//
// Mover: arrastrar la barra de título (no el contenido: ahí el arrastre es del texto, las listas y los archivos). Redimensionar: los bordes y las esquinas.
// Una ventana maximizada no se mueve ni se redimensiona.

export const MIN_ANCHO = 320, MIN_ALTO = 200;
export const BORDES = ['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw'];
export const CASCADA = 16; // paso diagonal de cascada al abrir las ventanas

const POSICION = ['left', 'top', 'width', 'height'];

/**
 * @param {object} deps
 * @param {{ clientWidth: number, clientHeight: number }} deps.zona  contenedor de las ventanas (todo el escritorio)
 * @param {() => Array} deps.monitores  monitores conocidos (vacío con uno solo: no cambia nada)
 * @param {(rect: {x:number,y:number,w:number,h:number}) => object | null} deps.monitorDe  monitor donde está un rectángulo
 * @param {(monitor: object) => {x:number,y:number,w:number,h:number}} deps.areaDe  área de trabajo de un monitor (sin panel ni dock)
 * @param {() => ({x:number,y:number,w:number,h:number} | null)} deps.areaPrincipal  área de trabajo del monitor principal
 * @param {Document} [deps.doc]
 * @param {Window} [deps.ventana]
 */
export function crearGeometriaVentanas({ zona, monitores, monitorDe, areaDe, areaPrincipal, doc = document, ventana = window }) {
  /** Fija la geometría actual de la ventana en píxeles (left/top/width/height), para poder moverla o cambiarle el tamaño. */
  function fijarGeometria(nodo) {
    const rect = nodo.getBoundingClientRect();
    const base = nodo.parentElement.getBoundingClientRect();
    nodo.style.width = rect.width + 'px';
    nodo.style.height = rect.height + 'px';
    nodo.style.left = rect.left - base.left + 'px';
    nodo.style.top = rect.top - base.top + 'px';
    nodo.style.right = 'auto';
    nodo.style.bottom = 'auto';
    return { rect, base };
  }

  // ---------------------------------------------------------------- mover
  let arrastre = null; // { nodo, x, y, izq, arr }
  // El mouse puede mandar más eventos que cuadros se dibujan: se guarda el último y se aplica una vez por cuadro.
  let ultimoMovimiento = null, cuadroPendiente = 0;

  function iniciarArrastre(nodo, evento) {
    if (evento.button !== 0 || nodo.classList.contains('maximizada')) return;
    if (!evento.target?.closest('.ventana-barra') || evento.target.closest('button, input, a, select, textarea, details, summary')) return;
    const { rect, base } = fijarGeometria(nodo);
    arrastre = { nodo, x: evento.clientX, y: evento.clientY, izq: rect.left - base.left, arr: rect.top - base.top };
    nodo.classList.add('en-movimiento-ventana'); // sin sombra mientras se mueve: el desenfoque de una ventana grande es caro de redibujar (el visor dibuja por CPU)
    evento.preventDefault();
  }

  function aplicarArrastre() {
    cuadroPendiente = 0;
    if (!arrastre || !ultimoMovimiento) return;
    // Cualquier ventana se puede posicionar en cualquier parte de la pantalla: no hay límite.
    const { nodo, x, y, izq, arr } = arrastre;
    nodo.style.left = (izq + ultimoMovimiento.x - x) + 'px';
    nodo.style.top = (arr + ultimoMovimiento.y - y) + 'px';
  }
  doc.addEventListener('pointermove', evento => {
    if (!arrastre) return;
    ultimoMovimiento = { x: evento.clientX, y: evento.clientY };
    if (!cuadroPendiente) cuadroPendiente = ventana.requestAnimationFrame(aplicarArrastre);
  });
  for (const evento of ['pointerup', 'pointercancel']) doc.addEventListener(evento, () => {
    if (arrastre) { aplicarArrastre(); arrastre.nodo.classList.remove('en-movimiento-ventana'); }
    arrastre = null; ultimoMovimiento = null;
  });

  // ---------------------------------------------------------------- redimensionar
  /** Cambia el tamaño tirando de un borde (`n`, `s`, `e`, `w`) o de una esquina (`ne`, `nw`, `se`, `sw`). Las ventanas no pasan de un mínimo ni salen por arriba. */
  function iniciarRedimension(nodo, borde, evento) {
    if (evento.button !== 0 || nodo.classList.contains('maximizada')) return;
    evento.preventDefault();
    evento.stopPropagation();
    const { rect, base } = fijarGeometria(nodo);
    const ini = { x: evento.clientX, y: evento.clientY, izq: rect.left - base.left, arr: rect.top - base.top, ancho: rect.width, alto: rect.height };
    const asa = evento.currentTarget;
    try { asa.setPointerCapture(evento.pointerId); } catch { /* sin captura: se sigue con los eventos del documento */ }
    nodo.classList.add('en-movimiento-ventana');
    const mover = e => {
      const dx = e.clientX - ini.x, dy = e.clientY - ini.y;
      let { izq, arr, ancho, alto } = ini;
      // Cada borde que se tira se queda dentro del área de las ventanas (entre el panel y el dock): ni más allá del mínimo ni fuera de la pantalla.
      if (borde.includes('e')) ancho = Math.min(Math.max(MIN_ANCHO, ini.ancho + dx), Math.max(MIN_ANCHO, base.width - ini.izq));
      if (borde.includes('s')) alto = Math.min(Math.max(MIN_ALTO, ini.alto + dy), Math.max(MIN_ALTO, base.height - ini.arr));
      if (borde.includes('w')) {
        ancho = Math.max(MIN_ANCHO, ini.ancho - dx); izq = ini.izq + ini.ancho - ancho;
        if (izq < 0) { ancho += izq; izq = 0; }
      }
      if (borde.includes('n')) {
        alto = Math.max(MIN_ALTO, ini.alto - dy); arr = ini.arr + ini.alto - alto;
        if (arr < 0) { alto += arr; arr = 0; }
      }
      Object.assign(nodo.style, { left: izq + 'px', top: arr + 'px', width: ancho + 'px', height: alto + 'px' });
    };
    const soltar = () => {
      nodo.classList.remove('en-movimiento-ventana');
      asa.removeEventListener('pointermove', mover);
      asa.removeEventListener('pointerup', soltar);
      asa.removeEventListener('pointercancel', soltar);
    };
    asa.addEventListener('pointermove', mover);
    asa.addEventListener('pointerup', soltar);
    asa.addEventListener('pointercancel', soltar);
  }

  // ---------------------------------------------------------------- maximizar
  const previas = new WeakMap(); // nodo → posición y tamaño antes de maximizar, para volver a ellos al restaurar

  /** Con varios monitores, una maximizada ocupa el área de trabajo del monitor en que está; con uno solo manda `inset: 0` de la hoja de estilos. */
  function ajustarMaximizada(nodo, rect = nodo.getBoundingClientRect()) {
    const m = monitores().length ? monitorDe({ x: rect.left, y: rect.top, w: rect.width, h: rect.height }) : null;
    if (!m) {
      for (const k of POSICION) nodo.style[k] = '';
      return;
    }
    const a = areaDe(m);
    Object.assign(nodo.style, { left: a.x + 'px', top: a.y + 'px', width: a.w + 'px', height: a.h + 'px' });
  }

  /** Maximiza o restaura la ventana. Devuelve `false` si ya estaba así (no hizo nada); quien llama pone al día su botón y, al restaurar, la cascada. */
  function maximizar(nodo, maximizada) {
    if (maximizada === nodo.classList.contains('maximizada')) return false;
    let rect;
    if (maximizada) {
      previas.set(nodo, Object.fromEntries(POSICION.map(k => [k, nodo.style[k]])));
      if (monitores().length) rect = nodo.getBoundingClientRect();
    }
    nodo.classList.toggle('maximizada', maximizada);
    // Al maximizar manda `inset: 0` (se quitan los píxeles fijos); al restaurar vuelve la geometría anterior, y si no tenía, la cascada.
    for (const k of [...POSICION, 'right', 'bottom']) nodo.style[k] = '';
    if (rect) ajustarMaximizada(nodo, rect);
    const previa = previas.get(nodo);
    if (!maximizada && previa) { Object.assign(nodo.style, previa); previas.delete(nodo); }
    return true;
  }

  // ---------------------------------------------------------------- abrir y reubicar
  /**
   * Cascada: la ventana `v` (`{ nodo, api }`), la `i`-ésima de las visibles, recibe tamaño y posición si todavía no tiene una fija (no se re-encasilla al hacer clic).
   * Con varios monitores abren en el área de trabajo de la principal (la zona es todo el escritorio).
   */
  function colocarEnCascada(v, i) {
    if (!v || v.nodo.style.left !== '' || v.nodo.classList.contains('maximizada')) return;
    const area = areaPrincipal();
    if (area) {
      const mx = Math.max(12, Math.min(48, area.w * 0.025)), my = Math.max(10, Math.min(24, area.h * 0.02));
      Object.assign(v.nodo.style, { left: area.x + mx + 'px', top: area.y + my + 'px', width: area.w - 2 * mx + 'px', height: area.h - my - 10 + 'px' });
    }
    v.api?.dimensionar?.(v.nodo);
    const rect = v.nodo.getBoundingClientRect();
    v.nodo.style.width = rect.width + 'px';
    v.nodo.style.height = rect.height + 'px';
    if (area) {
      v.nodo.style.left = Math.max(area.x, Math.min(area.x + CASCADA * (i + 1), area.x + area.w - rect.width)) + 'px';
      v.nodo.style.top = Math.max(area.y, Math.min(area.y + CASCADA * (i + 1), area.y + area.h - rect.height)) + 'px';
    } else {
      v.nodo.style.left = Math.max(0, Math.min(CASCADA * (i + 1), zona.clientWidth - rect.width)) + 'px';
      v.nodo.style.top = Math.max(0, Math.min(CASCADA * (i + 1), zona.clientHeight - rect.height)) + 'px';
    }
  }

  /**
   * Si cambia la disposición de los monitores (se quitó uno, se cambió la principal), las ventanas que quedaron fuera de la vista vuelven a la principal y las
   * maximizadas se ajustan al monitor en que están.
   */
  function reubicar(nodos) {
    const area = areaPrincipal();
    for (const n of nodos) {
      if (n.style.left === '' && !n.classList.contains('maximizada')) continue;
      const r = n.getBoundingClientRect();
      if (n.classList.contains('maximizada')) {
        ajustarMaximizada(n, r);
      } else if (r.right < 40 || r.left > ventana.innerWidth - 40 || r.bottom < 40 || r.top > ventana.innerHeight - 40) {
        const a = area ?? { x: 0, y: 34, w: ventana.innerWidth, h: ventana.innerHeight - 118 };
        n.style.left = a.x + 16 + 'px'; n.style.top = a.y + 16 + 'px';
      }
    }
  }

  return { iniciarArrastre, iniciarRedimension, maximizar, ajustarMaximizada, colocarEnCascada, reubicar };
}
