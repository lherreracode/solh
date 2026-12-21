// Reproductor: audio y vídeo del equipo (y direcciones http/https) con cola, subtítulos y reanudación.
// Usa el reproductor del navegador (<video>) sobre /api/archivos/ver, que ya sirve rangos: no hay procesos ni servidores nuevos.
// H.264 y AAC vienen en el CEF propio (solh-cef). Lo que no se decodifique (p. ej. HLS, HEVC sin soporte) se avisa en pantalla; no se simula nada.
import { api, urlVer } from './api.js';
import { h, ico, cambiarIco, almacen, bytes } from './dom.js';
import { crearDialogos } from './dialogos.js';
import { enviar } from './puente.js';

const AUDIO = new Set(['mp3', 'ogg', 'oga', 'opus', 'wav', 'm4a', 'aac', 'flac']);
const VIDEO = new Set(['mp4', 'm4v', 'webm', 'mkv']);
// Iconos de los lugares: los mismos que en Archivos.
const ICONO_LUGAR = { casa: 'home', escritorio: 'escritorio', documentos: 'lugar-documentos', descargas: 'descargas', musica: 'lugar-musica', imagenes: 'lugar-imagen', videos: 'lugar-video', anfitrion: 'disk', raiz: 'disk', proyectos: 'lugar-proyectos' };
const SUBS = new Set(['srt', 'vtt']);
const LISTAS = new Set(['m3u', 'm3u8']);
const VELOCIDADES = [0.5, 0.75, 1, 1.25, 1.5, 2];
const MAX_COLA = 1000;

const ext = n => { const i = n.lastIndexOf('.'); return i < 0 ? '' : n.slice(i + 1).toLowerCase(); };
const tipoDe = n => (AUDIO.has(ext(n)) ? 'audio' : VIDEO.has(ext(n)) ? 'video' : null);
const sinExt = n => n.replace(/\.[^./]+$/, '');
const nombreDe = r => r.slice(r.lastIndexOf('/') + 1);
const dirDe = r => r.slice(0, r.lastIndexOf('/')) || '/';
const unir = (a, b) => (a === '/' ? '/' + b : a + '/' + b);
const clave = it => it.ruta ?? it.url;
const natural = new Intl.Collator('es', { numeric: true, sensitivity: 'base' });
const esUrl = u => /^https?:\/\/[^\s]+$/i.test(u);

function tiempo(s) {
  if (!Number.isFinite(s) || s < 0) return '0:00';
  s = Math.floor(s);
  const hh = Math.floor(s / 3600), mm = Math.floor((s % 3600) / 60), ss = s % 60;
  return (hh ? `${hh}:${String(mm).padStart(2, '0')}` : String(mm)) + ':' + String(ss).padStart(2, '0');
}
function leerJSON(k, defecto) { try { const v = JSON.parse(almacen.leer(k, '')); return v ?? defecto; } catch { return defecto; } }
const guardarJSON = (k, v) => almacen.guardar(k, JSON.stringify(v));
const valido = it => it && typeof it === 'object' && typeof it.nombre === 'string' && (it.tipo === 'audio' || it.tipo === 'video')
  && ((typeof it.ruta === 'string' && it.ruta.startsWith('/')) || (typeof it.url === 'string' && esUrl(it.url)));
const itemDeRuta = ruta => ({ ruta, nombre: nombreDe(ruta), tipo: tipoDe(nombreDe(ruta)) });

/** SubRip → WebVTT (las marcas de tiempo cambian la coma por punto). */
function srtAVtt(texto) {
  const t = texto.replace(/^﻿/, '').replace(/\r\n?/g, '\n');
  if (t.trimStart().startsWith('WEBVTT')) return t;
  return 'WEBVTT\n\n' + t.replace(/(\d{1,2}:\d{2}:\d{2}),(\d{3})/g, '$1.$2');
}

