/** Mapa del proyecto: los archivos de código como tarjetas (con lo que define cada uno) y flechas de quién importa a quién.
 *  Se puede mover arrastrando el fondo y ampliar con la rueda. Clic en un archivo lo abre; clic en un símbolo abre su línea.
 *  Distribución por capas: a la izquierda los archivos que no dependen de otros; cada capa depende de las anteriores. */
const NS = 'http://www.w3.org/2000/svg';
const ANCHO = 230, SEP_X = 90, SEP_Y = 18, CAB = 38, FILA = 17, MAX_VISIBLES = 6, MAX_POR_COLUMNA = 24;
const LETRA = { 'función': 'ƒ', 'método': 'ƒ', clase: 'C', interfaz: 'I', tipo: 'T', estructura: 'S', enum: 'E', trait: 'T', 'módulo': 'M', constante: 'K' };

const s = (tag, attrs = {}, ...hijos) => {
  const n = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) if (v != null) n.setAttribute(k, v);
  for (const c of hijos) if (c != null) n.append(c);
  return n;
};

/** Nivel de cada nodo: 0 si no importa a nadie del proyecto; si no, 1 + el mayor nivel de lo que importa (los ciclos se cortan). */
export function niveles(n, aristas) {
  const sale = Array.from({ length: n }, () => []);
  for (const [a, b] of aristas) sale[a].push(b);
  const nivel = new Array(n).fill(-1), enCurso = new Uint8Array(n);
  const calc = i => {
    if (nivel[i] >= 0) return nivel[i];
    if (enCurso[i]) return 0;
    enCurso[i] = 1;
    let m = -1;
    for (const j of sale[i]) m = Math.max(m, calc(j));
    enCurso[i] = 0;
    return (nivel[i] = m + 1);
  };
  for (let i = 0; i < n; i++) calc(i);
  return nivel;
}

/** Posiciones {x, y, alto} de cada tarjeta. Los archivos sin ninguna relación van aparte, a la derecha. */
export function distribuir(nodos, aristas) {
  const n = nodos.length, conectado = new Uint8Array(n);
  for (const [a, b] of aristas) { conectado[a] = 1; conectado[b] = 1; }
  const nivel = niveles(n, aristas);
  const alto = nodos.map(x => CAB + Math.min(x.simbolos.length, MAX_VISIBLES) * FILA + (x.simbolos.length > MAX_VISIBLES ? FILA : 0) + 8);
  const grupos = new Map();
  nodos.forEach((_, i) => { const k = conectado[i] ? nivel[i] : 'sueltos'; if (!grupos.has(k)) grupos.set(k, []); grupos.get(k).push(i); });
  const claves = [...grupos.keys()].filter(k => k !== 'sueltos').sort((a, b) => a - b);
  if (grupos.has('sueltos')) claves.push('sueltos');
  const pos = new Array(n);
  let x = 0;
  for (const k of claves) {
    const lista = grupos.get(k).sort((a, b) => nodos[a].ruta.localeCompare(nodos[b].ruta));
    for (let c = 0; c < lista.length; c += MAX_POR_COLUMNA) {
      let y = 0;
      for (const i of lista.slice(c, c + MAX_POR_COLUMNA)) { pos[i] = { x, y, alto: alto[i] }; y += alto[i] + SEP_Y; }
      x += ANCHO + SEP_X;
    }
    if (k !== 'sueltos') x += 20;
  }
  return pos;
}

