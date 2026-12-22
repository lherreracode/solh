// SOLH · shell: ventanas de aplicaciones, menú y arranque de los módulos (el dock está en dock.js y el menú en menu-apps.js).
import { $, h, ico, cambiarIco, almacen } from './dom.js';
import { iniciarTooltips } from './tooltips.js';
import { iniciarCentroControl } from './centro-control.js';
import { iniciarPanel } from './panel.js';
import { iniciarEnergia } from './energia.js';
import { iniciarCapturas } from './capturas.js';
import { iniciarBloqueo } from './bloqueo.js';
import { iniciarNotificaciones } from './notificaciones.js';
import { iniciarPortapapeles } from './portapapeles.js';
import { iniciarAlternador } from './alternador.js';
import { iniciarDockNativas } from './dock-nativas.js';
import { api } from './api.js';
import { crearDialogos } from './dialogos.js';
import { iniciarDialogoArchivos } from './dialogo-archivos.js';
import { iniciarDialogoImprimir } from './dialogo-imprimir.js';
import { iniciarDialogoSalir } from './dialogo-salir.js';
import { iniciarDialogoClave } from './dialogo-clave.js';
import { montarIconos } from './iconos.js';
import { iniciarPedidos } from './pedidos.js';
import { iniciarMonitores, areaPrincipal, areaDe, monitorDe, monitores, alCambiar } from './monitores.js';
import { crearCargadorHojas } from './cargar-hojas.js';
import { descubrirApps } from './descubrir-apps.js';
import { crearGeometriaVentanas, BORDES } from './ventanas-geometria.js';
import { crearDock } from './dock.js';
import { crearMenuApps } from './menu-apps.js';


iniciarTooltips();

if (new URLSearchParams(location.search).get('dev') === '1') {
  window.addEventListener('keydown', e => {
    if (e.key !== 'F5' && !(e.ctrlKey && e.key.toLowerCase() === 'r')) return;
    e.preventDefault();
    location.reload();
  });
}

// `listo` indica que la aplicación existe; el resto del dock aún no hace nada.
// `multiple`: «Abrir» (clic derecho en el menú o el dock) abre otra ventana si ya hay una. El Editor, que es un complemento, también.
const MOSAICOS = [
  { id: 'archivos', multiple: true, nombre: 'Archivos', icono: 'files', tono: 'archivos', listo: true, cargar: () => import('./archivos.js') },
  // El Navegador pide que se cierre la ventana cuando cierra su última pestaña, como la Terminal.
  { id: 'navegador', multiple: true, nombre: 'Navegador', icono: 'browser', tono: 'web', listo: true, cargar: () => import('./navegador.js'), opciones: v => ({ alVaciar: v.cerrar }) },
  { id: 'calendario', multiple: true, nombre: 'Calendario', icono: 'calendario', tono: 'correo', listo: true, cargar: () => import('./calendario.js') },
  // `opciones`: lo que la app recibe al montarse (por omisión, su id). La Terminal pide que se cierre la ventana cuando cierra su última pestaña.
  { id: 'terminal', multiple: true, nombre: 'Terminal', icono: 'terminal', tono: 'terminal', listo: true, cargar: () => import('./terminal.js'), opciones: v => ({ alVaciar: v.cerrar }) },
  { id: 'reproductor', nombre: 'Reproductor', icono: 'reproductor', tono: 'reproductor', listo: true, cargar: () => import('./reproductor.js') },
  { id: 'calculadora', multiple: true, nombre: 'Calculadora', icono: 'calculadora', tono: 'calculadora', listo: true, cargar: () => import('./calculadora.js') },
  { id: 'procesos', multiple: true, nombre: 'Procesos', icono: 'procesos', tono: 'procesos', listo: true, cargar: () => import('./procesos.js') },
  // `aviso`: el mosaico lleva el punto de «hay actualizaciones».
  { id: 'tienda', nombre: 'Tienda', icono: 'tienda', tono: 'tienda', listo: true, aviso: true, cargar: () => import('./tienda.js'), opciones: () => ({ sincronizarComplementos }) },
];