/** Lista M3U: devuelve ítems con ruta absoluta o URL http(s); las líneas que no sean medios se descartan. */
function leerM3U(texto, base) {
  const salida = [];
  let titulo = '';
  for (const bruta of texto.replace(/^﻿/, '').split(/\r?\n/)) {
    const l = bruta.trim();
    if (!l) continue;
    if (l.startsWith('#')) { const m = /^#EXTINF:[^,]*,(.*)$/.exec(l); if (m) titulo = m[1].trim(); continue; }
    let it = null;
    if (esUrl(l)) {
      let nombre = titulo; try { nombre ||= decodeURIComponent(nombreDe(new URL(l).pathname)) || l; } catch { nombre ||= l; }
      it = { url: l, nombre, tipo: tipoDe(nombreDe(l.split(/[?#]/)[0])) ?? 'audio' };
    } else if (!/^[a-z][a-z0-9+.-]*:/i.test(l)) {
      const ruta = l.startsWith('/') ? l : unir(base, l);
      const partes = [];
      for (const p of ruta.split('/')) { if (p === '..') partes.pop(); else if (p && p !== '.') partes.push(p); }
      const limpia = '/' + partes.join('/');
      const tipo = tipoDe(nombreDe(limpia));
      if (tipo) it = { ruta: limpia, nombre: titulo || nombreDe(limpia), tipo };
    }
    if (it) salida.push(it);
    titulo = '';
  }
  return salida;
}

export async function montar(contenedor) {
  const R = {
    cola: leerJSON('repro.cola', []).filter(valido).slice(0, MAX_COLA), i: -1,
    repetir: ['no', 'todo', 'uno'].includes(almacen.leer('repro.repetir', 'no')) ? almacen.leer('repro.repetir', 'no') : 'no',
    aleatorio: almacen.leer('repro.aleatorio', '0') === '1',
    vol: Math.min(1, Math.max(0, Number(almacen.leer('repro.vol', '0.8')) || 0)), mudo: false,
    vel: VELOCIDADES.includes(Number(almacen.leer('repro.vel', '1'))) ? Number(almacen.leer('repro.vel', '1')) : 1,
    posiciones: leerJSON('repro.pos', {}),
    web: null, webUrl: '', descargando: false, carpeta: '', entradas: [], lugares: [], unidades: [], cargando: false, errorCarpeta: '',
    vistos: new Set(), hist: [], seguidos: 0, quiereSonar: false, panel: true, panelDecidido: false, reanudar: false, arrastrando: false, subs: [], ultimoGuardado: 0, inactivo: null,
  };

  // ------------------------------------------------------------------ estructura
  const m = h('video', { class: 'rp-medio', preload: 'metadata', playsinline: true });
  m.volume = R.vol;
  m.defaultPlaybackRate = m.playbackRate = R.vel;
  const aviso = h('div', { class: 'rp-aviso', role: 'status', 'aria-live': 'polite', hidden: true });
  const arteTitulo = h('div', { class: 'rp-arte-titulo', texto: 'Nada en reproducción' });
  const arteSub = h('div', { class: 'rp-arte-sub', texto: 'Elige algo de la biblioteca' });
  const barras = h('div', { class: 'rp-barras', 'aria-hidden': 'true' }, ...Array.from({ length: 5 }, () => h('i')));
  const arte = h('div', { class: 'rp-arte' }, h('div', { class: 'rp-disco' }, ico('reproductor'), barras), arteTitulo, arteSub);
  const escena = h('div', { class: 'rp-escena', 'data-tipo': 'audio', 'data-vacio': 'si' }, m, arte, aviso);

  const btn = (icono, titulo, onclick, clase = '') => h('button', { type: 'button', class: 'rp-btn ' + clase, title: titulo, 'aria-label': titulo, onclick }, ico(icono));
  const bAnterior = btn('anterior', 'Anterior (P)', () => saltar(-1));
  const bPlay = btn('play', 'Reproducir (Espacio)', () => alternarPlay(), 'rp-grande');
  const bSiguiente = btn('siguiente', 'Siguiente (N)', () => saltar(1));
  const bStop = btn('stop', 'Detener', () => detener());
  const bAleatorio = btn('aleatorio', 'Aleatorio (S)', () => { R.aleatorio = !R.aleatorio; R.vistos = new Set(R.i >= 0 ? [R.i] : []); R.hist = []; almacen.guardar('repro.aleatorio', R.aleatorio ? '1' : '0'); pintarControles(); decir(R.aleatorio ? 'Aleatorio activado' : 'Aleatorio desactivado'); });
  const bRepetir = btn('repetir', 'Repetir (R)', () => { R.repetir = { no: 'todo', todo: 'uno', uno: 'no' }[R.repetir]; almacen.guardar('repro.repetir', R.repetir); pintarControles(); decir({ no: 'Sin repetir', todo: 'Repetir toda la cola', uno: 'Repetir este elemento' }[R.repetir]); });
  const bMudo = btn('sonido', 'Silenciar (M)', () => { m.muted = !m.muted; });
  const bPantalla = btn('pantalla-completa', 'Pantalla completa (F)', () => pantallaCompleta());
  const bPanel = btn('cola', 'Mostrar u ocultar la biblioteca', () => { R.panel = !R.panel; pintarPanelVisible(); });
  const bSolo = h('button', { type: 'button', class: 'rp-btn', title: 'Retroceder 10 s', 'aria-label': 'Retroceder 10 segundos', onclick: () => buscar(-10) }, h('span', { class: 'rp-salto', texto: '−10' }));
  const bMas = h('button', { type: 'button', class: 'rp-btn', title: 'Adelantar 10 s', 'aria-label': 'Adelantar 10 segundos', onclick: () => buscar(10) }, h('span', { class: 'rp-salto', texto: '+10' }));

  const barra = h('input', { type: 'range', class: 'rp-barra', min: '0', max: '1000', value: '0', step: '1', 'aria-label': 'Posición', disabled: true });
  const tActual = h('span', { class: 'rp-tiempo', texto: '0:00' });
  const tTotal = h('span', { class: 'rp-tiempo', texto: '0:00' });
  const volumen = h('input', { type: 'range', class: 'rp-volumen', min: '0', max: '100', value: String(Math.round(R.vol * 100)), 'aria-label': 'Volumen' });
  const velocidad = h('select', { class: 'aj-select rp-select', 'aria-label': 'Velocidad de reproducción', title: 'Velocidad' },
    VELOCIDADES.map(v => h('option', { value: String(v), texto: v === 1 ? 'Normal' : `${v}×`, selected: v === R.vel })));
  const subtitulos = h('select', { class: 'aj-select rp-select', 'aria-label': 'Subtítulos', title: 'Subtítulos' });
  const titulo = h('div', { class: 'rp-titulo' });
  const controles = h('div', { class: 'rp-controles' },
    h('div', { class: 'rp-fila-barra' }, tActual, barra, tTotal),
    h('div', { class: 'rp-fila' },
      h('div', { class: 'rp-grupo' }, bPanel, bAleatorio, bAnterior, bSolo, bPlay, bMas, bSiguiente, bStop, bRepetir),
      titulo,
      h('div', { class: 'rp-grupo rp-derecha' }, subtitulos, velocidad, bMudo, volumen, bPantalla)));
  // Hueco de las páginas web (YouTube): con una abierta, ocupa el lugar de la escena y los controles y el visor pone encima su vista (ver webapp.js).
  const huecoWeb = h('div', { class: 'wa-hueco rp-web-hueco' }, ico('youtube'), h('b', { texto: 'YouTube' }), h('small', { texto: 'Cargando YouTube…' }));
  const principal = h('section', { class: 'rp-principal', 'aria-label': 'Reproducción' }, escena, controles, huecoWeb);

  const cuerpo = h('div', { class: 'rp-cuerpo' });
  const panel = h('aside', { class: 'rp-panel', 'aria-label': 'Biblioteca' }, cuerpo);
  const raiz = h('div', { class: 'rp rp-con-panel', tabindex: '-1' }, panel, principal);
  contenedor.replaceChildren(raiz);

  // ------------------------------------------------------------------ utilidades de interfaz
  let temporizadorAviso;
  const { confirmar } = crearDialogos(raiz, () => bPlay);
  function decir(texto, error = false, ms = 3500) {
    clearTimeout(temporizadorAviso);
    aviso.textContent = texto; aviso.hidden = !texto; aviso.classList.toggle('error', error);
    if (texto && ms) temporizadorAviso = setTimeout(() => { aviso.hidden = true; }, ms);
  }
  const actual = () => R.cola[R.i] ?? null;
  function pintarPanelVisible() {
    raiz.classList.toggle('rp-con-panel', R.panel);
    bPanel.classList.toggle('activo', R.panel);
    bPanel.setAttribute('aria-pressed', String(R.panel));
  }
  function pintarControles() {
    const sonando = !m.paused && !m.ended;
    cambiarIco(bPlay.firstElementChild, sonando ? 'pausa' : 'play');
    const t = sonando ? 'Pausa (Espacio)' : 'Reproducir (Espacio)';
    bPlay.title = t; bPlay.setAttribute('aria-label', t);
    escena.classList.toggle('sonando', sonando);
    bAleatorio.classList.toggle('activo', R.aleatorio); bAleatorio.setAttribute('aria-pressed', String(R.aleatorio));
    bRepetir.classList.toggle('activo', R.repetir !== 'no'); cambiarIco(bRepetir.firstElementChild, R.repetir === 'uno' ? 'repetir-uno' : 'repetir');
    bRepetir.setAttribute('aria-pressed', String(R.repetir !== 'no'));
    const silencio = m.muted || m.volume === 0;
    cambiarIco(bMudo.firstElementChild, silencio ? 'silencio' : 'sonido');
    const hay = R.cola.length > 0;
    bAnterior.disabled = bSiguiente.disabled = !hay;
    bStop.disabled = !actual();
    bPlay.disabled = !hay;
    bSolo.disabled = bMas.disabled = !actual();
    const it = actual();
    titulo.textContent = it ? it.nombre : '';
    titulo.title = it ? it.nombre : '';
    bPantalla.disabled = !it || it.tipo !== 'video';
    escena.dataset.vacio = it ? 'no' : 'si';
    escena.dataset.tipo = it?.tipo ?? 'audio';
    arteTitulo.textContent = it ? sinExt(it.nombre) : 'Nada en reproducción';
    arteSub.textContent = it ? (it.url ? 'Dirección de red' : dirDe(it.ruta).replace(/^\/home\/[^/]+/, '~')) : 'Elige algo de la biblioteca';
    if (document.fullscreenElement === principal) bPantalla.title = 'Salir de pantalla completa (F)';
    else bPantalla.title = 'Pantalla completa (F)';
  }

  // ------------------------------------------------------------------ cola y orden
  const guardarCola = () => guardarJSON('repro.cola', R.cola);
  function anadir(items, { reemplazar = false, iniciar = 0, reproducir = true } = {}) {
    items = items.filter(valido);
    if (!items.length) return;
    if (reemplazar) {
      guardarPosicion(true);
      R.cola = items.slice(0, MAX_COLA); R.vistos = new Set(); R.hist = []; guardarCola();
      if (reproducir) cargar(Math.min(iniciar, R.cola.length - 1), true); else { R.i = -1; pintarTodo(); }
      return;
    }
    const libres = MAX_COLA - R.cola.length;
    const nuevos = items.slice(0, Math.max(0, libres));
    R.cola.push(...nuevos); guardarCola();
    if (nuevos.length < items.length) decir(`La cola admite ${MAX_COLA} elementos: se añadieron ${nuevos.length} de ${items.length}.`, true, 6000);
    else decir(nuevos.length === 1 ? `Añadido: ${nuevos[0].nombre}` : `Se añadieron ${nuevos.length} elementos a la cola`);
    if (R.i < 0 && reproducir && nuevos.length) cargar(R.cola.length - nuevos.length, true); else pintarTodo();
  }
  /** Índice que sigue (dir = 1) o precede (-1). `auto` = fin natural del elemento (respeta «repetir uno»). */
  function indiceVecino(dir, auto) {
    const n = R.cola.length;
    if (!n) return -1;
    if (auto && R.repetir === 'uno') return R.i;
    if (R.aleatorio) {
      if (dir < 0) return R.hist.length ? R.hist.pop() : R.i;
      let libres = R.cola.map((_, k) => k).filter(k => !R.vistos.has(k));
      if (!libres.length) {
        if (R.repetir === 'no' && auto) return -1;
        R.vistos = new Set(R.i >= 0 ? [R.i] : []);
        libres = R.cola.map((_, k) => k).filter(k => !R.vistos.has(k));
        if (!libres.length) return R.i;
      }
      return libres[Math.floor(Math.random() * libres.length)];
    }
    const j = R.i + dir;
    if (j >= n) return R.repetir === 'todo' || !auto ? 0 : -1;
    if (j < 0) return R.repetir === 'todo' || !auto ? n - 1 : 0;
    return j;
  }
  function saltar(dir, auto = false) {
    if (dir < 0 && !auto && m.currentTime > 3 && Number.isFinite(m.currentTime)) { m.currentTime = 0; return; }
    const j = indiceVecino(dir, auto);
    if (j < 0) { detener(false); return; }
    if (dir > 0 && R.aleatorio && R.i >= 0) R.hist.push(R.i);
    cargar(j, true);
  }

  // ------------------------------------------------------------------ reproducción
  function limpiarSubs() {
    for (const t of m.querySelectorAll('track')) { t.remove(); }
    for (const s of R.subs) URL.revokeObjectURL(s.blob);
    R.subs = [];
    pintarSubs();
  }
  function pintarSubs() {
    subtitulos.replaceChildren(h('option', { value: '-1', texto: R.subs.length ? 'Sin subtítulos' : 'Subtítulos: ninguno' }),
      ...R.subs.map((s, k) => h('option', { value: String(k), texto: s.nombre })));
    subtitulos.disabled = !R.subs.length;
    const activo = R.subs.findIndex(s => s.pista?.track.mode === 'showing');
    subtitulos.value = String(activo);
  }
  async function cargarSubtitulo(ruta, activar = true) {
    if (R.subs.some(s => s.ruta === ruta)) { if (activar) elegirSub(R.subs.findIndex(s => s.ruta === ruta)); return; }
    try {
      const r = await api('/api/editor/leer', { params: { ruta } });
      const blob = URL.createObjectURL(new Blob([srtAVtt(r.contenido)], { type: 'text/vtt' }));
      const pista = h('track', { kind: 'subtitles', label: nombreDe(ruta), srclang: 'es', src: blob });
      m.append(pista);
      pista.track.mode = 'disabled';
      R.subs.push({ ruta, nombre: sinExt(nombreDe(ruta)), blob, pista });
      pintarSubs();
      if (activar) elegirSub(R.subs.length - 1);
    } catch (e) { decir(`No se pudo cargar el subtítulo: ${e.message}`, true, 6000); }
  }
  function elegirSub(k) {
    R.subs.forEach((s, j) => { if (s.pista) s.pista.track.mode = j === k ? 'showing' : 'disabled'; });
    pintarSubs();
  }
  async function buscarSubs(it) {
    if (!it.ruta || it.tipo !== 'video') return;
    try {
      const dir = dirDe(it.ruta);
      const r = dir === R.carpeta ? { entradas: R.entradas } : await api('/api/archivos/lista', { params: { ruta: dir } });
      if (actual() !== it) return;
      const base = sinExt(nombreDe(it.ruta)).toLowerCase();
      const candidatos = r.entradas.filter(e => e.tipo === 'archivo' && SUBS.has(ext(e.nombre)) && e.nombre.toLowerCase().startsWith(base)).sort((a, b) => natural.compare(a.nombre, b.nombre));
      for (const [k, e] of candidatos.slice(0, 6).entries()) { if (actual() !== it) return; await cargarSubtitulo(unir(dir, e.nombre), k === 0); }
    } catch { /* sin subtítulos junto al archivo */ }
  }

  function cargar(idx, auto = true) {
    if (!raiz.isConnected) return;
    const it = R.cola[idx];
    if (!it) return;
    guardarPosicion(true);
    R.i = idx; R.vistos.add(idx); R.quiereSonar = auto;
    limpiarSubs();
    m.src = it.ruta ? urlVer(it.ruta) : it.url;
    m.defaultPlaybackRate = m.playbackRate = R.vel;
    decir('');
    barra.value = '0'; tActual.textContent = '0:00'; tTotal.textContent = '0:00'; barra.disabled = true;
    if (auto) m.play().catch(() => {});
    buscarSubs(it);
    sesionMedios(it);
    pintarTodo();
  }
  const alternarPlay = () => {
    if (!actual() || !m.getAttribute('src')) { if (R.cola.length) cargar(R.i >= 0 ? R.i : 0, true); return; }
    if (m.paused || m.ended) m.play().catch(() => {}); else m.pause();
  };
  function detener(silencio = false) {
    guardarPosicion(true);
    m.pause();
    if (m.src) { m.removeAttribute('src'); m.load(); }
    limpiarSubs();
    barra.value = '0'; barra.disabled = true; tActual.textContent = '0:00'; tTotal.textContent = '0:00';
    if (!silencio) decir('');
    pintarControles();
  }
  function buscar(delta) {
    if (!actual() || !Number.isFinite(m.duration)) return;
    m.currentTime = Math.min(Math.max(0, m.currentTime + delta), m.duration);
  }
  function pantallaCompleta() {
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    else if (actual()?.tipo === 'video') principal.requestFullscreen().catch(() => decir('El sistema no permitió la pantalla completa.', true));
  }
  function guardarPosicion(forzar = false) {
    const it = actual();
    if (!it || !Number.isFinite(m.duration) || m.duration < 120 || !m.src) return;
    const ahora = Date.now();
    if (!forzar && ahora - R.ultimoGuardado < 5000) return;
    R.ultimoGuardado = ahora;
    const k = clave(it);
    if (m.ended || m.currentTime < 5 || m.duration - m.currentTime < 10) delete R.posiciones[k]; else R.posiciones[k] = Math.floor(m.currentTime);
    const claves = Object.keys(R.posiciones);
    if (claves.length > 150) for (const viejo of claves.slice(0, claves.length - 150)) delete R.posiciones[viejo];
    guardarJSON('repro.pos', R.posiciones);
  }
  function sesionMedios(it) {
    if (!('mediaSession' in navigator)) return;
    try {
      navigator.mediaSession.metadata = new MediaMetadata({ title: sinExt(it.nombre), artist: 'Reproductor SOLH' });
      navigator.mediaSession.setActionHandler('play', () => m.play());
      navigator.mediaSession.setActionHandler('pause', () => m.pause());
      navigator.mediaSession.setActionHandler('previoustrack', () => saltar(-1));
      navigator.mediaSession.setActionHandler('nexttrack', () => saltar(1));
    } catch { /* sin Media Session */ }
  }

  // ------------------------------------------------------------------ eventos del medio
  const MENSAJES_ERROR = { 1: 'Reproducción cancelada.', 2: 'Error de red al leer el medio.', 3: 'El archivo está dañado o no se pudo decodificar.', 4: 'Formato o códec no compatible con este navegador.' };
  m.addEventListener('play', pintarControles);
  m.addEventListener('pause', () => { pintarControles(); guardarPosicion(true); });
  m.addEventListener('playing', () => { R.seguidos = 0; pintarControles(); });
  m.addEventListener('waiting', () => escena.classList.add('espera'));
  m.addEventListener('canplay', () => escena.classList.remove('espera'));
  m.addEventListener('playing', () => escena.classList.remove('espera'));
  m.addEventListener('volumechange', () => {
    volumen.value = String(m.muted ? 0 : Math.round(m.volume * 100));
    if (!m.muted) { R.vol = m.volume; almacen.guardar('repro.vol', String(R.vol)); }
    pintarControles();
  });
  m.addEventListener('ratechange', () => { velocidad.value = String(m.playbackRate); });
  m.addEventListener('loadedmetadata', () => {
    const it = actual();
    const vivo = !Number.isFinite(m.duration);
    barra.disabled = vivo; tTotal.textContent = vivo ? 'En directo' : tiempo(m.duration);
    const pos = it && R.posiciones[clave(it)];
    if (pos && !vivo && m.duration - pos > 10) { m.currentTime = pos; decir(`Continúa desde ${tiempo(pos)}`); }
    if (it?.tipo === 'audio' && m.videoWidth > 0) escena.dataset.tipo = 'video'; // un contenedor de vídeo con extensión de audio
    if (it?.tipo === 'video' && m.videoWidth === 0 && m.readyState >= 1) escena.dataset.tipo = 'audio';
  });
  m.addEventListener('timeupdate', () => {
    if (!R.arrastrando && Number.isFinite(m.duration) && m.duration > 0) barra.value = String(Math.round((m.currentTime / m.duration) * 1000));
    if (!R.arrastrando) tActual.textContent = tiempo(m.currentTime);
    guardarPosicion();
  });
  m.addEventListener('durationchange', () => { if (Number.isFinite(m.duration)) tTotal.textContent = tiempo(m.duration); });
  m.addEventListener('ended', () => {
    guardarPosicion(true);
    const j = indiceVecino(1, true);
    if (j < 0) { pintarControles(); decir('Fin de la cola'); return; }
    if (R.aleatorio && R.i >= 0 && j !== R.i) R.hist.push(R.i);
    cargar(j, true);
  });
  m.addEventListener('error', () => {
    const it = actual();
    if (!it || !m.getAttribute('src')) return;
    const motivo = MENSAJES_ERROR[m.error?.code] ?? 'No se pudo reproducir.';
    const ayuda = it.url && /\.m3u8(\?|$)/i.test(it.url) ? ' Las listas HLS (.m3u8) no se reproducen en este navegador.' : '';
    R.seguidos++;
    if (R.cola.length > 1 && R.seguidos < Math.min(R.cola.length, 5)) {
      decir(`${motivo} «${it.nombre}» se omitió.${ayuda}`, true, 6000);
      const j = indiceVecino(1, true);
      if (j >= 0 && j !== R.i) setTimeout(() => { if (actual() === it) cargar(j, true); }, 1200);
    } else decir(`${motivo}${ayuda} («${it.nombre}»)`, true, 0);
    pintarControles();
  });

  barra.addEventListener('input', () => { R.arrastrando = true; if (Number.isFinite(m.duration)) tActual.textContent = tiempo((Number(barra.value) / 1000) * m.duration); });
  barra.addEventListener('change', () => { if (Number.isFinite(m.duration)) m.currentTime = (Number(barra.value) / 1000) * m.duration; R.arrastrando = false; });
  volumen.addEventListener('input', () => { m.muted = false; m.volume = Number(volumen.value) / 100; });
  velocidad.addEventListener('change', () => { R.vel = Number(velocidad.value); m.defaultPlaybackRate = m.playbackRate = R.vel; almacen.guardar('repro.vel', String(R.vel)); });
  subtitulos.addEventListener('change', () => elegirSub(Number(subtitulos.value)));
  escena.addEventListener('click', e => { if (e.target === m && actual()) alternarPlay(); });
  escena.addEventListener('dblclick', e => { if (e.target === m) pantallaCompleta(); });
  const vida = new AbortController();
  document.addEventListener('fullscreenchange', () => { principal.classList.toggle('rp-completa', document.fullscreenElement === principal); pintarControles(); }, { signal: vida.signal });
  principal.addEventListener('pointermove', () => {
    principal.classList.remove('rp-inactivo');
    clearTimeout(R.inactivo);
    R.inactivo = setTimeout(() => { if (document.fullscreenElement === principal && !m.paused) principal.classList.add('rp-inactivo'); }, 2500);
  });

  raiz.addEventListener('keydown', e => {
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const objetivo = e.target;
    if (objetivo instanceof HTMLInputElement && objetivo.type !== 'range') return;
    if (objetivo instanceof HTMLSelectElement || objetivo instanceof HTMLTextAreaElement) return;
    if (objetivo.closest?.('[role="dialog"]')) return;
    const enRango = objetivo instanceof HTMLInputElement && objetivo.type === 'range';
    const enBoton = objetivo instanceof HTMLButtonElement;
    const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    let manejado = true;
    if ((k === ' ' && !enBoton) || k === 'k') alternarPlay();
    else if (k === 'ArrowLeft' && !enRango) buscar(e.shiftKey ? -30 : -5);
    else if (k === 'ArrowRight' && !enRango) buscar(e.shiftKey ? 30 : 5);
    else if (k === 'ArrowUp' && !enRango) { m.muted = false; m.volume = Math.min(1, m.volume + 0.05); decir(`Volumen ${Math.round(m.volume * 100)} %`, false, 1200); }
    else if (k === 'ArrowDown' && !enRango) { m.volume = Math.max(0, m.volume - 0.05); decir(`Volumen ${Math.round(m.volume * 100)} %`, false, 1200); }
    else if (k === 'm') m.muted = !m.muted;
    else if (k === 'f') pantallaCompleta();
    else if (k === 'n') saltar(1);
    else if (k === 'p') saltar(-1);
    else if (k === 's') bAleatorio.click();
    else if (k === 'r') bRepetir.click();
    else if (k === '>' || k === '<') {
      const j = Math.min(VELOCIDADES.length - 1, Math.max(0, VELOCIDADES.indexOf(R.vel) + (k === '>' ? 1 : -1)));
      velocidad.value = String(VELOCIDADES[j]); velocidad.dispatchEvent(new Event('change')); decir(`Velocidad ${VELOCIDADES[j]}×`, false, 1200);
    } else manejado = false;
    if (manejado) e.preventDefault();
  });

  // ------------------------------------------------------------------ explorador
  // Páginas web en el Reproductor (sección «URL» del menú): la vista del visor cubre la parte derecha. Lo que suene del Reproductor sigue sonando; al elegir un lugar o un archivo local se
  // vuelve al reproductor y la vista se cierra (libera su memoria y deja de sonar).
  let vigiaWeb = null;
  // Descargar el vídeo de YouTube que se está viendo: el visor avisa de la dirección de la vista (evento `solh:webapp-uri`) y `solhd` hace la descarga (yt-dlp), de modo que solo se
  // ofrece en una página de vídeo. El servidor vuelve a validar la dirección: aquí solo se decide si los botones están activos.
  const esVideoYoutube = u => /^https:\/\/((www|m|music)\.)?youtube\.com\/(watch\?|shorts\/)/.test(u) || /^https:\/\/youtu\.be\/[\w-]{11}/.test(u);
  const botonDescarga = (modo, icono, nombre) => h('button', {
    class: 'ventana-control rp-descarga-boton', type: 'button', disabled: true,
    'aria-label': nombre, title: nombre, onclick: () => descargarYoutube(modo),
  }, h('span', { class: 'rp-descarga-glifo', 'aria-hidden': 'true' }, ico(icono), ico('descargas')));
  const bajarVideo = botonDescarga('video', 'video', 'Descargar vídeo');
  const bajarAudio = botonDescarga('audio', 'musica', 'Descargar MP3');
  const botonWeb = (icono, nombre, onclick) => h('button', {
    class: 'ventana-control', type: 'button', 'aria-label': nombre, title: nombre, onclick,
  }, ico(icono));
  const barraWeb = h('div', { class: 'rp-web-barra', role: 'group', 'aria-label': 'Controles de YouTube', hidden: true },
    botonWeb('atras', 'Volver a la página anterior', () => enviar('solh', { app: 'youtube', orden: 'atras' })),
    bajarVideo, bajarAudio, botonWeb('cerrar', 'Cerrar YouTube', () => {
      salirWeb();
      raiz.focus({ preventScroll: true });
    }));
  huecoWeb.before(barraWeb);

  let temporizadorDescarga;
  const tituloDescarga = h('strong');
  const detalleDescarga = h('span', { class: 'rp-descarga-detalle' });
  const avanceDescarga = h('div', { class: 'rp-descarga-avance', role: 'progressbar', 'aria-label': 'Progreso de descarga' });
  const cerrarDescarga = h('button', {
    class: 'ventana-control', type: 'button', 'aria-label': 'Ocultar estado de descarga',
    title: 'Ocultar estado de descarga', onclick: ocultarFichaDescarga,
  }, ico('cerrar'));
  const fichaDescarga = h('div', { class: 'rp-descarga', hidden: true },
    h('span', { class: 'rp-descarga-insignia', 'aria-hidden': 'true' }, ico('descargas')),
    h('div', { class: 'rp-descarga-info' },
      h('div', { role: 'status' }, tituloDescarga), detalleDescarga, avanceDescarga), cerrarDescarga);
  contenedor.append(fichaDescarga);

  function ocultarFichaDescarga() {
    clearTimeout(temporizadorDescarga);
    fichaDescarga.hidden = true;
  }

  function pintarBarraWeb() {
    barraWeb.hidden = R.web !== 'youtube';
    const hayVideo = esVideoYoutube(R.webUrl);
    for (const boton of [bajarVideo, bajarAudio]) {
      boton.disabled = R.descargando || !hayVideo;
      boton.title = R.descargando ? 'Hay una descarga en curso'
        : hayVideo ? boton.getAttribute('aria-label') : 'Abre un vídeo de YouTube para descargarlo';
    }
  }

  async function descargarYoutube(modo) {
    if (R.descargando || R.web !== 'youtube' || !esVideoYoutube(R.webUrl)) return;
    clearTimeout(temporizadorDescarga);
    R.descargando = true;
    pintarBarraWeb();
    fichaDescarga.hidden = false;
    fichaDescarga.dataset.estado = 'curso';
    tituloDescarga.textContent = modo === 'audio' ? 'Descargando MP3' : 'Descargando vídeo';
    detalleDescarga.textContent = 'Preparando descarga…';
    avanceDescarga.hidden = false;
    avanceDescarga.removeAttribute('aria-valuenow');
    cerrarDescarga.hidden = true;
    try {
      const r = await trabajo({ accion: 'descargar-youtube', url: R.webUrl, modo }, b => {
        if (b) detalleDescarga.textContent = bytes(b) + ' descargados';
      });
      if (vida.signal.aborted) return;
      fichaDescarga.dataset.estado = 'lista';
      tituloDescarga.textContent = 'Listo';
      const carpeta = String(r.carpeta ?? '').replace(/^\/home\/[^/]+/, '~');
      detalleDescarga.textContent = carpeta ? `${r.salida} · ${carpeta}` : r.salida;
      avanceDescarga.setAttribute('aria-valuenow', '100');
      temporizadorDescarga = setTimeout(ocultarFichaDescarga, 4000);
    } catch (e) {
      if (vida.signal.aborted) return;
      fichaDescarga.dataset.estado = 'error';
      tituloDescarga.textContent = 'No se pudo completar la descarga';
      detalleDescarga.textContent = e.message;
      avanceDescarga.hidden = true;
    } finally {
      R.descargando = false;
      pintarBarraWeb();
      cerrarDescarga.hidden = false;
    }
  }
  async function abrirWeb(id) {
    if (R.web === id) return;
    R.web = id; raiz.classList.add('rp-web'); pintarBarraWeb(); pintarCuerpo();
    const { vigilar } = await import('./webapp.js');
    if (R.web !== id || vida.signal.aborted) return;
    vigiaWeb = vigilar(huecoWeb, id, { soloDerecha: true });
  }
  function salirWeb() {
    if (!R.web) return;
    R.web = null; R.webUrl = ''; raiz.classList.remove('rp-web');
    vigiaWeb?.cerrar(); vigiaWeb = null; pintarBarraWeb();
    pintarCuerpo();
  }
  async function abrirCarpeta(ruta) {
    salirWeb();
    R.cargando = true; R.errorCarpeta = ''; pintarCuerpo();
    try {
      const r = await api('/api/archivos/lista', { params: { ruta } });
      R.carpeta = r.ruta;
      R.entradas = r.entradas.filter(e => !e.oculto && !e.roto);
      almacen.guardar('repro.carpeta', R.carpeta);
    } catch (e) { R.errorCarpeta = e.message; }
    R.cargando = false;
    pintarCuerpo();
  }
  const mediosDeCarpeta = () => R.entradas.filter(e => e.tipo === 'archivo' && tipoDe(e.nombre)).sort((a, b) => natural.compare(a.nombre, b.nombre)).map(e => itemDeRuta(unir(R.carpeta, e.nombre)));
  async function abrirLista(ruta, reproducir = true) {
    salirWeb();
    try {
      const r = await api('/api/editor/leer', { params: { ruta } });
      const items = leerM3U(r.contenido, dirDe(ruta));
      if (!items.length) { decir('La lista no tiene elementos reproducibles.', true, 5000); return; }
      anadir(items, { reemplazar: true, reproducir });
      decir(`Lista cargada: ${items.length} elementos`);
    } catch (e) { decir(`No se pudo leer la lista: ${e.message}`, true, 6000); }
  }
  function reproducirDesdeCarpeta(entrada) {
    salirWeb();
    const lista = mediosDeCarpeta();
    const ruta = unir(R.carpeta, entrada.nombre);
    anadir(lista, { reemplazar: true, iniciar: Math.max(0, lista.findIndex(x => x.ruta === ruta)) });
  }
  function filaExplorar(e) {
    const ruta = unir(R.carpeta, e.nombre);
    const t = e.tipo === 'carpeta' ? 'carpeta' : tipoDe(e.nombre) ?? (SUBS.has(ext(e.nombre)) ? 'sub' : LISTAS.has(ext(e.nombre)) ? 'lista' : null);
    const icono = { carpeta: 'carpeta', audio: 'musica', video: 'video', sub: 'subtitulos', lista: 'lista' }[t];
    const item = t === 'audio' || t === 'video' ? itemDeRuta(ruta) : null;
    const accion = () => {
      if (t === 'carpeta') abrirCarpeta(ruta);
      else if (item) reproducirDesdeCarpeta(e);
      else if (t === 'lista') abrirLista(ruta);
      else if (t === 'sub') { if (actual()?.tipo === 'video') cargarSubtitulo(ruta); else decir('Abre primero un vídeo para añadirle subtítulos.', true, 4000); }
    };
    return h('div', { class: 'rp-fila-lista' + (item && actual() && clave(actual()) === ruta ? ' actual' : '') },
      h('button', { type: 'button', class: 'rp-fila-principal', title: t === 'sub' ? 'Usar como subtítulo' : e.nombre, onclick: accion },
        ico(icono, 't-' + t), h('span', { class: 'rp-nombre', texto: e.nombre })),
      item ? h('button', { type: 'button', class: 'rp-mini', title: 'Añadir a la cola', 'aria-label': 'Añadir a la cola: ' + e.nombre, onclick: () => anadir([item], { reproducir: false }) }, ico('mas')) : null,
      t === 'video' ? h('button', { type: 'button', class: 'rp-mini', title: 'Convertir a mp3 (queda en esta carpeta)', 'aria-label': 'Convertir a mp3: ' + e.nombre, onclick: () => convertirMp3(e, ruta) }, ico('musica')) : null,
      h('button', { type: 'button', class: 'rp-mini rp-papelera', title: 'Eliminar o enviar a la papelera', 'aria-label': 'Eliminar: ' + e.nombre, onclick: () => descartar(e, ruta) }, ico('papelera')));
  }

  // Operaciones de archivos con el mismo servicio que Archivos (`/api/archivos/operacion` + `/api/archivos/estado`): se pide, se espera a que termine y se devuelve el resultado.
  async function trabajo(datos, alAvance = null) {
    const { id } = await api('/api/archivos/operacion', { metodo: 'POST', texto: JSON.stringify(datos) });
    while (!vida.signal.aborted) {
      const r = await api('/api/archivos/estado', { params: { id } });
      if (r.terminado) {
        if (r.error) throw new Error(r.error);
        return r.resultado ?? {};
      }
      alAvance?.(r.bytes);
      await new Promise(resolver => setTimeout(resolver, 400));
    }
    return {};
  }
  /** Si lo que se va a quitar suena o está en la cola (o es una carpeta que contiene algo de la cola), se saca de ella antes: el archivo deja de existir. */
  function sacarDeCola(ruta) {
    const afecta = it => it.ruta === ruta || it.ruta?.startsWith(ruta + '/');
    if (!R.cola.some(afecta)) return;
    const sonando = actual();
    const restantes = R.cola.filter(it => !afecta(it));
    const eraActual = sonando && afecta(sonando);
    if (eraActual) detener(true);
    R.cola = restantes; R.vistos = new Set(); R.hist = [];
    R.i = eraActual ? -1 : restantes.indexOf(sonando);
    guardarCola(); pintarTodo();
  }
  async function descartar(e, ruta) {
    const que = e.tipo === 'carpeta' ? 'la carpeta' : 'el archivo';
    const accion = await confirmar(`Eliminar «${e.nombre}»`, `Puedes enviar ${que} a la papelera (se puede recuperar desde Archivos) o eliminarlo para siempre.`,
      [{ texto: 'Cancelar', valor: null }, { texto: 'A la papelera', valor: 'papelera', principal: true }, { texto: 'Eliminar para siempre', valor: 'borrar', peligro: true }]);
    if (!accion) return;
    if (accion === 'borrar' && !(await confirmar('Eliminar definitivamente', `Se eliminará «${e.nombre}» de forma permanente. Esta acción no se puede deshacer.`,
      [{ texto: 'Cancelar', valor: null, principal: true }, { texto: 'Eliminar', valor: 'si', peligro: true }]))) return;
    try {
      sacarDeCola(ruta);
      await trabajo({ accion, rutas: [ruta] });
      await abrirCarpeta(R.carpeta);
      decir(accion === 'papelera' ? `«${e.nombre}» enviado a la papelera` : `«${e.nombre}» eliminado`);
    } catch (err) { decir(err.message, true, 6000); abrirCarpeta(R.carpeta); }
  }
  let convirtiendo = false;
  async function convertirMp3(e, ruta) {
    if (convirtiendo) { decir('Ya hay una conversión en curso.', true, 4000); return; }
    convirtiendo = true;
    decir(`Convirtiendo «${e.nombre}» a mp3…`, false, 0);
    try {
      const r = await trabajo({ accion: 'convertir-mp3', rutas: [ruta] });
      await abrirCarpeta(R.carpeta);
      decir(`Listo: ${r.salida ?? 'mp3 creado'}`, false, 6000);
    } catch (err) { decir(err.message, true, 9000); }
    finally { convirtiendo = false; }
  }
  function pintarExplorar() {
    const visibles = R.entradas.filter(e => e.tipo === 'carpeta' || tipoDe(e.nombre) || SUBS.has(ext(e.nombre)) || LISTAS.has(ext(e.nombre)))
      .sort((a, b) => (a.tipo === 'carpeta') !== (b.tipo === 'carpeta') ? (a.tipo === 'carpeta' ? -1 : 1) : natural.compare(a.nombre, b.nombre));
    return h('div', { class: 'rp-explorar' }, panelLugares(), h('div', { class: 'rp-explorar-centro' },
      R.cargando ? h('p', { class: 'rp-vacio', texto: 'Cargando…' })
        : R.errorCarpeta ? h('p', { class: 'rp-vacio aviso-texto', texto: R.errorCarpeta })
        : visibles.length ? h('div', { class: 'rp-lista', role: 'list' }, ...visibles.map(filaExplorar))
        : h('p', { class: 'rp-vacio', texto: 'No hay carpetas ni medios compatibles aquí.' })));
  }
  // Lugares y unidades: la misma lista lateral que Archivos (mismas clases, iconos y textos). Sin la papelera, que aquí no tiene sentido.
  async function cargarUnidades() {
    try { R.unidades = (await api('/api/archivos/unidades')).blockdevices ?? []; } catch { R.unidades = []; }
    pintarCuerpo();
  }
  function lugarActivo() {
    let mejor = null;
    for (const l of R.lugares) {
      if (R.carpeta === l.ruta || (R.carpeta && R.carpeta.startsWith(l.ruta === '/' ? '/' : l.ruta + '/'))) {
        if (!mejor || l.ruta.length > mejor.ruta.length) mejor = l;
      }
    }
    return mejor?.id ?? null;
  }
  async function abrirUnidad(u) {
    if (u.mountpoint) { await abrirCarpeta(u.mountpoint); return; }
    try {
      R.unidades = (await api('/api/archivos/unidades', { metodo: 'POST', params: { accion: 'mount', ruta: u.path } })).blockdevices ?? [];
      const montada = R.unidades.find(x => x.path === u.path);
      if (montada?.mountpoint) await abrirCarpeta(montada.mountpoint); else pintarCuerpo();
    } catch (e) { R.errorCarpeta = e.message; pintarCuerpo(); }
  }
  function panelLugares() {
    const activo = R.web ? null : lugarActivo();
    const links = R.lugares.map(l => h('li', {}, h('button', { type: 'button', class: 'fm-lugar', title: l.ruta, 'aria-current': l.id === activo ? 'true' : null, onclick: () => abrirCarpeta(l.ruta) },
      ico(ICONO_LUGAR[l.icono] ?? 'carpeta'), h('span', { texto: l.nombre }))));
    const discos = R.unidades.filter(u => u.fstype && u.fstype !== 'swap' && u.type !== 'loop');
    return h('nav', { class: 'fm-lugares rp-lugares', 'aria-label': 'Lugares' }, h('h3', { texto: 'Lugares' }), h('ul', {}, ...links),
      ...(discos.length ? [h('h3', { texto: 'Unidades' }), h('ul', {}, ...discos.map(u => h('li', { class: 'fm-lugar-fila' },
        h('button', { type: 'button', class: 'fm-lugar', title: u.mountpoint || u.path, onclick: () => abrirUnidad(u) }, ico('disk'),
          h('span', { texto: u.label || u.path.split('/').pop() },
            u.mountpoint ? (u.fsavail != null ? h('small', { texto: bytes(Number(u.fsavail)) + ' libres' }) : null) : h('small', { texto: 'Sin montar' + (u.size ? ' · ' + bytes(Number(u.size)) : '') }))))))] : []),
      h('h3', { texto: 'URL' }),
      h('ul', {}, h('li', {}, h('button', { type: 'button', class: 'fm-lugar', title: 'Abrir YouTube en el Reproductor', 'aria-current': R.web === 'youtube' ? 'true' : null, onclick: () => abrirWeb('youtube') },
        ico('youtube'), h('span', { texto: 'YouTube' })))));
  }

  function pintarCuerpo() { cuerpo.replaceChildren(pintarExplorar()); }
  function pintarTodo() { pintarControles(); pintarCuerpo(); }

  // ------------------------------------------------------------------ arranque
  window.addEventListener('solh:webapp-uri', e => {
    if (e.detail?.app !== 'youtube') return;
    R.webUrl = typeof e.detail.url === 'string' ? e.detail.url : '';
    if (R.web === 'youtube') pintarBarraWeb();
  }, { signal: vida.signal });
  pintarPanelVisible();
  pintarSubs();
  pintarTodo();
  try {
    R.lugares = (await api('/api/archivos/lugares')).filter(l => l.id !== 'papelera');
    cargarUnidades();
    const inicial = almacen.leer('repro.carpeta', '') || R.lugares.find(l => l.id === 'musica')?.ruta || R.lugares.find(l => l.id === 'casa')?.ruta || '/';
    await abrirCarpeta(inicial);
    if (R.errorCarpeta && inicial !== R.lugares[0]?.ruta && R.lugares[0]) await abrirCarpeta(R.lugares[0].ruta);
  } catch (e) { R.errorCarpeta = e.message; pintarCuerpo(); }
  if (R.cola.length) {
    const guardado = Number(almacen.leer('repro.indice', '-1'));
    if (guardado >= 0 && guardado < R.cola.length) cargar(guardado, false);
  }
  window.addEventListener('pagehide', () => { guardarPosicion(true); almacen.guardar('repro.indice', String(R.i)); }, { signal: vida.signal });
  m.addEventListener('loadstart', () => almacen.guardar('repro.indice', String(R.i)));

  return {
    mostrar() {
      if (!R.panelDecidido) { R.panelDecidido = true; R.panel = raiz.clientWidth >= 720; pintarPanelVisible(); }
      if (R.reanudar) { R.reanudar = false; m.play().catch(() => {}); }
      raiz.focus({ preventScroll: true });
    },
    cerrar() {
      vida.abort();
      ocultarFichaDescarga();
      vigiaWeb?.cerrar(); vigiaWeb = null;
      clearTimeout(R.inactivo);
      guardarPosicion(true);
      m.pause();
      m.removeAttribute('src');
      m.replaceChildren();
      m.load();
      for (const s of R.subs) URL.revokeObjectURL(s.blob);
      R.subs = [];
    },
    /** `{ ruta }`: un archivo (con el resto de su carpeta en la cola) o una lista M3U. */
    async reproducir({ ruta } = {}) {
      if (!raiz.isConnected || typeof ruta !== 'string' || !ruta.startsWith('/')) return;
      if (LISTAS.has(ext(ruta))) { await abrirLista(ruta); return; }
      if (!tipoDe(nombreDe(ruta))) return;
      try {
        const r = await api('/api/archivos/lista', { params: { ruta: dirDe(ruta) } });
        const lista = r.entradas.filter(e => e.tipo === 'archivo' && !e.oculto && tipoDe(e.nombre)).sort((a, b) => natural.compare(a.nombre, b.nombre)).map(e => itemDeRuta(unir(r.ruta, e.nombre)));
        const i = lista.findIndex(x => x.ruta === ruta);
        if (i >= 0) { anadir(lista, { reemplazar: true, iniciar: i }); return; }
      } catch { /* se reproduce solo ese archivo */ }
      anadir([itemDeRuta(ruta)], { reemplazar: true });
    },
  };
}
