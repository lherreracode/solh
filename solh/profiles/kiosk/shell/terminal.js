// Terminal: shells reales (PTY en solhd) dibujadas con xterm.js. Varias pestañas; también entra en contenedores Docker. La vista puede dividirse
// en dos paneles o en cuatro (2×2): cada panel muestra una terminal distinta y las pestañas siguen listando todas.
import { api } from './api.js';
import { crearDialogos } from './dialogos.js';
import { h, ico, SOLTAR_RUTAS, citarRuta } from './dom.js';
import { monitorDe } from './monitores.js';
import { proyectoDesdeOsc, carpetaDesdeOsc } from './terminal-edit.js';

let xtermListo = null;
function cargarXterm() {
  xtermListo ??= (async () => {
    if (!document.querySelector('link[data-xterm]')) document.head.append(h('link', { rel: 'stylesheet', href: 'xterm/xterm.css', 'data-xterm': '1' }));
    // Con GPU, xterm dibuja con WebGL (addon-webgl 0.19.0, el de xterm 6.0.0): el texto sale de un atlas en la GPU en lugar de miles de nodos del DOM. Sin GPU (el visor
    // marca <html data-gpu="0">) WebGL sería por software y no se carga.
    const [{ Terminal }, { FitAddon }, webgl] = await Promise.all([import('./xterm/xterm.mjs'), import('./xterm/addon-fit.mjs'), conGpu() && webglSano() ? import('./xterm/addon-webgl.mjs').catch(() => null) : null]);
    return { Terminal, FitAddon, WebglAddon: webgl?.WebglAddon ?? null };
  })();
  return xtermListo;
}
// Identifica esta carga del shell: las terminales que abrió otra carga quedaron sin quien las muestre y se recuperan.
const PAGINA = crypto.randomUUID();
const conGpu = () => document.documentElement.dataset.gpu !== '0';
// ¿WebGL2 da un contexto sano? Con NVIDIA propietario y el renderer DMABuf de WebKitGTK 2.54 el contexto nace perdido (CONTEXT_LOST_WEBGL) y el complemento falla a
// medio crear, dejando lienzos vacíos sobre la terminal: se comprueba antes y, si no sirve, ni se carga.
function webglSano() {
  try {
    const gl = document.createElement('canvas').getContext('webgl2', { antialias: false, depth: false });
    const ok = Boolean(gl && !gl.isContextLost() && gl.createShader(gl.VERTEX_SHADER) && gl.getError() === gl.NO_ERROR);
    gl?.getExtension('WEBGL_lose_context')?.loseContext();
    return ok;
  } catch { return false; }
}
const bin = b64 => Uint8Array.from(atob(b64), c => c.charCodeAt(0));
// Terminales en segundo plano: cada cuánto se pide su salida (ms). Una que no se ve (otra pestaña, panel oculto, ventana minimizada) se consulta
// 4 veces por segundo y su salida se guarda sin procesar hasta que se vuelve a ver; una que se ve en una ventana sin el foco, 10 veces por segundo.
// La que se usa, apenas hay salida (solhd ya la agrupa en ~12 ms). Así varios agentes de IA trabajando a la vez no frenan el escritorio.
const RITMO_OCULTA = 250, RITMO_SIN_FOCO = 100;
// Lo pendiente de una terminal oculta se procesa igual al pasar este tamaño (que la memoria no crezca sin límite).
const MAX_PENDIENTE = 1 << 20;
// Preguntas que un programa le hace a la terminal y que esperan respuesta (atributos DA, posición del cursor DSR, colores OSC 10/11/12…):
// si una llega a una terminal oculta, se procesa enseguida para que el programa no se quede esperando.
const PREGUNTA = /\x1b\[[?>=]?[\d;]*[cn]|\x1b\][0-9]+;\?/;
const latin1 = new TextDecoder('latin1');
// Lector común: todas las terminales abiertas (de la app Terminal y del Editor) se leen con una sola espera larga (`/api/terminal/leer-varias`).
// Chromium abre a lo sumo 6 conexiones con solhd: con una espera por terminal, cinco terminales y las notificaciones las ocupaban todas y el resto
// del escritorio quedaba en cola. Cada terminal manda desde dónde leer y cuánto demorarla (`p.listoEn`, por su ritmo): solhd junta su salida mientras tanto.
const lector = { terminales: new Set(), control: null, andando: false };
/** Suma una terminal (con `p.id`, `p.desde`, `p.listoEn`, `p.vive()` y `p.recibir(r)`) y corta la espera en curso para incluirla. */
function leerTambien(p) {
  lector.terminales.add(p);
  lector.control?.abort();
  if (!lector.andando) leerTodas();
}
/** La terminal se volvió a ver o tomó el foco: se lee sin pausa. Si tenía una pausa en curso, se corta la espera para que no tarde hasta 250 ms. */
function despertar(p) {
  const enPausa = p.listoEn > performance.now();
  p.listoEn = 0;
  if (enPausa && lector.terminales.has(p)) lector.control?.abort();
}
function dejarDeLeer(p) {
  lector.terminales.delete(p);
  if (!lector.terminales.size) lector.control?.abort();
}
async function leerTodas() {
  lector.andando = true;
  try {
    for (;;) {
      for (const p of lector.terminales) if (!p.vive()) lector.terminales.delete(p);
      if (!lector.terminales.size) return;
      const ahora = performance.now();
      const pedidas = [...lector.terminales];
      const ids = pedidas.map(p => `${p.id}:${p.desde}:${Math.max(0, Math.ceil(p.listoEn - ahora))}`).join(',');
      const control = lector.control = new AbortController();
      try {
        const r = await api('/api/terminal/leer-varias', { params: { ids }, signal: control.signal });
        for (const p of pedidas) if (r[p.id] && lector.terminales.has(p)) p.recibir(r[p.id]);
      } catch {
        if (!control.signal.aborted) await new Promise(r => setTimeout(r, 1000));
      }
    }
  } finally { lector.andando = false; lector.control = null; }
}
const TEMA = { background: '#0b121c', foreground: '#dbe6f3', cursor: '#5aa0ff', selectionBackground: '#2b4a78',
  black: '#1b2533', red: '#ff6b6b', green: '#3ecf8e', yellow: '#f0b429', blue: '#5aa0ff', magenta: '#c792ea', cyan: '#56d4dd', white: '#dbe6f3',
  brightBlack: '#5b6b80', brightRed: '#ff8f8f', brightGreen: '#6fe3ad', brightYellow: '#f5ca5e', brightBlue: '#82bcff', brightMagenta: '#dab2f3', brightCyan: '#86e3ea', brightWhite: '#ffffff' };