// Complementos: aplicaciones que se instalan aparte desde la Tienda (paquetes .deb del repositorio de SOLH). Cada una deja un manifiesto que solhd
// valida y expone en /api/apps; aquí se suman al menú y se carga su módulo y su CSS la primera vez que se abre. Sin servicio o sin red, simplemente no hay.
const { cargarHojas } = crearCargadorHojas();
// Las tres consultas independientes van juntas (descubrir-apps.js); los mosaicos se arman después, en orden fijo, para no cambiar el menú.
const { complementos: COMPLEMENTOS, appsLinux: APPS_LINUX, vivo: VIVO } = await descubrirApps(api);
const mosaicoDeComplemento = c => ({
  id: c.id, nombre: c.nombre, icono: c.icono, tono: c.id, listo: true, complemento: true, atiende: c.atiende ?? {}, precarga: c.precarga ?? null,
  estilo: c.color ? `--a:${c.color[0]};--b:${c.color[1]}` : null,
  cargar: async () => { await cargarHojas(c.css); return import('./' + c.modulo); },
});
for (const c of COMPLEMENTOS) {
  if (MOSAICOS.some(m => m.id === c.id)) continue;
  MOSAICOS.push(mosaicoDeComplemento(c));
}
// Aplicaciones de Linux instaladas fuera de la Tienda (las que dejan un `.desktop`, como Cisco AnyConnect): solhd las lista y las abre, y labwc maneja sus
// ventanas como las de cualquier programa nativo. Van al menú y se pueden fijar en el dock; su id lleva el prefijo `linux:` para no chocar con las de SOLH.
const mosaicoLinux = a => {
  const lanzar = () => api('/api/apps-linux/abrir', { metodo: 'POST', params: { id: a.id } });
  const app = {
    id: 'linux:' + a.id, nombre: a.nombre, imagen: a.imagen ?? null, icono: 'cuadricula', tono: 'linux', listo: true, linux: true,
    estilo: a.imagen ? 'background:none;box-shadow:none' : null,
    abrir: () => lanzar().catch(e => avisarFallo(app, e, lanzar)),
  };
  return app;
};
for (const a of APPS_LINUX) MOSAICOS.push(mosaicoLinux(a));
// Instalar SOLH: solo existe en el USB en vivo (solhd lo dice por la marca /etc/solh/usb). Aparece en el menú y como icono en el escritorio.
const INSTALADOR = { id: 'instalador', nombre: 'Instalar SOLH', icono: 'instalar', tono: 'instalador', listo: true, estilo: '--a:#3ddc97;--b:#17895c', cargar: () => import('./instalador.js') };
if (VIVO) MOSAICOS.push(INSTALADOR);
document.documentElement.dataset.vivo = VIVO ? '1' : '0';
// Para que el resto del shell (p. ej. Archivos) sepa qué hay instalado.
document.documentElement.dataset.complementos = COMPLEMENTOS.map(c => c.id).join(' ');

// Los juegos son complementos (solh-juego-corre, solh-juego-mundo y solh-juego-piloto): sus ids sirven para que la búsqueda del menú los encuentre al escribir «juegos».
const JUEGOS = ['runner', 'world', 'piloto'];
// Ajustes no tiene mosaico en el dock: se abre con su botón del panel, que es también adonde vuelve el foco al cerrarla (`abridor`).
const APP_AJUSTES = { id: 'ajustes', nombre: 'Ajustes', listo: true, cargar: () => import('./ajustes.js'), abridor: () => $('#btn-ajustes') };
// Visor de PDF: lo abre Archivos al abrir un PDF; no tiene mosaico.
const APP_PDF = { id: 'pdf', nombre: 'Visor de PDF', icono: 'pdf', tono: 'archivos', listo: true, cargar: () => import('./visor-pdf.js') };
const APP_IMAGEN = { id: 'imagen', nombre: 'Visor de imágenes', icono: 'imagen', tono: 'archivos', listo: true, cargar: () => import('./archivos-visor.js') };
const SIN_MOSAICO = new Map([APP_AJUSTES, APP_PDF, APP_IMAGEN].map(app => [app.id, app]));

const dock = $('#dock');
const zona = $('#apps');
// Mover, redimensionar, maximizar y colocar las ventanas (ventanas-geometria.js); aquí solo se decide cuáles existen y cuál tiene el foco.
const geometria = crearGeometriaVentanas({ zona, monitores, monitorDe, areaDe, areaPrincipal });
// Varios monitores: dónde está cada uno (el fondo se dibuja en todos; los menús solo en la principal). Con uno solo no cambia nada.
await iniciarMonitores();
const ventanas = new Map(); // id de ventana → { app, nodo, api }
let siguienteVentana = 0;
// La ventana de la app que está a la vista o, si no hay, la minimizada: así el dock y el menú la restauran en vez de abrir otra.
const ventanaVisible = appId => visibles.findLast(id => ventanas.get(id)?.app.id === appId)
  ?? [...ventanas.keys()].findLast(id => ventanas.get(id).app.id === appId);
