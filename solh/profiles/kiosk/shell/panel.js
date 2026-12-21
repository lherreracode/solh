// Widget del sistema y panel superior de clima y fecha, con su detalle desplegable.
import { api } from './api.js';
import { $, h, ico, bytes, tasa, tasaRed, hace, horaHs } from './dom.js';
import * as clima from './clima.js';
import { crearAgendaPanel } from './agenda-panel.js';
import { abrirUnidad } from './panel-unidades.js';

const INTERVALO = 2000;
const INTERVALO_BATERIA = 6000; // a batería el panel consulta menos veces: cada despertar de la CPU cuesta energía
let aBateria = false;
const el = { metricas: $('#metricas'), estado: $('#sin-datos'),
  agenda: $('#btn-agenda'), clima: $('#btn-clima'), reloj: $('#reloj'), bateria: $('#btn-bateria'), detalle: $('#detalle') };
const fecha = new Intl.DateTimeFormat('es', { weekday: 'short', day: 'numeric', month: 'short' });
const hora = new Intl.DateTimeFormat('es', { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' });
const horaSeg = new Intl.DateTimeFormat('es', { hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23' });
const fechaLarga = new Intl.DateTimeFormat('es', { dateStyle: 'full' });

let muestra = null;
let errorSistema = null;
let historialCpu = [];
let pestana = null; // pestaña abierta del detalle, o null si está cerrado
let abridor = null;
let agenda = null;

// ---------------- Datos del sistema ----------------
const nucleosDe = m => m.cpu_por_nucleo_fisico ?? [];
const cpuLogicasDe = m => m.cpu_por_nucleo ?? [];
const formatoPorcentaje = (uso, espacio = ' ') => uso == null ? '…' : `${Math.round(uso)}${espacio}%`;
const decimalCpu = new Intl.NumberFormat('es', { maximumFractionDigits: 1 });
const formatoNucleo = (uso, espacio = ' ') => uso == null ? '…' : `${decimalCpu.format(uso)}${espacio}%`;
const nivelUso = uso => uso > 90 ? 'critico' : uso >= 70 ? 'alto' : '';
const nivelTemperatura = celsius => celsius >= 90 ? 'critico' : celsius >= 80 ? 'alto' : '';
const nivelEspacio = disco => {
  if (!disco || disco.total <= 0) return '';
  const libre = disco.libre / disco.total;
  return libre < 0.1 ? 'critico' : libre < 0.2 ? 'alto' : '';
};
const tituloCpu = m => [
  `CPU total: ${formatoPorcentaje(m.cpu)}`,
  m.temperatura ? `${m.temperatura.celsius} °C (${m.temperatura.origen})` : null,
  ...nucleosDe(m).map(({ uso }, i) => `Núcleo físico ${i + 1}: ${formatoNucleo(uso)}`),
].filter(Boolean).join(' · ');
const DEFINICION = [
  { id: 'red', nombre: 'Red', icono: 'net', titulo: m => `Red (${m.red.interfaz}): ↓ ${tasaRed(m.red.rx_por_s)} · ↑ ${tasaRed(m.red.tx_por_s)}`, existe: m => !!m.red },
  { id: 'cpu', nombre: 'Procesador', icono: 'cpu', titulo: tituloCpu, existe: () => true },
  { id: 'mem', nombre: 'Memoria', icono: 'memory', titulo: m => `Memoria: ${bytes(m.memoria.usada)} de ${bytes(m.memoria.total)} (${Math.round(m.memoria.usada / m.memoria.total * 100)} %)`, existe: m => !!m.memoria },
  // Una métrica por placa (hasta 3: integrada + dedicada + otra), cada una con su marca, uso y memoria de vídeo.
  ...[0, 1, 2].map(i => ({ id: `gpu${i}`, nombre: 'Gráficos', icono: 'gpu', titulo: m => tituloGpu(gpusDe(m)[i]), existe: m => gpusDe(m).length > i })),
  { id: 'disco', nombre: 'Disco del sistema', icono: 'disk',
    existe: m => !!raiz(m) || !!m.disco_io },
];
// GPU: una entrada por placa con datos (AMD: uso y memoria de vídeo; Intel: frecuencia; NVIDIA propietario: uso y memoria por NVML). Sin datos no hay nada que mostrar
// (por ejemplo, la GPU virtual de QEMU). `gpus` trae todas; un solhd anterior solo mandaba `gpu`.
const gpusDe = m => (Array.isArray(m.gpus) ? m.gpus : m.gpu ? [m.gpu] : []);
const MARCA = { amdgpu: 'AMD', nvidia: 'NVIDIA', i915: 'Intel' };
const conUso = g => g.origen === 'amdgpu' || g.origen === 'nvidia';
const tituloGpu = g => (conUso(g)
  ? `GPU (${g.nombre ?? MARCA[g.origen]}): ${g.uso != null ? `uso ${Math.round(g.uso)} %` : 'uso no disponible'}${g.vram_total ? ` · memoria de vídeo ${bytes(g.vram_usada ?? 0)} de ${bytes(g.vram_total)}` : ''}`
  : `GPU (Intel): ${g.mhz} MHz${g.mhz_max ? ` de ${g.mhz_max} MHz` : ''} (frecuencia; el kernel no da el uso)`);
function raiz(m) {
  return m.discos.find(d => d.montaje === '/') ?? m.discos.find(d => !d.usb);
}
const discosUsb = new Map();
// Discos con actividad que no respaldan ningún montaje (un USB que se lee sin montar, un disco de datos), por nombre del bloque (`sdc`).
const discosSueltos = new Map();
const nodos = new Map();

// El widget se actualiza cada 2 s y casi todo sigue igual. Escribir un texto o un atributo idéntico igual obliga a WebKit a recalcular estilos, maquetar y repintar (por software
// en una PC sin GPU o en QEMU), y además dispara los observadores de mutaciones: se escribe solo lo que cambió.
const ponerTexto = (nodo, v) => { if (nodo.textContent !== v) nodo.textContent = v; };
const ponerAtributo = (nodo, k, v) => { if (nodo.getAttribute(k) !== v) nodo.setAttribute(k, v); };
const ponerOculto = (nodo, v) => { if (nodo.hidden !== v) nodo.hidden = v; };

function crearMetrica(d) {
  const icono = ico(d.icono);
  icono.setAttribute('aria-hidden', 'true');
  const etiqueta = h('span', { class: 'metrica-etiqueta', texto: d.nombre });
  const valor = h('span', { class: 'metrica-valor' });
  const relleno = h('i');
  const barra = h('span', { class: 'metrica-barra', 'aria-hidden': 'true', hidden: true }, relleno);
  const detalle = h('span', { class: 'metrica-detalle' });
  // Las unidades abren Archivos; las demás filas, el detalle del sistema.
  const esUnidad = d.id.startsWith('disco');
  const boton = h('button', { type: 'button', class: 'metrica', 'data-id': d.id, hidden: true,
    ...(!esUnidad && { 'aria-haspopup': 'dialog', 'aria-controls': 'detalle', 'aria-expanded': 'false' }),
    onclick: () => (esUnidad ? abrirUnidad(nodo) : alternarDetalle('sistema', boton)) },
    icono, etiqueta, valor, barra, detalle);
  const nodo = { boton, d, etiqueta, valor, barra, relleno, detalle };
  return nodo;
}

function construirMetricas() {
  for (const d of DEFINICION) {
    const nodo = crearMetrica(d);
    nodos.set(d.id, nodo);
    el.metricas.append(nodo.boton);
  }
}

function quitarNodo(nodo) {
  if (abridor === nodo.boton) {
    abridor = nodos.get('cpu').boton;
    ponerAtributo(abridor, 'aria-expanded', 'true');
  }
  if (document.activeElement === nodo.boton) nodos.get('cpu').boton.focus();
  nodo.boton.remove();
}

// Todo disco sin montar se ve siempre, sea USB o interno (un disco de datos sin montar también tiene su fila).
function actualizarDiscosSueltos(discos) {
  const visibles = new Map(discos.map(d => [d.nombre, d]));
  for (const [nombre, nodo] of discosSueltos) {
    if (!visibles.has(nombre)) { quitarNodo(nodo); discosSueltos.delete(nombre); }
  }
  for (const [nombre, disco] of visibles) {
    let nodo = discosSueltos.get(nombre);
    if (!nodo) {
      nodo = crearMetrica({ id: 'disco-suelto', nombre: `${disco.usb ? 'USB' : 'Disco'} · ${nombre}`, icono: 'disk', existe: () => true });
      el.metricas.append(nodo.boton);
      discosSueltos.set(nombre, nodo);
    }
    nodo.suelto = disco;
  }
}

function actualizarDiscosUsb(discos) {
  const montados = new Map(discos.filter(d => d.usb && d.montaje !== '/').map(d => [d.montaje, d]));
  for (const [montaje, nodo] of discosUsb) {
    if (!montados.has(montaje)) {
      quitarNodo(nodo);
      discosUsb.delete(montaje);
    }
  }
  for (const [montaje, disco] of montados) {
    let nodo = discosUsb.get(montaje);
    if (!nodo) {
      const unidad = montaje.split('/').filter(Boolean).at(-1) ?? montaje;
      nodo = crearMetrica({ id: 'disco-usb', nombre: `USB · ${unidad}`, icono: 'disk', existe: () => true });
      el.metricas.append(nodo.boton);
      discosUsb.set(montaje, nodo);
    }
    nodo.disco = disco;
  }
}

const espacioDisco = disco => `${bytes(disco.libre)} libres · ${bytes(disco.total - disco.libre)} usados · ${bytes(disco.total)} total`;

function tituloDiscoSuelto(suelto) {
  const actividad = suelto.disco_io?.actividad_porcentaje;
  return unir(`${suelto.usb ? 'Disco USB' : 'Disco'} ${suelto.nombre}`, actividad == null ? 'Actividad no disponible' : `Actividad: ${formatoPorcentaje(actividad)}`, 'Sin montar');
}

function tituloDisco(disco, io) {
  const nombre = disco?.usb && disco.montaje !== '/' ? `Disco USB ${disco.montaje}` : 'Disco del sistema';
  const actividad = io?.actividad_porcentaje;
  return unir(nombre, actividad == null ? 'Actividad no disponible' : `Actividad: ${formatoPorcentaje(actividad)}`, disco && espacioDisco(disco));
}

const proporcion = (parte, total) => (total > 0 ? Math.min(100, Math.max(0, parte / total * 100)) : null);
const unir = (...partes) => partes.filter(Boolean).join(' · ');

// What one widget row shows: its value (and its level), the bar fill (0-100, or null for no bar) and a short detail line.
function datosFila(n, m) {
  const id = n.d.id;
  if (id === 'cpu') {
    const celsius = m.temperatura?.celsius;
    const nucleos = nucleosDe(m).length;
    return { valor: formatoPorcentaje(m.cpu), nivel: nivelUso(m.cpu), uso: m.cpu,
      detalle: unir(celsius == null ? null : `${Math.round(celsius)} °C`, nucleos ? `${nucleos} núcleos` : null), nivelDetalle: nivelTemperatura(celsius) };
  }
  if (id === 'mem') {
    const uso = proporcion(m.memoria.usada, m.memoria.total);
    return { valor: formatoPorcentaje(uso), nivel: nivelUso(uso), uso, detalle: `${bytes(m.memoria.usada)} de ${bytes(m.memoria.total, 0)}` };
  }
  if (id.startsWith('gpu')) {
    const g = gpusDe(m)[Number(id.slice(3))];
    const nombre = `GPU · ${MARCA[g.origen] ?? g.nombre ?? 'Gráficos'}`;
    if (!conUso(g)) return { nombre, valor: `${g.mhz} MHz`, uso: g.mhz_max ? proporcion(g.mhz, g.mhz_max) : null, detalle: 'Frecuencia' };
    return { nombre, valor: g.uso == null ? '–' : formatoPorcentaje(g.uso), nivel: nivelUso(g.uso), uso: g.uso,
      detalle: g.vram_total ? `Vídeo ${bytes(g.vram_usada ?? 0)} de ${bytes(g.vram_total, 0)}` : '',
      nivelDetalle: nivelUso(proporcion(g.vram_usada ?? 0, g.vram_total)) };
  }
  if (id === 'red') return { valor: `↓ ${tasaRed(m.red.rx_por_s)}  ↑ ${tasaRed(m.red.tx_por_s)}`, uso: null };
  if (n.suelto) {
    const uso = n.suelto.disco_io?.actividad_porcentaje;
    return { valor: formatoPorcentaje(uso), nivel: uso >= 90 ? 'critico' : nivelUso(uso), uso, detalle: 'Sin montar' };
  }
  // La barra mide actividad; la línea inferior muestra la capacidad del volumen. Cada volumen muestra la de su propio disco; si no se sabe
  // cuál es (por ejemplo, un sistema de archivos virtual), el volumen del sistema usa la del disco más ocupado, como antes.
  const disco = n.disco ?? raiz(m);
  const io = disco?.disco_io ?? (disco?.usb ? null : m.disco_io);
  const uso = io?.actividad_porcentaje;
  return { valor: formatoPorcentaje(uso), nivel: uso >= 90 ? 'critico' : nivelUso(uso), uso, detalle: disco ? espacioDisco(disco) : 'Actividad',
    nivelDetalle: nivelEspacio(disco) };
}

function pintarFila(n, m) {
  const f = datosFila(n, m);
  ponerTexto(n.etiqueta, f.nombre ?? n.d.nombre);
  ponerTexto(n.valor, f.valor);
  ponerAtributo(n.valor, 'data-nivel', f.nivel ?? '');
  ponerTexto(n.detalle, f.detalle ?? '');
  ponerAtributo(n.detalle, 'data-nivel', f.nivelDetalle ?? '');
  ponerOculto(n.barra, f.uso == null);
  ponerAtributo(n.barra, 'data-nivel', f.nivel ?? '');
  if (f.uso != null) ponerAtributo(n.relleno, 'style', `width: ${Math.round(f.uso * 10) / 10}%`);
}

function pintarBateria(bateria) {
  ponerOculto(el.bateria, !bateria);
  if (!bateria) return;
  const porcentaje = formatoPorcentaje(bateria.porcentaje);
  const titulo = `Batería: ${porcentaje}${bateria.cargando ? ' · cargando' : ''}`;
  ponerTexto($('span', el.bateria), porcentaje);
  ponerAtributo($('use', el.bateria), 'href', bateria.cargando ? '#i-bat-carga' : '#i-bat');
  ponerAtributo(el.bateria, 'title', titulo);
  ponerAtributo(el.bateria, 'aria-label', titulo);
}

function pintarMetricas() {
  pintarBateria(muestra?.bateria);
  if (!muestra) {
    for (const { boton } of [...nodos.values(), ...discosUsb.values(), ...discosSueltos.values()]) ponerOculto(boton, true);
    ponerOculto(el.estado, false);
    ponerTexto(el.estado, errorSistema ? 'Sin datos del sistema' : 'Midiendo…');
    ponerAtributo(el.estado, 'title', errorSistema ?? '');
    return;
  }
  ponerOculto(el.estado, true);
  actualizarDiscosUsb(muestra.discos);
  actualizarDiscosSueltos(muestra.discos_sin_montar ?? []);
  const metricas = [...nodos.values(), ...discosUsb.values(), ...discosSueltos.values()];
  // Una fila nueva se agrega al final: sin esto, el orden dependería de cuándo apareció cada disco. Solo se reordena si cambió.
  const botones = metricas.map(n => n.boton);
  const actuales = [...el.metricas.children].filter(c => botones.includes(c));
  if (botones.some((b, i) => actuales[i] !== b)) el.metricas.append(...botones);
  for (const n of metricas) {
    const { boton, d } = n;
    const ok = d.existe(muestra);
    ponerOculto(boton, !ok);
    if (!ok) continue;
    pintarFila(n, muestra);
    let titulo;
    if (n.suelto) titulo = tituloDiscoSuelto(n.suelto);
    else if (n.disco || d.id === 'disco') {
      const disco = n.disco ?? raiz(muestra);
      titulo = tituloDisco(disco, disco?.disco_io ?? (disco?.usb ? null : muestra.disco_io));
    }
    titulo ??= d.titulo(muestra);
    ponerAtributo(boton, 'title', titulo);
    ponerAtributo(boton, 'aria-label', titulo);
  }
}

let temporizador = null;
let resolverPrimera;
const primeraConsulta = new Promise(r => { resolverPrimera = r; });
async function consultar() {
  temporizador = null;
  if (document.visibilityState === 'visible') {
    try {
      muestra = await api('/api/sistema');
      errorSistema = null;
      const ahorro = !!muestra.bateria?.descargando;
      if (ahorro !== aBateria) {
        aBateria = ahorro;
        document.documentElement.dataset.ahorro = ahorro ? '1' : '0'; // shell.css apaga los desenfoques con data-ahorro="1"
      }
      if (muestra.cpu != null) { historialCpu.push(muestra.cpu); if (historialCpu.length > 40) historialCpu.shift(); }
    } catch (e) {
      muestra = null;
      errorSistema = e.message;
    }
    pintarMetricas();
    if (pestana === 'sistema') pintarPestana();
    resolverPrimera();
  }
  temporizador = setTimeout(consultar, aBateria ? INTERVALO_BATERIA : INTERVALO);
}

// ---------------- Reloj y chip del clima ----------------
function pintarReloj() {
  const ahora = new Date();
  if (document.visibilityState === 'visible') agenda?.actualizar();
  el.reloj.replaceChildren(h('span', { class: 'fecha-corta', texto: fecha.format(ahora).replace(/\./g, '').replace(',', '') }), h('span', { texto: horaHs(ahora) }));
  el.reloj.setAttribute('aria-label', `${fechaLarga.format(ahora)}, ${horaHs(ahora)}`);
  setTimeout(pintarReloj, 60000 - (ahora.getSeconds() * 1000 + ahora.getMilliseconds()) + 50);
}

const grados = v => `${Math.round(v)}°`;
function pintarChipClima() {
  const c = clima.estado();
  el.clima.replaceChildren();
  // Sin una ciudad elegida no se muestra nada del clima en el panel; se elige en la pestaña Clima del detalle de la hora.
  el.clima.hidden = !c.lugar;
  if (!c.lugar) return;
  if (!c.datos) {
    el.clima.append(ico(clima.iconoColor('w-nube')), h('span', { texto: c.cargando ? '…' : '—' }));
    el.clima.title = c.error ?? `Clima de ${c.lugar.nombre}`;
    el.clima.setAttribute('aria-label', el.clima.title);
    return;
  }
  const d = clima.describir(c.datos.codigo, c.datos.esDia);
  el.clima.append(ico(clima.iconoColor(d.icono)), h('span', { texto: grados(c.datos.temperatura) }));
  const titulo = `${c.lugar.nombre}: ${d.texto}, ${grados(c.datos.temperatura)}${c.error ? ` (dato de ${hace(Date.now() - c.ts)}: ${c.error})` : ''}`;
  el.clima.title = titulo;
  el.clima.setAttribute('aria-label', titulo);
}

// ---------------- Detalle desplegable ----------------
const PESTANAS = [['fecha', 'Fecha y hora'], ['sistema', 'Sistema'], ['clima', 'Clima'], ['agenda', 'Agenda']];
let cuerpoPestana = null;
let reloSegundos = null;

function dibujarDetalle() {
  const lista = h('div', { class: 'pestanas', role: 'tablist', 'aria-label': 'Secciones' },
    PESTANAS.map(([id, texto]) => h('button', { type: 'button', role: 'tab', id: 'tab-' + id, 'aria-selected': String(id === pestana), tabindex: id === pestana ? '0' : '-1', 'data-id': id, texto })));
  cuerpoPestana = h('div', { role: 'tabpanel', 'aria-labelledby': 'tab-' + pestana });
  el.detalle.replaceChildren(lista, cuerpoPestana);
  lista.addEventListener('click', e => { const b = e.target.closest('[data-id]'); if (b) cambiarPestana(b.dataset.id, true); });
  lista.addEventListener('keydown', e => {
    const ids = PESTANAS.map(p => p[0]);
    const i = ids.indexOf(pestana);
    const destino = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: ids.length - 1 }[e.key];
    if (destino === undefined) return;
    e.preventDefault();
    cambiarPestana(ids[(destino + ids.length) % ids.length], true);
  });
  pintarPestana();
}
function cambiarPestana(id, enfocar) {
  pestana = id;
  dibujarDetalle();
  if (enfocar) $('#tab-' + id, el.detalle).focus();
  if (id === 'agenda') agenda.actualizar();
}

const fila = (etiqueta, ...contenido) => h('div', { class: 'fila-dato' }, h('span', { texto: etiqueta }), h('span', {}, ...contenido));
const barra = pct => { const i = h('i'); i.style.width = Math.max(0, Math.min(100, pct)) + '%'; return h('div', { class: 'barra', 'aria-hidden': 'true' }, i); };

function pintarPestana() {
  if (!cuerpoPestana) return;
  clearInterval(reloSegundos);
  if (pestana === 'fecha') pintarFecha();
  else if (pestana === 'sistema') pintarSistema();
  else if (pestana === 'agenda') agenda.pintar(cuerpoPestana);
  else pintarClima();
}

function pintarFecha() {
  const minutos = h('span');
  const segundos = h('span', { class: 'det-segundos' });
  const reloj = h('p', { class: 'det-hora' }, minutos, segundos, h('span', { class: 'det-hs', texto: ' hs' }));
  const dia = h('p', { class: 'det-fecha' });
  const tick = () => {
    const ahora = new Date();
    const [hh, mm, ss] = horaSeg.format(ahora).split(':');
    minutos.textContent = `${hh}:${mm}`;
    segundos.textContent = ':' + ss;
    dia.textContent = fechaLarga.format(ahora);
  };
  tick();
  reloSegundos = setInterval(tick, 1000);
  const zona = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const ciudad = zona.split('/').pop().replaceAll('_', ' ');
  cuerpoPestana.replaceChildren(
    h('div', { class: 'det-reloj' }, reloj, dia),
    h('div', { class: 'det-reloj-pie' },
      h('div', { class: 'det-zona', title: zona }, h('small', { texto: 'Zona horaria' }), h('span', { texto: ciudad })),
      h('button', {
        type: 'button', class: 'boton-chico det-ajustes',
        onclick: () => { cerrarDetalle(false); document.dispatchEvent(new CustomEvent('solh:abrir', { detail: 'ajustes' })); },
      }, ico('settings'), 'Ajustes de hora')));
}

function lineaCpu(valores, ancho, alto) {
  if (valores.length < 2) return '';
  return valores.map((v, i) => `${(i / (valores.length - 1) * ancho).toFixed(1)},${(alto - Math.min(100, Math.max(0, v)) / 100 * alto).toFixed(1)}`).join(' ');
}

function pintarSistema() {
  if (!muestra) {
    cuerpoPestana.replaceChildren(h('p', { class: 'aviso-texto', texto: errorSistema ?? 'Midiendo…' }));
    return;
  }
  const m = muestra;
  const filas = [];
  const fisicos = nucleosDe(m).length;
  const cpusLogicas = cpuLogicasDe(m);
  const logicas = cpusLogicas.length;
  const equipo = [m.equipo || 'sin nombre',
    fisicos ? `${fisicos} ${fisicos === 1 ? 'núcleo físico' : 'núcleos físicos'}` : null,
    logicas ? `${logicas} ${logicas === 1 ? 'CPU lógica' : 'CPU lógicas'}` : null];
  filas.push(fila('Equipo', equipo.filter(Boolean).join(' · ')));
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 200 30'); svg.setAttribute('width', '100%'); svg.setAttribute('height', '30'); svg.setAttribute('aria-hidden', 'true');
  const linea = document.createElementNS('http://www.w3.org/2000/svg', 'polyline');
  linea.setAttribute('points', lineaCpu(historialCpu, 200, 30)); linea.setAttribute('fill', 'none'); linea.setAttribute('stroke', 'currentColor'); linea.setAttribute('stroke-width', '1.5');
  linea.style.color = 'var(--acento)';
  svg.append(linea);
  filas.push(fila('CPU', m.cpu == null ? 'Midiendo…' : `${m.cpu.toFixed(1).replace('.', ',')} %`, svg));
  if (logicas) {
    filas.push(h('ul', {
      class: 'cpu-nucleos-detalle', 'aria-label': 'Uso por CPU lógica', role: 'list',
      style: `--columnas-cpu: ${Math.ceil(logicas / 2)}`,
    }, cpusLogicas.map(({ id, uso }) => {
      const porcentaje = formatoNucleo(uso, '');
      const titulo = `CPU lógica ${id}: ${porcentaje}`;
      return h('li', { class: 'cpu-nucleo', 'data-nivel': nivelUso(uso), title: titulo },
        h('span', { class: 'solo-lector', texto: `CPU lógica ${id}: ` }), porcentaje);
    })));
  }
  if (m.memoria) {
    const mm = m.memoria;
    filas.push(fila('Memoria', `${bytes(mm.usada)} de ${bytes(mm.total)} (${Math.round(mm.usada / mm.total * 100)} %)${mm.swap_total ? ` · swap ${bytes(mm.swap_usada)} de ${bytes(mm.swap_total)}` : ''}`, barra(mm.usada / mm.total * 100)));
  }
  const gpus = gpusDe(m);
  for (const g of gpus) {
    // Con varias placas cada fila lleva su nombre (o la marca); con una sola, «GPU» como siempre.
    const nombre = gpus.length > 1 ? `GPU ${g.nombre ?? MARCA[g.origen] ?? ''}`.trim() : 'GPU';
    if (conUso(g)) {
      filas.push(fila(nombre, g.uso != null ? `${Math.round(g.uso)} %` : 'Uso no disponible', g.uso != null ? barra(g.uso) : null));
      if (g.vram_total) filas.push(fila(gpus.length > 1 ? `Memoria de vídeo (${MARCA[g.origen] ?? 'GPU'})` : 'Memoria de vídeo', `${bytes(g.vram_usada ?? 0)} de ${bytes(g.vram_total)} (${Math.round((g.vram_usada ?? 0) / g.vram_total * 100)} %)`, barra((g.vram_usada ?? 0) / g.vram_total * 100)));
    } else {
      filas.push(fila(nombre, `${g.mhz} MHz${g.mhz_max ? ` de ${g.mhz_max} MHz` : ''} · frecuencia (el kernel no da el uso de la GPU Intel)`, g.mhz_max ? barra(g.mhz / g.mhz_max * 100) : null));
    }
  }
  filas.push(fila('Temperatura CPU', m.temperatura ? `${String(m.temperatura.celsius).replace('.', ',')} °C (${m.temperatura.origen})` : 'No disponible'));
  if (m.bateria) filas.push(fila('Batería', `${m.bateria.porcentaje} %${m.bateria.cargando ? ' · cargando' : ''}${m.bateria.cantidad > 1 ? ` · ${m.bateria.cantidad} baterías` : ''}`, barra(m.bateria.porcentaje)));
  filas.push(fila('Red', m.red ? `${m.red.interfaz}: ↓ ${tasaRed(m.red.rx_por_s)} · ↑ ${tasaRed(m.red.tx_por_s)}` : 'Sin ruta por omisión'));
  if (m.disco_io) filas.push(fila('Actividad de disco', `${formatoPorcentaje(m.disco_io.actividad_porcentaje)} ocupado · lectura ${tasa(m.disco_io.lectura_por_s)} · escritura ${tasa(m.disco_io.escritura_por_s)}`));
  filas.push(fila('Discos', m.discos.length ? m.discos.map(d => h('div', {}, h('div', {}, `${d.montaje} · ${bytes(d.libre)} libres de ${bytes(d.total)}`), barra((d.total - d.libre) / d.total * 100))) : 'No disponible'));
  cuerpoPestana.replaceChildren(...filas, h('p', { class: 'det-nota', texto: `Este equipo. Actualizado ${horaHs(new Date(m.ahora_ms), true)}, cada 2 s con la pantalla visible.` }));
}

let buscando = 0;
const diaClima = new Intl.DateTimeFormat('es-AR', { weekday: 'short', day: 'numeric', timeZone: 'UTC' });
const gradosClima = v => Number.isFinite(v) ? grados(v) : '—';
const porcentajeClima = v => Number.isFinite(v) ? `${Math.round(v)} %` : '—';

function pronosticoClima(datos) {
  const partes = [];
  if (datos.horas?.length) {
    partes.push(h('h4', { class: 'clima-seccion', texto: 'Próximas horas' }),
      h('ol', { class: 'clima-horas', tabindex: '0', 'aria-label': 'Pronóstico por hora' },
        datos.horas.map(hora => {
          const d = clima.describir(hora.codigo, hora.esDia);
          const ahora = hora.hora.slice(0, 13) === datos.horaActual;
          return h('li', { title: d.texto, class: ahora ? 'clima-ahora' : null },
            h('span', { texto: ahora ? 'Ahora' : hora.hora.slice(11, 16) }),
            ico(clima.iconoColor(d.icono)), h('strong', { texto: gradosClima(hora.temperatura) }),
            h('small', { title: 'Probabilidad de lluvia', texto: porcentajeClima(hora.lluvia) }));
        })));
  }
  if (datos.dias?.length) {
    const temperaturas = datos.dias.flatMap(d => [d.minima, d.maxima]).filter(Number.isFinite);
    const minima = Math.min(...temperaturas);
    const recorrido = Math.max(...temperaturas) - minima;
    partes.push(h('h4', { class: 'clima-seccion', texto: 'Próximos 7 días' }),
      h('ul', { class: 'clima-dias' }, datos.dias.map(dia => {
        const d = clima.describir(dia.codigo);
        const rango = h('span', { class: 'clima-rango', 'aria-hidden': 'true' });
        if (recorrido > 0 && Number.isFinite(dia.minima) && Number.isFinite(dia.maxima)) {
          const tramo = h('i');
          tramo.style.left = `${(dia.minima - minima) / recorrido * 100}%`;
          tramo.style.right = `${100 - (dia.maxima - minima) / recorrido * 100}%`;
          rango.append(tramo);
        }
        return h('li', { title: d.texto },
          h('span', { texto: dia.fecha === datos.fecha ? 'Hoy' : diaClima.format(new Date(dia.fecha + 'T00:00:00Z')).replace('.', '') }),
          ico(clima.iconoColor(d.icono)), h('small', { title: 'Probabilidad máxima de lluvia', texto: porcentajeClima(dia.lluvia) }),
          h('span', { class: 'clima-minima', texto: gradosClima(dia.minima) }), rango,
          h('strong', { texto: gradosClima(dia.maxima) }));
      })));
  }
  return partes;
}

function pintarClima() {
  const c = clima.estado();
  const partes = [];
  const actualizar = h('button', {
    type: 'button', class: 'clima-actualizar', disabled: c.cargando,
    'aria-label': 'Actualizar el clima', title: 'Actualizar el clima', onclick: () => clima.actualizar(),
  }, ico('actualizar'));
  if (c.lugar && c.datos) {
    const datos = c.datos;
    const d = clima.describir(datos.codigo, datos.esDia);
    const lugar = [c.lugar.nombre, c.lugar.region].filter(Boolean).join(', ');
    const hoy = datos.dias?.find(dia => dia.fecha === datos.fecha);
    const lluviaActual = datos.horas?.find(hora => hora.hora.slice(0, 13) === datos.horaActual)?.lluvia;
    const hecho = (icono, nombre, valor) => h('div', { class: 'hecho' }, ico(clima.iconoColor(icono)), h('span', {}, h('small', { texto: nombre }), h('strong', { texto: valor })));
    partes.push(
      h('section', { class: 'det-clima', 'data-noche': String(!datos.esDia),
        'data-fondo': clima.fondoActual(d.icono, datos.esDia, datos.viento), 'aria-label': 'Clima actual' },
        ico(clima.iconoColor(d.icono), 'clima-icono'),
        h('div', { class: 'clima-actual' },
          h('p', { class: 'clima-lugar', title: lugar }, ico('ubicacion'), h('span', { texto: lugar })),
          h('p', { class: 'clima-temperatura' }, Math.round(datos.temperatura), h('small', { texto: '°C' })),
          h('p', { class: 'clima-condicion', texto: d.texto }),
          hoy ? h('p', { class: 'clima-extremos', texto: `Máx. ${gradosClima(hoy.maxima)} · Mín. ${gradosClima(hoy.minima)}` }) : null),
        actualizar),
      c.error ? h('p', { class: 'aviso-texto', role: 'status', texto: c.error }) : null,
      h('div', { class: 'hechos' },
        hecho('temp', 'Sensación térmica', gradosClima(datos.sensacion)),
        hecho('gota', 'Humedad', porcentajeClima(datos.humedad)),
        hecho('viento', 'Viento', Number.isFinite(datos.viento) ? `${Math.round(datos.viento)} km/h` : '—'),
        Number.isFinite(lluviaActual) ? hecho('w-lluvia', 'Prob. de lluvia', porcentajeClima(lluviaActual)) : null,
        hoy?.amanecer ? hecho('w-sol', 'Amanecer', hoy.amanecer.slice(11, 16)) : null,
        hoy?.atardecer ? hecho('w-luna', 'Atardecer', hoy.atardecer.slice(11, 16)) : null),
      c.ts ? h('p', { class: 'det-nota', texto: `Última consulta: ${hace(Date.now() - c.ts)}` }) : null,
      ...pronosticoClima(datos),
      h('p', { class: 'det-nota', texto: 'Datos de Open-Meteo · Horas locales de la ciudad' }));
  } else if (c.lugar) {
    partes.push(h('div', { class: 'det-clima' }, ico(clima.iconoColor('w-nube'), 'clima-icono'),
      h('div', { class: 'clima-actual' }, h('p', { class: 'clima-condicion', role: 'status', texto: c.cargando ? `Consultando el clima de ${c.lugar.nombre}…` : `Sin datos del clima de ${c.lugar.nombre}.` }),
        c.error ? h('p', { class: 'aviso-texto', texto: c.error }) : null), actualizar));
  }

  const resultados = h('ul', { class: 'lista-ciudades', hidden: true });
  const mensaje = h('p', { class: 'det-nota', role: 'status' });
  const campo = h('input', { class: 'campo', type: 'search', 'aria-label': 'Buscar ciudad', placeholder: 'Buscar ciudad (por ejemplo, Rosario)', autocomplete: 'off' });
  let espera = null;
  campo.addEventListener('input', () => {
    clearTimeout(espera);
    const q = campo.value.trim();
    resultados.hidden = true;
    mensaje.textContent = '';
    const mio = ++buscando;
    if (q.length < 2) return;
    espera = setTimeout(async () => {
      try {
        const lista = await clima.buscar(q);
        if (mio !== buscando) return;
        resultados.replaceChildren(...lista.map(l => h('li', {}, h('button', { type: 'button', onclick: () => { clima.elegir(l); } },
          l.nombre, ' ', h('small', { texto: [l.region, l.pais].filter(Boolean).join(', ') })))));
        resultados.hidden = lista.length === 0;
        mensaje.textContent = lista.length === 0 ? 'Sin resultados.' : '';
      } catch (e) {
        if (mio === buscando) mensaje.textContent = navigator.onLine ? 'No se pudo buscar la ciudad.' : 'Sin conexión a internet.';
      }
    }, 400);
  });
  const buscador = h('div', { class: 'clima-buscador' }, campo, resultados, mensaje,
    h('p', { class: 'det-nota', texto: 'SOLH consulta el clima de la ciudad que eliges.' }));
  if (c.lugar) {
    partes.push(h('details', { class: 'clima-preferencias', open: cuerpoPestana.querySelector('details')?.open },
      h('summary', { texto: 'Preferencias del clima' }), buscador,
      h('button', { type: 'button', class: 'boton-chico clima-quitar', texto: 'Quitar ciudad', onclick: () => clima.olvidar() })));
  } else {
    partes.push(h('p', { texto: 'Elige una ciudad para ver su clima.' }), buscador);
  }
  cuerpoPestana.replaceChildren(...partes.filter(Boolean));
}

function abrirDetalle(id, desde) {
  abridor?.setAttribute('aria-expanded', 'false');
  pestana = id;
  abridor = desde;
  el.detalle.hidden = false;
  abridor.setAttribute('aria-expanded', 'true');
  dibujarDetalle();
  if (id === 'sistema') $('#tab-' + id, el.detalle).focus();
}
function cerrarDetalle(devolverFoco = true) {
  if (pestana === null) return;
  clearInterval(reloSegundos);
  pestana = null;
  el.detalle.hidden = true;
  abridor?.setAttribute('aria-expanded', 'false');
  if (devolverFoco) (abridor?.hidden ? el.reloj : abridor)?.focus();
  abridor = null;
}
function alternarDetalle(id, desde) {
  if (pestana !== null && pestana === id && abridor === desde) cerrarDetalle();
  else abrirDetalle(id, desde);
}

export function iniciarPanel() {
  construirMetricas();
  agenda = crearAgendaPanel(el.agenda, () => {
    cerrarDetalle(false);
    document.dispatchEvent(new CustomEvent('solh:abrir', { detail: { id: 'calendario', seccion: 'agenda' } }));
  }, () => { if (pestana === 'agenda') pintarPestana(); });
  document.addEventListener('solh:calendario-cambio', () => agenda.actualizar());
  pintarReloj();
  pintarMetricas();
  pintarChipClima();
  clima.alCambiar(() => {
    pintarChipClima();
    // No se redibuja el clima mientras se escribe en el buscador.
    const escribiendo = document.activeElement?.tagName === 'INPUT' && el.detalle.contains(document.activeElement);
    if (pestana === 'clima' && !escribiendo) pintarPestana();
  });
  el.reloj.addEventListener('click', () => alternarDetalle('fecha', el.reloj));
  el.bateria.addEventListener('click', () => alternarDetalle('sistema', el.bateria));
  el.clima.addEventListener('click', () => alternarDetalle('clima', el.clima));
  document.addEventListener('pointerdown', e => {
    if (pestana !== null && !e.target.closest('#detalle, #reloj, #btn-clima, #btn-bateria, .metrica')) cerrarDetalle(false);
  }, true);
  document.addEventListener('keydown', e => { if (e.key === 'Escape' && pestana !== null && $('#velo').hidden) { e.preventDefault(); cerrarDetalle(); } });
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState !== 'visible') return;
    agenda.actualizar();
    if (temporizador) { clearTimeout(temporizador); consultar(); }
  });
  clima.iniciarClima();
  consultar();
  return primeraConsulta;
}