export async function montar(contenedor, { inicial = true, alVaciar } = {}) {
  const { Terminal, FitAddon, WebglAddon } = await cargarXterm();
  // `vistas`: las terminales que se ven ahora, en el orden de los paneles (a lo sumo `disposicion`: 1, 2 o 4).
  const T = { pestanas: [], activa: null, n: 0, disposicion: 1, vistas: [] };
  const DISPOSICIONES = [[1, 'vista1', 'Una terminal'], [2, 'dividir', 'Dos terminales (lado a lado)'], [4, 'cuadricula', 'Cuatro terminales (2×2)']];
  const tabs = h('div', { class: 'ed-tabs tm-tabs', role: 'tablist', 'aria-label': 'Terminales' });
  const cuerpo = h('div', { class: 'tm-cuerpo' });
  const nueva = h('button', { type: 'button', class: 'fm-btn', title: 'Nueva terminal', 'aria-label': 'Nueva terminal', onclick: () => abrir() }, ico('mas'));
  const botonesDisp = DISPOSICIONES.map(([k, icono, titulo]) => h('button', { type: 'button', class: 'fm-btn tm-disp', title: `${titulo} (Ctrl+Mayús+D alterna)`, 'aria-label': titulo, 'aria-pressed': String(k === 1), onclick: () => disponer(k) }, ico(icono)));
  const raiz = h('div', { class: 'tm' }, h('div', { class: 'tm-barra' }, tabs, h('div', { class: 'tm-disps', role: 'group', 'aria-label': 'Paneles' }, ...botonesDisp), nueva), cuerpo);
  contenedor.replaceChildren(raiz);
  const { modal } = crearDialogos(raiz);

  async function abrirEnlace(evento, url) {
    const monitor = monitorDe({ x: evento.clientX, y: evento.clientY, w: 0, h: 0 });
    const region = monitor && { x: monitor.x, y: monitor.y, w: monitor.ancho, h: monitor.alto };
    const abrir = await modal({
      titulo: 'Abrir enlace', icono: 'enlace', pantalla: true, region,
      cuerpoNodo: h('div', {},
        h('p', { class: 'ed-modal-texto', texto: '¿Querés abrir esta dirección en el navegador?' }),
        h('p', { class: 'ed-modal-texto' }, h('strong', { dir: 'ltr', texto: url }))),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Abrir enlace', valor: true, principal: true }],
      enfocar: caja => caja.querySelector('[data-valor="null"]'),
    });
    if (abrir) document.dispatchEvent(new CustomEvent('solh:abrir-url', { detail: { url } }));
  }
  // Soltar archivos desde Archivos escribe sus rutas en la terminal activa (el Editor lo atiende antes en sus paneles).
  raiz.addEventListener(SOLTAR_RUTAS, e => {
    if (!T.activa?.id) return;
    e.stopPropagation();
    api('/api/terminal/escribir', { metodo: 'POST', params: { id: T.activa.id }, texto: e.detail.rutas.map(citarRuta).join(' ') + ' ' }).catch(() => {});
    T.activa.term.focus();
  });

  function pintarTabs() {
    tabs.replaceChildren(...T.pestanas.map(p => {
      const b = h('div', { class: 'ed-tab' + (p === T.activa ? ' activa' : ''), role: 'tab', 'aria-selected': String(p === T.activa), tabindex: p === T.activa ? '0' : '-1', title: p.titulo },
        ico('terminal'), h('span', { class: 'ed-tab-nombre', texto: p.titulo + (p.fin ? ' (terminó)' : '') }),
        h('button', { type: 'button', class: 'ed-tab-x', 'aria-label': `Cerrar ${p.titulo}`, tabindex: '-1', onclick: e => { e.stopPropagation(); cerrar(p); } }, ico('cerrar')));
      b.addEventListener('click', () => activar(p));
      b.addEventListener('auxclick', e => { if (e.button === 1) { e.preventDefault(); cerrar(p); } });
      return b;
    }));
    tabs.querySelector('.activa')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }
  /** Muestra en pantalla las terminales de `T.vistas` (cada una en su panel) y esconde las demás. */
  function pintarVistas() {
    cuerpo.className = 'tm-cuerpo' + (T.disposicion > 1 ? ` tm-n${T.disposicion}` : '');
    for (const x of T.pestanas) {
      const i = T.vistas.indexOf(x);
      x.nodo.hidden = i < 0;
      x.nodo.style.order = String(Math.max(i, 0));
      x.nodo.classList.toggle('activa', x === T.activa && T.disposicion > 1);
    }
    botonesDisp.forEach((b, i) => b.setAttribute('aria-pressed', String(DISPOSICIONES[i][0] === T.disposicion)));
    pintarTabs();
  }
  function activar(p) {
    // una terminal que no se ve ocupa el panel de la activa (o el primero libre)
    if (p && !T.vistas.includes(p)) {
      const i = T.vistas.indexOf(T.activa);
      if (T.vistas.length < T.disposicion) T.vistas.push(p); else T.vistas[i >= 0 ? i : 0] = p;
    }
    T.activa = p;
    pintarVistas();
    if (p) requestAnimationFrame(() => { for (const x of T.vistas) ajustar(x); if (!p.cerrada) p.term.focus(); });
  }
  /** Cambia a 1, 2 o 4 paneles: conserva las terminales que se ven, completa con las que estaban escondidas y, si faltan, abre nuevas. */
  async function disponer(k) {
    if (k === T.disposicion || !DISPOSICIONES.some(d => d[0] === k)) return;
    T.disposicion = k;
    // la activa siempre se queda, y después las que ya se veían
    T.vistas = [...(T.activa ? [T.activa] : []), ...T.vistas.filter(x => x !== T.activa)].slice(0, k);
    for (const x of T.pestanas) { if (T.vistas.length >= k) break; if (!T.vistas.includes(x)) T.vistas.push(x); }
    pintarVistas();
    while (T.vistas.length < k) { const antes = T.pestanas.length; await abrir(); if (T.pestanas.length === antes) break; }
    pintarVistas();
    requestAnimationFrame(() => { for (const x of T.vistas) ajustar(x); T.activa?.term.focus(); });
  }
  function ajustar(p) {
    if (p.nodo.hidden || !p.nodo.getClientRects().length) return;
    try { p.fit.fit(); } catch { return; }
    const { rows, cols } = p.term;
    if (p.id && (rows !== p.filas || cols !== p.cols)) { p.filas = rows; p.cols = cols; api('/api/terminal/tamano', { metodo: 'POST', params: { id: p.id, filas: String(rows), cols: String(cols) } }).catch(() => {}); }
  }

  let desmontada = false;
  const cierres = new Set();
  // ¿Se ve cada terminal? (pestaña elegida, panel abierto, ventana no minimizada y en pantalla). Al volver a verse, se procesa lo pendiente y se lee ya.
  const visibilidad = new IntersectionObserver(entradas => {
    for (const en of entradas) {
      const p = T.pestanas.find(x => x.nodo === en.target);
      if (!p) continue;
      p.visible = en.isIntersecting;
      if (p.visible) { volcar(p); despertar(p); }
    }
  });
  const seVe = p => p.visible && document.visibilityState === 'visible';
  // La ventana del shell que contiene la terminal (Terminal, Editor…) tiene el foco; fuera de una ventana (paneles sueltos) cuenta como en foco.
  const enFoco = () => { const v = raiz.closest('.app'); return !v || v.classList.contains('ventana-en-foco'); };
  const ritmo = p => !seVe(p) ? RITMO_OCULTA : !enFoco() ? RITMO_SIN_FOCO : 0;
  /** Escribe la salida en xterm si la terminal se ve; si no, la guarda para cuando se vea (salvo preguntas que esperan respuesta, o si se juntó mucho). */
  function entregar(p, datos) {
    if (seVe(p)) { volcar(p); p.term.write(datos); return; }
    p.pendiente.push(datos); p.tamPendiente += datos.length;
    if (p.tamPendiente > MAX_PENDIENTE || PREGUNTA.test(latin1.decode(datos))) volcar(p);
  }
  function volcar(p) {
    if (!p.pendiente?.length || p.cerrada) return;
    const todo = new Uint8Array(p.tamPendiente);
    let i = 0;
    for (const d of p.pendiente) { todo.set(d, i); i += d.length; }
    p.pendiente = []; p.tamPendiente = 0;
    p.term.write(todo);
  }
  const despertarTodas = () => { for (const p of T.pestanas) { if (seVe(p)) volcar(p); despertar(p); } };
  // Al tomar el foco la ventana, o al volver a verse el escritorio, las terminales en espera leen enseguida.
  raiz.addEventListener('focusin', despertarTodas);
  document.addEventListener('visibilitychange', despertarTodas);
  async function abrir(op = '') {
    if (desmontada) return;
    if (typeof op === 'string') op = { contenedor: op };
    const vieja = op.recuperada;
    const contenedorDocker = vieja ? (vieja.contenedor ? vieja.id : '') : op.contenedor ?? '';
    const p = { titulo: vieja?.titulo || op.titulo || (contenedorDocker ? `docker · ${contenedorDocker.slice(0, 12)}` : `Terminal ${++T.n}`), fin: false, id: null, filas: 0, cols: 0,
      visible: true, pendiente: [], tamPendiente: 0, desde: 0, listoEn: 0,
      // Mientras se redibuja lo ya escrito no se contestan sus preguntas ni se repiten sus pedidos de abrir carpetas.
      reponiendo: vieja?.escrito > 0 };
    p.interior = h('div', { class: 'tm-int' });
    const etiquetaCerrar = `Cerrar ${p.titulo}`;
    const cerrarPanel = h('button', { type: 'button', class: 'ed-tab-x tm-cerrar-panel',
      title: etiquetaCerrar, 'aria-label': etiquetaCerrar, onclick: () => cerrar(p) }, ico('cerrar'));
    p.nodo = h('div', { class: 'tm-term' }, cerrarPanel, p.interior);
    p.nodo.addEventListener('focusin', () => { if (T.activa !== p && !p.cerrada) { T.activa = p; pintarVistas(); } });
    p.term = new Terminal({ fontFamily: 'ui-monospace, "DejaVu Sans Mono", monospace', fontSize: 14, cursorBlink: conGpu(), scrollback: 5000, theme: TEMA,
      linkHandler: { activate: abrirEnlace }, allowProposedApi: !contenedorDocker || Boolean(op.instalar && op.alTerminarInstalacion) });
    if (!contenedorDocker) {
      p.term.parser.registerOscHandler(778, dato => {
        const ruta = proyectoDesdeOsc(dato);
        if (!ruta) return false;
        if (p.reponiendo) return true;
        document.dispatchEvent(new CustomEvent('solh:abrir-editor', { detail: { ruta, proyecto: true } }));
        return true;
      });
      p.term.parser.registerOscHandler(779, dato => {
        const ruta = carpetaDesdeOsc(dato);
        if (!ruta) return false;
        if (p.reponiendo) return true;
        document.dispatchEvent(new CustomEvent('solh:ubicar-archivos', { detail: ruta }));
        return true;
      });
    }
    if (op.instalar && op.alTerminarInstalacion) {
      // xterm reconstruye la secuencia OSC aunque llegue en varias lecturas de la terminal.
      const aviso = p.term.parser.registerOscHandler(777, dato => {
        if (dato !== 'solh-instalacion-fin') return false;
        aviso.dispose();
        op.alTerminarInstalacion();
        return true;
      });
    }
    p.fit = new FitAddon(); p.term.loadAddon(p.fit);
    cuerpo.append(p.nodo); p.term.open(p.interior);
    visibilidad.observe(p.nodo);
    // WebGL tras `open` (necesita el elemento). Si aun así falla o el contexto se pierde después (reinicio del driver), queda el dibujo por DOM de siempre.
    if (WebglAddon) {
      try {
        const gl = new WebglAddon();
        gl.onContextLoss(() => gl.dispose());
        p.term.loadAddon(gl);
      } catch { /* sin WebGL: DOM */ }
    }
    T.pestanas.push(p); activar(p);
    await new Promise(r => requestAnimationFrame(r));
    if (p.cerrada) return p;
    try { p.fit.fit(); } catch { /* aún sin tamaño */ }
    p.filas = p.term.rows; p.cols = p.term.cols;
    const herramienta = op.usarHerramienta ? { usar_herramienta: op.usarHerramienta, dir: op.dir ?? '' } : {};
    // Con las filas en cero, `ajustar` le avisa el tamaño de ahora a una terminal recuperada.
    if (vieja) p.filas = 0;
    p.apertura = vieja ? Promise.resolve(vieja) : api('/api/terminal/abrir', { metodo: 'POST', params: { pagina: PAGINA, titulo: p.titulo, filas: String(p.filas), cols: String(p.cols), ...herramienta, ...(contenedorDocker ? { contenedor: contenedorDocker } : {}), ...(op.agente ? { agente: op.agente, dir: op.dir ?? '', ...(op.instalar ? { instalar: '1' } : {}) } : op.dir ? { dir: op.dir } : {}) } });
    try { p.id = (await p.apertura).id; }
    catch (e) { if (p.cerrada) return p; p.term.write(`\x1b[31m${e.message}\x1b[0m\r\n`); p.fin = true; pintarTabs(); return p; }
    if (p.cerrada) return p;
    // Teclas: se envían juntas por orden para no mezclar el tecleo rápido.
    let cola = Promise.resolve();
    p.term.onData(d => { if (p.reponiendo) return; cola = cola.then(() => !p.cerrada && api('/api/terminal/escribir', { metodo: 'POST', params: { id: p.id }, texto: d })).catch(() => {}); });
    p.vive = () => !p.cerrada && raiz.isConnected;
    p.recibir = r => {
      if (p.cerrada) return;
      if (r.no_existe) { cerrar(p); return; }
      if (p.reponiendo) p.term.write(bin(r.datos), () => { p.reponiendo = false; });
      else if (r.datos) entregar(p, bin(r.datos));
      p.desde = r.total;
      if (r.fin) { volcar(p); cerrar(p); return; }
      // En segundo plano se pide menos seguido: la salida se junta en solhd mientras tanto.
      p.listoEn = performance.now() + (r.datos ? ritmo(p) : 0);
    };
    leerTambien(p);
    ajustar(p);
    return p;
  }
  function cerrar(p) {
    if (p.cerrada) return;
    p.cerrada = true;
    dejarDeLeer(p);
    visibilidad.unobserve(p.nodo); p.pendiente = [];
    if (p.apertura) {
      // Si el servidor aún está abriendo el PTY, esperamos su ID para cerrarlo.
      const fin = p.apertura.then(({ id }) => api('/api/terminal/cerrar', { metodo: 'POST', params: { id } }))
        .catch(() => {}).finally(() => cierres.delete(fin));
      cierres.add(fin);
    }
    p.term.dispose(); p.nodo.remove();
    const i = T.pestanas.indexOf(p); T.pestanas.splice(i, 1);
    const eraActiva = T.activa === p;
    T.vistas = T.vistas.filter(x => x !== p);
    if (!T.pestanas.length) { T.vistas = []; T.activa = null; T.disposicion = 1; pintarVistas(); alVaciar?.(); return; }
    // un panel que quedó libre se llena con una terminal escondida; si no la hay, la disposición baja a la mayor que se pueda llenar (sin paneles vacíos)
    for (const x of T.pestanas) { if (T.vistas.length >= T.disposicion) break; if (!T.vistas.includes(x)) T.vistas.push(x); }
    const cabe = [4, 2, 1].find(k => k <= T.vistas.length) ?? 1;
    if (T.disposicion > cabe) { T.disposicion = cabe; T.vistas = T.vistas.slice(0, cabe); }
    activar(eraActiva ? (T.vistas[Math.min(Math.max(i - 1, 0), T.vistas.length - 1)] ?? T.pestanas[0]) : T.activa);
  }
  // Menú propio del botón derecho. El de WebKitGTK (que aparece porque xterm usa un campo editable oculto) es un menú nativo de GTK que
  // toma el teclado mientras está abierto: el gestor de ventanas no recibe sus atajos (Ctrl+F11, Ctrl+F12, Impr Pant, Alt+Tab). Este es HTML y no toma nada.
  let menuAbierto = null;
  function cerrarMenu(enfocar = false) {
    if (!menuAbierto) return;
    menuAbierto.remove(); menuAbierto = null;
    if (enfocar && T.activa && !T.activa.cerrada) T.activa.term.focus();
  }
  function menuTerminal(p, x, y) {
    cerrarMenu();
    const term = p.term, seleccion = term.getSelection(), viva = !!p.id && !p.cerrada && !p.fin;
    const avisar = texto => term.write(`\r\n\x1b[33m${texto}\x1b[0m\r\n`);
    const items = [
      ['Copiar', async () => { try { await navigator.clipboard.writeText(seleccion); } catch { avisar('No se pudo copiar al portapapeles.'); } }, '', !seleccion],
      ['Pegar', async () => { try { const t = await navigator.clipboard.readText(); if (t) term.paste(t); } catch { avisar('No se pudo leer el portapapeles.'); } }, '', !viva],
      ['Seleccionar todo', () => term.selectAll(), '', false],
      ['Limpiar pantalla', () => term.clear(), '', false],
    ];
    const m = h('div', { class: 'menu tm-menu', role: 'menu', 'aria-label': 'Terminal' }, items.map(([texto, accion, atajo, deshabilitado]) =>
      h('button', { type: 'button', role: 'menuitem', disabled: deshabilitado, onclick: () => { cerrarMenu(true); accion(); } }, h('span', { texto }), atajo ? h('kbd', { texto: atajo }) : null)));
    raiz.append(m); menuAbierto = m;
    const r = raiz.getBoundingClientRect();
    m.style.left = Math.max(4, Math.min(x - r.left, r.width - m.offsetWidth - 4)) + 'px';
    m.style.top = Math.max(4, Math.min(y - r.top, r.height - m.offsetHeight - 4)) + 'px';
    m.querySelector('button:not(:disabled)')?.focus();
    m.addEventListener('keydown', e => {
      const bs = [...m.querySelectorAll('button:not(:disabled)')], i = bs.indexOf(document.activeElement);
      if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); e.stopPropagation(); cerrarMenu(true); }
      else if (e.key === 'ArrowDown') { e.preventDefault(); bs[(i + 1) % bs.length]?.focus(); }
      else if (e.key === 'ArrowUp') { e.preventDefault(); bs[(i - 1 + bs.length) % bs.length]?.focus(); }
    });
  }
  cuerpo.addEventListener('contextmenu', e => {
    const nodo = e.target.closest('.tm-term');
    const p = nodo && T.pestanas.find(x => x.nodo === nodo);
    e.preventDefault(); // nunca el menú nativo de WebKitGTK
    if (!p || e.target.closest('.tm-cerrar-panel')) return;
    if (T.activa !== p) activar(p);
    menuTerminal(p, e.clientX, e.clientY);
  });
  const fueraDelMenu = e => { if (menuAbierto && !menuAbierto.contains(e.target)) cerrarMenu(); };
  const escuchas = new AbortController();
  document.addEventListener('pointerdown', fueraDelMenu, { capture: true, signal: escuchas.signal });
  window.addEventListener('blur', () => cerrarMenu(), { signal: escuchas.signal });
  const observador = new ResizeObserver(() => { cerrarMenu(); for (const x of T.vistas) ajustar(x); });
  observador.observe(cuerpo);
  raiz.addEventListener('keydown', e => {
    if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 't') { e.preventDefault(); abrir(); }
    else if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 'w' && T.activa) { e.preventDefault(); cerrar(T.activa); }
    else if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 'd') { e.preventDefault(); disponer(T.disposicion === 1 ? 2 : T.disposicion === 2 ? 4 : 1); }
  });
  /** Vuelve a mostrar las terminales que quedaron en marcha; si no hay ninguna, abre una. */
  async function recuperarOAbrir() {
    const viejas = await api('/api/terminal/recuperar', { metodo: 'POST', params: { pagina: PAGINA } }).then(r => r.terminales, () => []);
    for (const v of viejas) {
      T.n = Math.max(T.n, Number(/^Terminal (\d+)$/.exec(v.titulo)?.[1] ?? 0));
      await abrir({ recuperada: v });
    }
    if (!viejas.length) await abrir();
  }
  if (inicial) await recuperarOAbrir();
  return {
    dimensionar(nodo) {
      const { width, height } = nodo.getBoundingClientRect();
      nodo.style.width = width * 0.6 + 'px';
      nodo.style.height = height * 0.6 + 'px';
    },
    cerrar() { desmontada = true; cerrarMenu(); escuchas.abort(); observador.disconnect(); visibilidad.disconnect(); document.removeEventListener('visibilitychange', despertarTodas); for (const p of [...T.pestanas]) cerrar(p); return Promise.all(cierres); }, mostrar() { if (inicial && !T.activa) abrir(); else T.activa?.term.focus(); }, abrirContenedor: nombre => abrir(nombre), abrir, escribir: texto => { if (T.activa?.id) api('/api/terminal/escribir', { metodo: 'POST', params: { id: T.activa.id }, texto }).catch(() => {}); T.activa?.term.focus(); }, hayActiva: () => !!T.activa, cerrarTodas: () => { for (const p of [...T.pestanas]) cerrar(p); }, raiz,
  };
}