let activa = null;
let visibles = [];

const porId = new Map(MOSAICOS.map(m => [m.id, m]));
const buscarApp = id => porId.get(id) ?? SIN_MOSAICO.get(id) ?? null;
// El dock (dock.js) no sabe de ventanas: aquí se le dice cuáles están abiertas y qué hacer al pulsar un mosaico.
const dockApps = crearDock({
  nodo: dock, porId, h, ico, almacen, menuContextual,
  estaAbierta: id => ventanaVisible(id) !== undefined,
  pulsar: m => alternarDock(m),
  abrir: m => abrirDesdeDock(m),
  alCambiarVacio: () => {
    if (!monitores().length) return;
    for (const { nodo } of ventanas.values()) {
      if (nodo.classList.contains('maximizada')) geometria.ajustarMaximizada(nodo);
    }
  },
  alFijar: () => marcarPendientes(pendientesTienda),
});

// Menú contextual del lanzador. Dentro del menú de SOLH va como hijo suyo para que pulsarlo no lo cierre.
function menuContextual(x, y, opciones, padre, { arriba = false } = {}) {
  document.querySelectorAll('.menu-ctx').forEach(n => n.remove());
  const cierre = new AbortController();
  const cerrar = () => { cierre.abort(); menu.remove(); };
  const menu = h('div', { class: 'menu menu-ctx', role: 'menu', popover: 'manual' },
    opciones.map(([texto, accion]) => h('button', { type: 'button', role: 'menuitem', texto, onclick: () => { cerrar(); accion(); } })));
  padre.append(menu);
  menu.showPopover();
  menu.style.left = Math.max(5, Math.min(x, window.innerWidth - menu.offsetWidth - 5)) + 'px';
  // `arriba`: el menú crece hacia arriba desde `y` (el dock está al borde inferior y hacia abajo se solaparía o saldría de la pantalla).
  const alto = menu.offsetHeight;
  const top = arriba || y + alto + 5 > window.innerHeight ? y - alto - (arriba ? 8 : 0) : y;
  menu.style.top = Math.max(5, Math.min(top, window.innerHeight - alto - 5)) + 'px';
  menu.firstElementChild.focus();
  const { signal } = cierre;
  document.addEventListener('pointerdown', e => { if (!menu.contains(e.target)) cerrar(); }, { capture: true, signal });
  document.addEventListener('keydown', e => {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); cerrar(); }
    else if (menu.contains(e.target) && ['ArrowDown', 'ArrowUp'].includes(e.key)) {
      e.preventDefault();
      const botones = [...menu.children];
      const paso = e.key === 'ArrowDown' ? 1 : -1;
      botones[(botones.indexOf(e.target) + paso + botones.length) % botones.length].focus();
    }
  }, { capture: true, signal });
  window.addEventListener('blur', cerrar, { signal });
}

// Clic derecho sobre el escritorio (el fondo, no una ventana, el dock ni el panel): atajos a la Terminal, Ajustes y Procesos.
const ATAJOS_ESCRITORIO = [['Abrir la terminal', 'terminal'], ['Ajustes', 'ajustes'], ['Procesos', 'procesos']];
document.addEventListener('contextmenu', e => {
  // El fondo recibe el clic en `.escritorio`, en la cuadrícula vacía o en la capa de cada monitor.
  const fondo = e.target === document.body || e.target === document.documentElement || e.target === zona
    || e.target.matches?.('.escritorio, .iconos, .fondo-monitor');
  if (!fondo) return;
  e.preventDefault();
  menuContextual(e.clientX, e.clientY, ATAJOS_ESCRITORIO.map(([texto, id]) => [texto, () => {
    const app = buscarApp(id);
    if (app) alternar(app);
  }]), document.body);
});

dockApps.iniciar();

