// El dock: un mosaico por aplicación fijada, con su orden (arrastrando), su indicador de carga y el foco por teclado. Aquí no se sabe nada de ventanas:
// main.js, su único dueño, dice cuáles están abiertas y qué hacer al pulsar un mosaico. Los botones de programas nativos los agrega dock-nativas.js al final
// (`data-nativa`): no se reordenan ni se guardan.

// Las que vienen fijadas la primera vez.
const FIJOS_INICIALES = 'archivos,editor,navegador,terminal';

/** El icono de un mosaico (dock y menú): una imagen propia (las apps de Linux traen la suya) o uno del juego de iconos de SOLH. */
export const iconoApp = (app, { h, ico }) => app.imagen
  ? h('img', { src: app.imagen, alt: '', draggable: 'false', style: 'width:100%;height:100%;object-fit:contain' })
  : ico(app.icono ?? 'settings');

/**
 * `porId`: registro de aplicaciones que pueden fijarse (lo mantiene main.js). `estaAbierta(id)`, `pulsar(app)` y `abrir(app)` («Abrir» del clic derecho)
 * van a las ventanas. `alCambiarVacio()`: el dock pasó a estar vacío o dejó de estarlo. `alFijar()`: apareció un mosaico nuevo.
 */
export function crearDock({ nodo: dock, porId, h, ico, almacen, menuContextual, estaAbierta, pulsar, abrir, alCambiarVacio, alFijar,
  pagina = document, ventana = window }) {
  const botones = new Map();
  const orden = [...new Set([...almacen.leer('dock.orden', '').split(','), ...porId.keys()])].filter(id => porId.has(id));
  // El dock solo muestra las aplicaciones fijadas (clic derecho en el menú de SOLH las agrega; clic derecho en el dock las libera).
  const fijos = new Set(almacen.leer('dock.fijos', FIJOS_INICIALES).split(',').filter(id => porId.has(id)));
  const primeraNativa = () => dock.querySelector('[data-nativa]');

  // Mientras se abre una aplicación (se carga su código, se monta y, en algunas, se arranca algo en segundo plano) su mosaico muestra un indicador de carga.
  // Aparece desde el primer instante (el icono se atenúa y gira) y un segundo clic mientras tanto no abre otra vez.
  const abriendo = new Set();
  async function conCarga(boton, tarea) {
    if (!boton) return tarea(); // la app no está fijada en el dock: no hay botón que animar
    const id = boton.dataset.id;
    if (abriendo.has(id)) return;
    abriendo.add(id);
    const giro = h('span', { class: 'mosaico-giro', 'aria-hidden': 'true' });
    boton.classList.add('cargando'); boton.setAttribute('aria-busy', 'true'); boton.append(giro);
    try { await tarea(); }
    finally {
      giro.remove();
      boton.classList.remove('cargando');
      boton.removeAttribute('aria-busy');
      abriendo.delete(id);
    }
  }

  function crearBoton(m) {
    const boton = h('button', {
      type: 'button', class: 'mosaico', draggable: 'false', 'data-id': m.id, 'data-tooltip': m.listo ? m.nombre : `${m.nombre} · aún no disponible`, 'data-tono': m.tono, style: m.estilo,
      'aria-label': m.listo ? m.nombre : `${m.nombre} (aún no disponible)`,
      'aria-pressed': m.abrir ? null : 'false', tabindex: '-1',
      onclick: () => conCarga(boton, () => (m.abrir ? m.abrir() : pulsar(m))),
    }, iconoApp(m, { h, ico }), m.aviso ? h('span', { class: 'aviso-punto', 'aria-hidden': 'true' }) : null);
    boton.addEventListener('contextmenu', e => {
      e.preventDefault();
      const caja = boton.getBoundingClientRect();
      menuContextual(e.clientX, caja.top, [
        ...(m.listo ? [['Abrir', () => conCarga(boton, () => (m.abrir ? m.abrir() : abrir(m)))]] : []),
        ['Liberar del dock', () => alternarFijo(m.id, false)],
      ], pagina.body, { arriba: true });
    });
    return boton;
  }

  function ajustar() {
    const lista = [...dock.children];
    dock.hidden = lista.length === 0;
    const raiz = pagina.documentElement;
    const vacio = lista.length === 0;
    if (raiz.hasAttribute('data-dock-vacio') !== vacio) {
      raiz.toggleAttribute('data-dock-vacio', vacio);
      alCambiarVacio();
    }
    if (!lista.some(b => b.tabIndex === 0) && lista[0]) lista[0].tabIndex = 0;
  }

  /** `aria-pressed` de cada mosaico según las ventanas que haya a la vista. */
  function marcarAbiertas() {
    for (const [id, boton] of botones) {
      if (boton.hasAttribute('aria-pressed')) boton.setAttribute('aria-pressed', String(estaAbierta(id)));
    }
  }

  function alternarFijo(id, fijar) {
    const m = porId.get(id);
    if (!m || fijar === fijos.has(id)) return;
    if (fijar) {
      fijos.add(id);
      const boton = crearBoton(m);
      if (boton.hasAttribute('aria-pressed')) boton.setAttribute('aria-pressed', String(estaAbierta(id)));
      botones.set(id, boton);
      alFijar();
      // Respeta el orden guardado: se inserta antes del primer botón que le siga.
      const despues = [...dock.children].find(b => orden.indexOf(b.dataset.id) > orden.indexOf(id));
      dock.insertBefore(boton, despues ?? primeraNativa());
    } else {
      fijos.delete(id);
      const boton = botones.get(id);
      const tenia = boton?.tabIndex === 0;
      boton?.remove();
      botones.delete(id);
      if (tenia && dock.firstElementChild) dock.firstElementChild.tabIndex = 0;
    }
    almacen.guardar('dock.fijos', [...fijos].join(','));
    ajustar();
  }

  // Durante el gesto cada botón conserva su sitio en el DOM. Solo al soltar se guarda el orden.
  let gesto = null;
  let omitirClic = false;
  dock.addEventListener('dragstart', e => e.preventDefault());
  dock.addEventListener('pointerdown', e => {
    if (!e.isPrimary || e.button !== 0 || gesto) return;
    omitirClic = false;
    const boton = e.target.closest('.mosaico');
    if (!boton || boton.dataset.nativa) return;
    const propios = [...dock.children].filter(b => !b.dataset.nativa);
    const origen = propios.indexOf(boton);
    gesto = { boton, botones: propios, origen, destino: origen, id: e.pointerId, x: e.clientX, y: e.clientY,
      sitios: propios.map(b => b.getBoundingClientRect()), moviendo: false };
    boton.setPointerCapture(e.pointerId);
  });
  function mover(e) {
    const g = gesto;
    if (!g || g.id !== e.pointerId) return;
    const dx = e.clientX - g.x, dy = e.clientY - g.y;
    if (!g.moviendo) {
      if (Math.hypot(dx, dy) < 6) return;
      g.moviendo = true;
      dock.classList.add('reordenando');
      g.boton.classList.add('en-movimiento');
    }
    g.boton.style.transform = `translate(${dx}px, ${dy}px)`;
    const centro = g.sitios[g.origen].left + g.sitios[g.origen].width / 2 + dx;
    let destino = 0;
    for (let i = 1; i < g.sitios.length; i++) {
      if (centro >= (g.sitios[i - 1].right + g.sitios[i].left) / 2) destino = i;
    }
    if (destino === g.destino) return;
    g.destino = destino;
    g.botones.forEach((b, i) => {
      if (b === g.boton) return;
      let sitio = i;
      if (i > g.origen && i <= destino) sitio--;
      if (i < g.origen && i >= destino) sitio++;
      b.style.transform = `translateX(${g.sitios[sitio].left - g.sitios[i].left}px)`;
    });
  }
  dock.addEventListener('pointermove', mover);
  function terminar(confirmar) {
    const g = gesto;
    if (!g) return;
    gesto = null;
    if (g.boton.hasPointerCapture(g.id)) g.boton.releasePointerCapture(g.id);
    if (!g.moviendo) return;
    omitirClic = true;
    dock.classList.remove('reordenando');
    g.boton.classList.remove('en-movimiento');
    for (const b of g.botones) b.style.removeProperty('transform');
    if (confirmar && g.destino !== g.origen) {
      const antes = g.botones[g.destino + (g.destino > g.origen ? 1 : 0)] ?? primeraNativa();
      dock.insertBefore(g.boton, antes);
      almacen.guardar('dock.orden', [...dock.children].map(b => b.dataset.id).filter(Boolean).join(','));
    }
  }
  dock.addEventListener('pointerup', e => {
    if (gesto?.id !== e.pointerId) return;
    mover(e);
    const r = dock.getBoundingClientRect();
    terminar(e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom);
  });
  for (const tipo of ['pointercancel', 'lostpointercapture']) {
    dock.addEventListener(tipo, e => { if (gesto?.id === e.pointerId) terminar(false); });
  }
  dock.addEventListener('click', e => {
    if (omitirClic && e.detail) { e.preventDefault(); e.stopImmediatePropagation(); }
    omitirClic = false;
  }, true);
  pagina.addEventListener('keydown', e => {
    if (e.key === 'Escape' && gesto?.moviendo) {
      e.preventDefault(); e.stopPropagation(); terminar(false);
    }
  }, true);
  ventana.addEventListener('blur', () => terminar(false));

  // Flechas, Inicio y Fin mueven el foco por el dock (un solo tabulador de entrada).
  dock.addEventListener('keydown', e => {
    const lista = [...dock.querySelectorAll('.mosaico')];
    const i = lista.indexOf(pagina.activeElement);
    const destino = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: lista.length - 1 }[e.key];
    if (destino === undefined || i < 0) return;
    e.preventDefault();
    lista.forEach(b => { b.tabIndex = -1; });
    const siguiente = lista[(destino + lista.length) % lista.length];
    siguiente.tabIndex = 0;
    siguiente.focus();
  });

  return {
    orden,
    boton: id => botones.get(id) ?? null,
    fijada: id => fijos.has(id),
    alternarFijo,
    conCarga,
    ajustar,
    marcarAbiertas,
    /** Dibuja los mosaicos fijados. */
    iniciar() {
      for (const id of orden) {
        if (!fijos.has(id)) continue;
        const boton = crearBoton(porId.get(id));
        botones.set(id, boton);
        dock.append(boton);
      }
      ajustar();
    },
    /** Una aplicación que se acaba de instalar. Las que vienen fijadas por omisión se fijan solas si el usuario nunca tocó el dock. */
    agregar(id) {
      orden.push(id);
      if (FIJOS_INICIALES.split(',').includes(id) && almacen.leer('dock.fijos', '') === '') alternarFijo(id, true);
    },
    /** Una aplicación que se desinstaló. Se llama antes de sacarla de `porId`. */
    quitar(id) {
      if (fijos.has(id)) alternarFijo(id, false);
      const i = orden.indexOf(id);
      if (i >= 0) orden.splice(i, 1);
    },
  };
}