export function crearMapa({ E, h, ico, api, cuerpo, abrirArchivo, decir }) {
  const svg = s('svg', { class: 'ed-mapa-svg', role: 'img', 'aria-label': 'Mapa del proyecto' });
  const capa = s('g');
  svg.append(s('defs', {}, s('marker', { id: 'ed-flecha', viewBox: '0 0 10 10', refX: '9', refY: '5', markerWidth: '7', markerHeight: '7', orient: 'auto-start-reverse' }, s('path', { d: 'M0,0 L10,5 L0,10 z', class: 'ed-mapa-punta' }))), capa);
  const buscar = h('input', { class: 'aj-campo ed-campo', type: 'search', placeholder: 'Buscar archivo o símbolo…', 'aria-label': 'Buscar en el mapa', spellcheck: 'false' });
  const info = h('span', { class: 'ed-mapa-info', role: 'status' });
  const panel = h('section', { class: 'ed-mapa', hidden: true, 'aria-label': 'Mapa del proyecto' },
    h('header', { class: 'ed-mapa-barra' }, ico('enlace'), h('b', { texto: 'Mapa del proyecto' }), buscar, info,
      h('button', { type: 'button', class: 'fm-btn', title: 'Encuadrar todo', 'aria-label': 'Encuadrar todo', onclick: () => encuadrar() }, ico('pantalla-completa')),
      h('button', { type: 'button', class: 'fm-btn', title: 'Volver a analizar', 'aria-label': 'Volver a analizar', onclick: () => cargar() }, ico('actualizar')),
      h('button', { type: 'button', class: 'fm-btn', title: 'Cerrar el mapa (Esc)', 'aria-label': 'Cerrar el mapa', onclick: () => cerrar() }, ico('cerrar'))),
    svg);
  cuerpo.append(panel);

  let datos = null, pos = [], vista = { x: 20, y: 20, z: 1 }, tarjetas = [], lineas = [];
  const aplicar = () => capa.setAttribute('transform', `translate(${vista.x},${vista.y}) scale(${vista.z})`);

  function pintar() {
    capa.replaceChildren(); tarjetas = []; lineas = [];
    if (!datos) return;
    const { nodos, aristas } = datos;
    pos = distribuir(nodos, aristas);
    const gLineas = s('g', { class: 'ed-mapa-lineas' }), gNodos = s('g');
    for (const [a, b] of aristas) {
      // a importa b: la flecha va de a (derecha) a b (izquierda)
      const pa = pos[a], pb = pos[b];
      const x1 = pa.x, y1 = pa.y + CAB / 2, x2 = pb.x + ANCHO, y2 = pb.y + CAB / 2;
      const dx = Math.max(40, Math.abs(x1 - x2) / 2);
      const p = s('path', { d: `M${x1},${y1} C${x1 - dx},${y1} ${x2 + dx},${y2} ${x2},${y2}`, class: 'ed-mapa-arista', 'marker-end': 'url(#ed-flecha)' });
      p.dataset.a = a; p.dataset.b = b; lineas.push(p); gLineas.append(p);
    }
    nodos.forEach((nodo, i) => {
      const p = pos[i], nombre = nodo.ruta.split('/').pop(), dir = nodo.ruta.slice(0, -nombre.length - 1);
      const g = s('g', { class: 'ed-mapa-nodo', transform: `translate(${p.x},${p.y})`, tabindex: '0', role: 'button', 'aria-label': `${nodo.ruta}: ${nodo.simbolos.length} símbolos` });
      g.dataset.i = i;
      g.append(s('rect', { width: ANCHO, height: p.alto, rx: '8', class: 'ed-mapa-caja' }),
        s('text', { x: '10', y: '17', class: 'ed-mapa-nombre' }, nombre),
        s('text', { x: '10', y: '31', class: 'ed-mapa-dir' }, (dir || '.').slice(-38)));
      nodo.simbolos.slice(0, MAX_VISIBLES).forEach((sim, k) => {
        const t = s('text', { x: '12', y: String(CAB + 12 + k * FILA), class: 'ed-mapa-sim' }, s('tspan', { class: 'ed-mapa-letra' }, (LETRA[sim.tipo] ?? '·') + ' '), sim.nombre.slice(0, 28));
        t.dataset.linea = sim.linea; g.append(t);
      });
      if (nodo.simbolos.length > MAX_VISIBLES) g.append(s('text', { x: '12', y: String(CAB + 12 + MAX_VISIBLES * FILA), class: 'ed-mapa-dir' }, `+${nodo.simbolos.length - MAX_VISIBLES} más`));
      tarjetas.push(g); gNodos.append(g);
    });
    capa.append(gLineas, gNodos);
    info.textContent = `${nodos.length} archivos · ${aristas.length} dependencias${datos.truncado ? ' (proyecto grande: análisis parcial)' : ''}`;
    resaltar(null);
  }

  /** Resalta un nodo y sus relaciones (o, con `coinciden`, los que coinciden con la búsqueda). */
  function resaltar(i, coinciden = null) {
    const vecinos = new Set();
    if (i != null) for (const l of lineas) { if (+l.dataset.a === i) vecinos.add(+l.dataset.b); if (+l.dataset.b === i) vecinos.add(+l.dataset.a); }
    tarjetas.forEach((g, k) => {
      const atenuado = coinciden ? !coinciden.has(k) : (i != null && k !== i && !vecinos.has(k));
      g.classList.toggle('atenuado', atenuado); g.classList.toggle('elegido', k === i || !!coinciden?.has(k));
    });
    for (const l of lineas) {
      const toca = i != null && (+l.dataset.a === i || +l.dataset.b === i);
      l.classList.toggle('activa', toca); l.classList.toggle('atenuado', (i != null && !toca) || !!coinciden);
    }
  }

  function encuadrar(indices = null, legible = false) {
    if (!pos.length) return;
    const lista = indices ?? pos.map((_, i) => i);
    const minX = Math.min(...lista.map(i => pos[i].x)), minY = Math.min(...lista.map(i => pos[i].y));
    const maxX = Math.max(...lista.map(i => pos[i].x + ANCHO)), maxY = Math.max(...lista.map(i => pos[i].y + pos[i].alto));
    const r = svg.getBoundingClientRect();
    vista.z = Math.max(0.15, Math.min(1.4, Math.min((r.width - 40) / (maxX - minX || 1), (r.height - 40) / (maxY - minY || 1))));
    // Al abrir: si todo junto no se puede leer, mejor empezar a tamaño normal desde arriba a la izquierda.
    if (legible && vista.z < 0.6) { vista = { x: 24 - minX, y: 20 - minY, z: 0.9 }; aplicar(); return; }
    vista.x = (r.width - (maxX - minX) * vista.z) / 2 - minX * vista.z;
    vista.y = Math.max(20, (r.height - (maxY - minY) * vista.z) / 2) - minY * vista.z;
    aplicar();
  }

  async function cargar() {
    if (!E.proyecto) { decir('Abre una carpeta para ver su mapa.'); return; }
    info.textContent = 'Analizando…';
    try { datos = await api('/api/editor/mapa', { params: { raiz: E.proyecto } }); }
    catch (e) { info.textContent = ''; decir(e.message, 'error'); return; }
    if (!datos.nodos.length) { capa.replaceChildren(); info.textContent = 'No hay archivos de código que analizar (JS/TS, Python, Rust, Go, PHP o C/C++).'; return; }
    pintar(); requestAnimationFrame(() => encuadrar(null, true));
  }
  async function abrir() { panel.hidden = false; await cargar(); buscar.focus(); }
  function cerrar() { panel.hidden = true; }

  // Rueda: zoom alrededor del puntero. Arrastrar el fondo: mover.
  svg.addEventListener('wheel', e => {
    e.preventDefault();
    const r = svg.getBoundingClientRect(), px = e.clientX - r.left, py = e.clientY - r.top;
    const z = Math.max(0.1, Math.min(3, vista.z * (e.deltaY < 0 ? 1.12 : 1 / 1.12)));
    vista.x = px - (px - vista.x) * (z / vista.z); vista.y = py - (py - vista.y) * (z / vista.z); vista.z = z;
    aplicar();
  }, { passive: false });
  let arrastre = null;
  svg.addEventListener('pointerdown', e => {
    if (e.target.closest('.ed-mapa-nodo')) return;
    arrastre = { x: e.clientX - vista.x, y: e.clientY - vista.y }; svg.setPointerCapture(e.pointerId); svg.classList.add('moviendo');
  });
  svg.addEventListener('pointermove', e => { if (!arrastre) return; vista.x = e.clientX - arrastre.x; vista.y = e.clientY - arrastre.y; aplicar(); });
  svg.addEventListener('pointerup', () => { arrastre = null; svg.classList.remove('moviendo'); });
  svg.addEventListener('click', e => {
    const g = e.target.closest('.ed-mapa-nodo');
    if (!g) { resaltar(null); return; }
    const nodo = datos.nodos[+g.dataset.i], ruta = E.proyecto + '/' + nodo.ruta;
    const sim = e.target.closest('.ed-mapa-sim');
    if (sim) { cerrar(); abrirArchivo(ruta, { linea: +sim.dataset.linea }); return; }
    if (g.classList.contains('elegido') && !buscar.value) { cerrar(); abrirArchivo(ruta); return; } // segundo clic: abrir
    resaltar(+g.dataset.i);
  });
  svg.addEventListener('keydown', e => {
    const g = e.target.closest?.('.ed-mapa-nodo');
    if (g && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); cerrar(); abrirArchivo(E.proyecto + '/' + datos.nodos[+g.dataset.i].ruta); }
  });
  buscar.addEventListener('input', () => {
    const q = buscar.value.trim().toLowerCase();
    if (!q || !datos) { resaltar(null); return; }
    const c = new Set();
    datos.nodos.forEach((n, i) => { if (n.ruta.toLowerCase().includes(q) || n.simbolos.some(x => x.nombre.toLowerCase().includes(q))) c.add(i); });
    resaltar(null, c);
    info.textContent = `${c.size} coincidencia${c.size === 1 ? '' : 's'}`;
  });
  buscar.addEventListener('keydown', e => {
    if (e.key === 'Enter') { e.preventDefault(); const k = tarjetas.findIndex(g => g.classList.contains('elegido')); if (k >= 0) encuadrar([k]); }
  });
  panel.addEventListener('keydown', e => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); if (buscar.value) { buscar.value = ''; resaltar(null); } else cerrar(); } });

  return { abrir, cerrar, visible: () => !panel.hidden };
}