// Punto de aviso en la Tienda cuando hay actualizaciones. solhd las busca solo (de todo Debian y del repositorio de SOLH) al iniciar y cada 6 horas;
// el shell solo pregunta cuántas hay: un punto en el icono (dock y menú), sin ventanas ni notificaciones. Instalar sigue siendo cosa del usuario.
let pendientesTienda = 0;
function marcarPendientes(n, reinicio = false) {
  pendientesTienda = n;
  // El punto también avisa cuando solo falta reiniciar la sesión para estrenar un núcleo ya actualizado.
  document.documentElement.dataset.tiendaPendientes = String(n || (reinicio ? 1 : 0));
  const texto = reinicio ? 'Tienda · reinicia la sesión para terminar de actualizar' : n ? `Tienda · ${n} ${n === 1 ? 'actualización pendiente' : 'actualizaciones pendientes'}` : 'Tienda';
  const boton = dockApps.boton(MOSAICOS.find(m => m.aviso)?.id); // el mosaico que lleva el punto de aviso
  if (boton) { boton.dataset.tooltip = texto; boton.setAttribute('aria-label', texto); }
}
async function consultarPendientes() {
  try { const r = await api('/api/tienda/pendientes'); marcarPendientes(Number(r.pendientes) || 0, Boolean(r.reinicio)); } catch { /* sin servicio: se conserva lo que había */ }
}
setTimeout(consultarPendientes, 4000);
setInterval(consultarPendientes, 10 * 60 * 1000);
// La Tienda avisa apenas cambia lo pendiente (al buscar, instalar o actualizar), sin esperar a la próxima consulta.
document.addEventListener('solh:tienda-pendientes', e => marcarPendientes(Number(e.detail?.n) || 0, Boolean(e.detail?.reinicio)));

function mostrar() {
  const activas = new Set(visibles);
  for (const [id, ventana] of ventanas) {
    ventana.nodo.classList.toggle('activa', activas.has(id));
    ventana.nodo.classList.toggle('ventana-en-foco', id === activa);
  }
  visibles.forEach((id, i) => { ventanas.get(id).nodo.style.zIndex = String(i + 1); });
  dockApps.marcarAbiertas();
  // Cascada: las que todavía no tienen una posición fija (no re-encasilla al clicar).
  visibles.forEach((id, i) => geometria.colocarEnCascada(ventanas.get(id), i));
  if (activa && !activas.has(activa)) activa = visibles.at(-1) ?? null;
  const ventana = ventanas.get(activa);
  if (!ventana) return;
  const dialogo = [...ventana.nodo.querySelectorAll('[aria-modal="true"]')].filter(d => d.getClientRects().length).at(-1);
  if (dialogo) {
    if (!dialogo.contains(document.activeElement)) {
      const destino = dialogo.querySelector('button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled)');
      if (!destino) dialogo.tabIndex = -1;
      (destino ?? dialogo).focus();
    }
  } else {
    ventana.api?.mostrar?.();
  }
}

// Todas las ventanas son independientes: abrir no cierra nada; esta función pone la ventana adelante (pulsar en ella).
function frente(id) {
  const i = visibles.indexOf(id);
  if (i < 0) return;
  if (activa === id && ventanas.get(id).nodo.contains(document.activeElement)) return;
  visibles.splice(i, 1);
  visibles.push(id);
  activa = id;
  mostrar();
}

// Minimizar solo la saca de la vista: sigue abierta (a diferencia de cerrar, que no deja nada en marcha).
function minimizarVentana(id) {
  const v = ventanas.get(id);
  if (!v || !visibles.includes(id)) return;
  visibles = visibles.filter(c => c !== id);
  if (activa === id) activa = visibles.at(-1) ?? null;
  mostrar();
  if (!activa) (v.app.abridor?.() ?? dockApps.boton(v.app.id))?.focus();
}

function abrir(id) {
  if (visibles.includes(id)) { frente(id); return; }
  visibles.push(id);
  activa = id;
  mostrar();
}

const cerrandoVentanas = new Map();

// Al cerrar la última ventana de un complemento no queda nada en segundo plano: se cortan sus conexiones abiertas y se apaga su servicio.
// Hojas y Documentos comparten el motor de oficina. Un trabajo en curso (formatear un disco, enviar un correo) termina antes de apagarse.
const SERVICIO_COMPARTIDO = { hojas: 'oficina', documentos: 'oficina' };
const DESCONEXION = { vpn: '/api/vpn/desconectar', winbox: '/api/winbox/disconnect' };
async function apagarServicio(app) {
  if (!app.complemento) return;
  const servicio = SERVICIO_COMPARTIDO[app.id] ?? app.id;
  if ([...ventanas.values()].some(v => (SERVICIO_COMPARTIDO[v.app.id] ?? v.app.id) === servicio)) return;
  // Sin sesión abierta la desconexión responde error: se apaga igual.
  if (DESCONEXION[app.id]) await api(DESCONEXION[app.id], { metodo: 'POST' }).catch(() => {});
  // Un complemento sin servicio responde 404: no hay nada que apagar.
  await api(`/api/${servicio}/apagar`, { metodo: 'POST' }).catch(() => {});
}

// Contrato de cierre de las aplicaciones: `montar(contenedor, opciones, senal)` recibe una AbortSignal que se dispara al cerrar la ventana.
// Lo que la app ate a ella (addEventListener(…, { signal }), bucles que miran `senal.aborted`, fetch con `signal`) se libera solo.
// Además, si la app devuelve `cerrar()`, se llama: ahí suelta lo que la señal no alcanza (procesos del servidor, observadores, temporizadores).
// Sin `cerrar()`, se usa `ocultar()`. Cerrar debe dejar libre todo lo que la app tomó.
function cerrarVentana(id) {
  const v = ventanas.get(id);
  if (!v) return;
  ventanas.delete(id);
  visibles = visibles.filter(c => c !== id);
  if (activa === id) activa = visibles.at(-1) ?? null;
  v.nodo.remove();
  mostrar();
  v.vida.abort();
  const cerrar = () => v.api?.cerrar ? v.api.cerrar() : v.api?.ocultar?.();
  const fin = (v.api ? Promise.resolve().then(cerrar) : v.lista.then(cerrar))
    .catch(error => console.error('No se pudo cerrar la aplicación:', id, error))
    .then(() => apagarServicio(v.app))
    .finally(() => cerrandoVentanas.delete(id));
  cerrandoVentanas.set(id, fin);
}

// Si una aplicación no se puede abrir (su servicio no respondió, falló al cargar su código…), se dice por qué y se ofrece reintentar,
// en vez de que la ventana simplemente no aparezca.
const dialogosShell = crearDialogos(document.body, () => dockApps.boton(ventanas.get(activa)?.app.id));
// File pickers that pages ask for (`<input type="file">`, «Save as…»): the shell's own picker instead of CEF's GTK dialog.
iniciarDialogoArchivos({ modal: dialogosShell.modal });
// El diálogo de impresión sale en el monitor de la ventana que está imprimiendo (la que tiene el foco), no siempre en el principal.
iniciarDialogoImprimir({
  modal: dialogosShell.modal,
  region: () => {
    const nodo = ventanas.get(activa)?.nodo;
    if (!nodo || !monitores().length) return undefined;
    const r = nodo.getBoundingClientRect();
    const m = monitorDe({ x: r.left, y: r.top, w: r.width, h: r.height });
    return m ? { x: m.x, y: m.y, w: m.ancho, h: m.alto } : undefined;
  },
});
iniciarDialogoSalir({ modal: dialogosShell.modal });
iniciarDialogoClave({ modal: dialogosShell.modal });
const fallando = new Set();
async function avisarFallo(app, error, reintentar) {
  console.error('No se pudo abrir la aplicación:', app.id, error);
  if (fallando.has(app.id)) return; // un solo aviso por aplicación a la vez
  fallando.add(app.id);
  const detalle = error?.message && !/dynamically imported module|importing a module script failed/i.test(error.message)
    ? error.message : 'No se pudo cargar su código.';
  try {
    const r = await dialogosShell.modal({ titulo: `No se pudo abrir ${app.nombre}`, icono: 'diagnostico', pantalla: true,
      cuerpoNodo: h('p', { class: 'ed-modal-texto', texto: `${detalle} Puedes volver a intentarlo; si sigue fallando, reinicia la sesión.` }),
      botones: [{ texto: 'Cerrar', valor: null }, { texto: 'Reintentar', valor: 'otra', principal: true }] });
    if (r === 'otra') { fallando.delete(app.id); await dockApps.conCarga(dockApps.boton(app.id), reintentar).catch(() => {}); }
  } finally { fallando.delete(app.id); }
}

async function montarVentana(app, id = app.id) {
  const secundaria = id !== app.id;
  const cierre = cerrandoVentanas.get(id);
  if (cierre) await cierre;
  let entrada = ventanas.get(id);
  if (!entrada) {
    if (app.id === 'editor') almacen.guardar('usada.editor', '1');
    entrada = crearVentana(app, id);
    entrada.vida = new AbortController();
    zona.append(entrada.nodo);
    ventanas.set(id, entrada);
    entrada.lista = app.cargar().then(async modulo => {
      const propias = app.opciones?.({ cerrar: () => { if (ventanas.get(id) === entrada) cerrarVentana(id); } });
      const opciones = secundaria ? { ...propias, secundaria: true } : propias ?? app.id;
      entrada.api = await modulo.montar(entrada.contenido, opciones, entrada.vida.signal);
      return entrada;
    }).catch(error => {
      entrada.vida.abort();
      entrada.nodo.remove();
      if (ventanas.get(id) === entrada) ventanas.delete(id);
      avisarFallo(app, error, () => secundaria ? abrirDesdeDock(app) : alternar(app));
      throw error;
    });
  }
  return entrada.lista;
}

function crearVentana(app, id) {
  const contenido = h('div', { class: 'ventana-contenido' });
  const maximizar = h('button', {
    class: 'ventana-control', type: 'button', 'aria-label': 'Maximizar', title: 'Maximizar',
    onclick: () => fijarMaximizada(!nodo.classList.contains('maximizada')),
  }, ico('maximizar'));
  function fijarMaximizada(maximizada) {
    if (!geometria.maximizar(nodo, maximizada)) return;
    const nombre = maximizada ? 'Restaurar tamaño' : 'Maximizar';
    maximizar.title = nombre;
    maximizar.setAttribute('aria-label', nombre);
    cambiarIco(maximizar.firstElementChild, maximizada ? 'restaurar' : 'maximizar');
    if (!maximizada) mostrar();
  }
  const minimizar = h('button', {
    class: 'ventana-control', type: 'button', 'aria-label': 'Minimizar', title: 'Minimizar',
    onclick: () => minimizarVentana(id),
  }, ico('minimizar'));
  const cerrar = h('button', {
    class: 'ventana-control ventana-cerrar', type: 'button', 'aria-label': 'Cerrar', title: 'Cerrar',
    onclick: () => solicitarCierre(id),
  }, ico('cerrar'));
  const barra = h('header', { class: 'ventana-barra' },
    h('span', { class: 'ventana-titulo', texto: app.nombre }),
    h('div', { class: 'ventana-controles' }, minimizar, maximizar, cerrar));
  const nodo = h('section', {
    class: 'app', id: 'app-' + id, 'data-app': app.id, 'aria-label': app.nombre,
    onfocusin: () => { if (activa !== id) frente(id); },
  }, barra, contenido);
  nodo.addEventListener('pointerdown', () => { if (activa !== id) frente(id); }, true);
  nodo.addEventListener('pointerdown', evento => geometria.iniciarArrastre(nodo, evento));
  // Doble clic en la barra de título: maximizar o restaurar (como en cualquier ventana).
  barra.addEventListener('dblclick', evento => { if (!evento.target.closest('button')) fijarMaximizada(!nodo.classList.contains('maximizada')); });
  for (const borde of BORDES) {
    const asa = h('div', { class: `ventana-borde ventana-borde-${borde}`, 'aria-hidden': 'true' });
    asa.addEventListener('pointerdown', evento => geometria.iniciarRedimension(nodo, borde, evento));
    nodo.append(asa);
  }
  return { app, nodo, contenido, api: null, fijarMaximizada };
}

async function alternar(m) {
  if (!m.listo) return;
  const abierta = ventanaVisible(m.id);
  if (abierta !== undefined) { abrir(abierta); return; }
  const entrada = await montarVentana(m);
  if (ventanas.get(m.id) === entrada) abrir(m.id);
}

async function solicitarCierre(id) {
  const v = ventanas.get(id);
  if (!v || v.confirmandoCierre) return;
  v.confirmandoCierre = true;
  try {
    if (v.api?.confirmarCierre && !(await v.api.confirmarCierre())) return;
    if (ventanas.get(id) !== v) return;
    cerrarVentana(id);
    if (!activa) (v.app.abridor?.() ?? dockApps.boton(v.app.id))?.focus();
  } finally {
    v.confirmandoCierre = false;
  }
}

function alternarDock(app) {
  const id = ventanaVisible(app.id);
  return id === undefined ? alternar(app) : abrir(id);
}

async function abrirDesdeDock(app) {
  if (!(app.multiple || app.id === 'editor') || ventanaVisible(app.id) === undefined) return alternar(app);
  const id = `${app.id}:${++siguienteVentana}`;
  const entrada = await montarVentana(app, id);
  if (ventanas.get(id) === entrada) abrir(id);
}

const alListo = iniciarPanel();
iniciarEnergia();
iniciarCapturas();
iniciarBloqueo();
try { iniciarNotificaciones(); } catch (e) { console.error('Notificaciones no disponibles:', e); } // un fallo aquí no debe impedir que arranque el shell
try { iniciarPortapapeles(); } catch (e) { console.error('Portapapeles no disponible:', e); }
iniciarCentroControl();
// Alt+Tab: selector con las ventanas de SOLH (de la más reciente a la más vieja: `visibles` está ordenada de abajo hacia arriba) y las nativas que da solhd.
iniciarDockNativas({ dock, api, h, ico, apps: APPS_LINUX, alCambiar: dockApps.ajustar });
iniciarAlternador({
  // Las minimizadas van al final, para poder recuperar con Alt+Tab también las segundas ventanas.
  internas: () => [...[...visibles].reverse(), ...[...ventanas.keys()].filter(id => !visibles.includes(id))].filter(id => ventanas.has(id)).map(id => {
    const m = ventanas.get(id).app;
    return { id, titulo: m?.nombre ?? id, nodo: ventanas.get(id).nodo, icono: m?.icono ?? 'settings', tono: m?.tono, estilo: m?.estilo };
  }),
  enfocar: id => { if (ventanas.has(id)) abrir(id); },
  area: areaPrincipal,
});
// Pedidos de otras partes del shell (abrir una app, reproducir, ubicar un archivo…): quién los atiende está en pedidos.js.
const pedidos = iniciarPedidos({
  buscar: buscarApp, activa: () => ventanas.get(activa)?.app.id, boton: dockApps.boton, conCarga: dockApps.conCarga,
  lanzar: m => (m.abrir ? m.abrir() : alternar(m)), montar: m => montarVentana(m, ventanaVisible(m.id)), complementos: () => MOSAICOS.filter(m => m.complemento),
});
// Iconos de escritorio: hoy solo «Instalar SOLH», y solo en el USB en vivo. Un clic abre la aplicación.
if (VIVO) montarIconos([INSTALADOR], id => document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id } })));
// Programas de la Tienda: cuando se instala o se quita uno, la lista de aplicaciones se vuelve a leer y el menú de SOLH lo muestra (o lo quita) al instante,
// sin recargar. Los que estaban en el dock por omisión (p. ej. el Editor) se fijan solos la primera vez que aparecen.
async function sincronizarComplementos() {
  const lista = await api('/api/apps').then(r => r.apps ?? []).catch(() => null);
  if (!lista) return;
  const ids = new Set(lista.map(c => c.id));
  for (const c of lista) {
    if (porId.has(c.id)) continue;
    const m = mosaicoDeComplemento(c);
    MOSAICOS.push(m); porId.set(c.id, m); dockApps.agregar(c.id);
  }
  for (const m of [...MOSAICOS]) {
    if (!m.complemento || ids.has(m.id)) continue;
    for (const [id, v] of ventanas) if (v.app.id === m.id) cerrarVentana(id);
    dockApps.quitar(m.id);
    MOSAICOS.splice(MOSAICOS.indexOf(m), 1); porId.delete(m.id);
  }
  document.documentElement.dataset.complementos = lista.map(c => c.id).join(' ');
  pedidos.escuchar();
  menuApps.repintar();
}
// Apps de Linux: se vuelven a leer cada vez que se abre el menú, así una que se instala o se quita por fuera (dpkg, un instalador .sh) aparece o se va sin
// reiniciar la sesión.
async function sincronizarAppsLinux() {
  const lista = await api('/api/apps-linux').then(r => r.apps ?? []).catch(() => null);
  if (!lista) return;
  const ids = new Set(lista.map(a => 'linux:' + a.id));
  let cambio = false;
  for (const a of lista) {
    if (porId.has('linux:' + a.id)) continue;
    const m = mosaicoLinux(a);
    MOSAICOS.push(m); porId.set(m.id, m); dockApps.agregar(m.id);
    cambio = true;
  }
  for (const m of [...MOSAICOS]) {
    if (!m.linux || ids.has(m.id)) continue;
    dockApps.quitar(m.id);
    MOSAICOS.splice(MOSAICOS.indexOf(m), 1); porId.delete(m.id);
    cambio = true;
  }
  if (cambio) menuApps.repintar();
}
// Si cambia la disposición de los monitores, las ventanas fuera de la vista vuelven a la principal y las maximizadas se ajustan al monitor en que están.
alCambiar(() => geometria.reubicar([...ventanas.values()].map(v => v.nodo)));
const splash = $('#splash');
// Tras pintar el fondo del shell, la sesión puede retirar la ventana de transición (el splash).
const fondoArranque = new Image();
fondoArranque.src = new URL('splash.webp', location.href).href;
let avisoArranque = false;
const notificarArranque = () => {
  if (avisoArranque) return;
  avisoArranque = true;
  return api('/api/arranque/listo', { metodo: 'POST' }).catch(() => {});
};
Promise.race([fondoArranque.decode().catch(() => {}), new Promise(r => setTimeout(r, 1800))])
  .then(() => {
    setTimeout(notificarArranque, 1000);
    requestAnimationFrame(() => requestAnimationFrame(notificarArranque));
  });
const quitarSplash = () => { splash.classList.add('oculto'); setTimeout(() => splash.remove(), 400); };
Promise.race([alListo, new Promise(r => setTimeout(r, 2500))]).then(quitarSplash);
// Con el escritorio ya a la vista se precarga el código de los complementos que lo piden y se despierta su servicio, sin abrir nada
// (`"precarga"` en su manifiesto: el servicio arranca con la primera petición). El Editor es el más pesado: solo se precarga si ya se usó;
// los demás se precargan siempre (Docker lo necesita para vigilar los puertos expuestos).
setTimeout(() => {
  for (const app of MOSAICOS.filter(m => m.complemento && m.precarga && (m.id !== 'editor' || almacen.leer('usada.editor', '') === '1'))) {
    Promise.all([app.cargar(), api(app.precarga)]).catch(() => { /* se reintenta al abrirla */ });
  }
}, 4000);
// El menú de SOLH (menu-apps.js).
const menuApps = crearMenuApps({
  nodo: $('#menu-solh'), h, ico, almacen, dock: dockApps, buscarApp, menuContextual, juegos: JUEGOS,
  fijable: id => porId.has(id), extras: [APP_AJUSTES.id],
  abrir: app => alternar(app),
  abrirNueva: app => abrirDesdeDock(app),
  alAbrirMenu: () => sincronizarAppsLinux(),
});

// Esc cierra (se registra al final para respetar lo que ya atendieron el panel y la energía) la aplicación a la vista solo si el foco no está dentro de un campo o un menú
document.addEventListener('keydown', e => {
  if (e.key !== 'Escape' || !activa || e.defaultPrevented || document.querySelector(':popover-open')) return;
  if (e.target.closest?.('.xterm, input, [role="menu"], [role="dialog"], [role="alertdialog"]')) return;
  if (!$('#velo').hidden || !$('#detalle').hidden || !$('#menu-energia').hidden || !$('#menu-capturas').hidden || $('#centro-notif')?.hidden === false || $('#centro-porta')?.hidden === false) return;
  solicitarCierre(activa);
});

// Alt+F4 sobre el escritorio: labwc no lo cierra, avisa (`solh-visor --cerrar-ventana`) y se cierra la ventana activa, como con su X.
window.addEventListener('solh:cerrar-ventana', () => { if (activa) solicitarCierre(activa); });

document.addEventListener('keydown', e => {
  if (e.repeat || e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
  // Solo la tecla de calculadora del teclado (XF86Calculator, que el navegador entrega como LaunchApplication2 / LaunchApp2).
  // F4 no: es una tecla común en las aplicaciones (p. ej. «editar» en mc) y abría la Calculadora en cualquier lugar.
  const esCalculadora = ['LaunchApplication2', 'LaunchCalculator'].includes(e.key) || e.code === 'LaunchApp2';
  if (!esCalculadora) return;
  e.preventDefault();
  document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'calculadora' } }));
});

