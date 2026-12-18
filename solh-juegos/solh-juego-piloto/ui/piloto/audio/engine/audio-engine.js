// LH Piloto 2.0 — motor de audio opt-in de la etapa 17.
// API compatible con ui/piloto/sonido.js (activar, reproducir, alternar, cerrar) y añade pausar/reanudar,
// música dinámica, mezclador y persistencia. Nunca importa mundo.js ni juego.js: solo recibe nombres de evento.
import { crearMezclador, leerConfiguracion, vozDescartable } from './mixer.js';
import { crearGestorSonidos } from './sound-manager.js';
import { crearGestorMusica } from './music-manager.js';
import { crearSintetizador, crearAleatorio } from './synthesizer.js';
import { crearAudioEspacial } from './spatial-audio.js';

const ARCHIVOS = { musica: 'music.json', sonidos: 'sounds.json', mezclador: 'mixer.json' };
const CTX_VACIO = { createGain: () => null, destination: null };

function urlDe(relativo) {
  return new URL('../' + relativo.replace(/^\.\//, ''), import.meta.url).toString();
}
function ahoraPorOmision() {
  try { return performance.now(); } catch { return Date.now(); }
}
function almacenSeguro(opciones) {
  if (Object.prototype.hasOwnProperty.call(opciones, 'storage')) return opciones.storage;
  try { return globalThis.localStorage ?? null; } catch { return null; }
}
function contextoPorOmision() {
  try { return globalThis.AudioContext ?? globalThis.webkitAudioContext ?? null; } catch { return null; }
}

/**
 * Crea el motor. Opciones útiles para pruebas (no necesarias en el juego):
 * `AudioContext`, `storage`, `fetchFn`, `definiciones`, `buffers`, `now`, `semilla`, `maxVoces`.
 */
export function crearMotorAudio(opciones = {}) {
  const storage = almacenSeguro(opciones);
  const ahora = typeof opciones.now === 'function' ? opciones.now : ahoraPorOmision;
  const fetchFn = typeof opciones.fetchFn === 'function' ? opciones.fetchFn : (typeof fetch === 'function' ? fetch.bind(globalThis) : null);
  const semilla = opciones.semilla ?? 17;
  const aleatorio = crearAleatorio(semilla);
  const espacial = crearAudioEspacial({ ancho: 240, limite: 0.65 });

  let ctx = null, definiciones = opciones.definiciones ?? null, gestorSonidos = null, musica = null, sintetizador = null;
  let mezclador = crearMezclador(CTX_VACIO, definiciones?.mezclador ?? {}, { storage });
  let promesaDefiniciones = null, fabricado = 0, contextoCerrado = false;
  let pausado = false, pistasSuspendidas = false, contadorVoz = 0, descartes = 0;
  const activas = new Set(), bucles = new Map(), cache = new Map(), listos = new Map(), ultimo = new Map();
  const buffersInyectados = opciones.buffers instanceof Map ? opciones.buffers : (opciones.buffers && typeof opciones.buffers === 'object' ? new Map(Object.entries(opciones.buffers)) : new Map());

  function reconstruirMezclador() {
    if (!ctx || activas.size || bucles.size) return;
    const configuracion = mezclador.estado();
    mezclador = crearMezclador(ctx, definiciones?.mezclador ?? {}, { storage, configuracion });
  }

  async function leerJSON(nombre) {
    if (!fetchFn) throw new Error('sin cargador de definiciones');
    const respuesta = await fetchFn(urlDe('definitions/' + nombre));
    if (!respuesta || respuesta.ok === false) throw new Error('no se pudo leer ' + nombre);
    return respuesta.json();
  }

  function prepararDefiniciones(datos) {
    definiciones = datos;
    gestorSonidos = crearGestorSonidos(datos.sonidos ?? {});
    musica = crearGestorMusica(datos.musica ?? {}, {
      reproducir: (id, opcionesVoz) => iniciarBucle(id, opcionesVoz),
      detener: (id, fundido) => detenerBucle(id, fundido),
      fundido: (saliente, entrante, duracion) => fundirMusica(saliente, entrante, duracion),
      capa: (id, capa, duracion) => cambiarCapa(id, capa, duracion),
      pausarPistas: () => { pistasSuspendidas = true; return true; },
      reanudarPistas: () => { pistasSuspendidas = false; return true; },
    });
    reconstruirMezclador();
  }

  function cargar() {
    if (definiciones && gestorSonidos) return Promise.resolve(definiciones);
    if (promesaDefiniciones) return promesaDefiniciones;
    promesaDefiniciones = Promise.all(Object.values(ARCHIVOS).map(leerJSON))
      .then(([musicaJson, sonidosJson, mezcladorJson]) => {
        const datos = { musica: musicaJson, sonidos: sonidosJson, mezclador: mezcladorJson };
        prepararDefiniciones(datos);
        return datos;
      })
      .catch(() => {
        promesaDefiniciones = null;
        return null;
      });
    return promesaDefiniciones;
  }
  if (!definiciones) cargar().catch(() => {});
  else prepararDefiniciones(definiciones);

  /** Contexto único: las llamadas repetidas a activar() no crean otro. */
  function activar() {
    if (mezclador.config.mudo) return null;
    if (!ctx && !contextoCerrado) {
      const Constructor = opciones.AudioContext ?? contextoPorOmision();
      if (!Constructor) return null;
      try { ctx = new Constructor(); fabricado++; } catch { return null; }
      sintetizador = crearSintetizador({ ctx, semilla });
      const configuracion = mezclador.estado();
      mezclador = crearMezclador(ctx, definiciones?.mezclador ?? {}, { storage, configuracion });
    }
    if (ctx?.state === 'suspended' && !pausado) {
      try { const r = ctx.resume?.(); if (r && typeof r.catch === 'function') r.catch(() => {}); } catch { /* nada */ }
    }
    if (!definiciones) cargar().catch(() => {});
    return ctx;
  }
  const audio = activar;

  function sintesisDeRespaldo(archivo) {
    const def = gestorSonidos?.definicion(archivo) ?? null;
    const musical = /^MUS-/.test(archivo.split('/').pop() ?? '');
    return sintetizador?.tono({
      frecuencia: musical ? 220 : 330, duracion: Math.min(0.6, def?.duracion ?? 0.2),
      ganancia: 0.35, tipo: 'triangle', adsr: { ataque: 0.01, decaimiento: 0.05, sosten: 0.5, liberacion: 0.12 },
    }) ?? null;
  }

  function cargarBuffer(archivo) {
    if (cache.has(archivo)) return cache.get(archivo);
    const inyectado = buffersInyectados.get(archivo);
    let promesa;
    if (inyectado) promesa = Promise.resolve(inyectado);
    else if (ctx && fetchFn) promesa = fetchFn(urlDe(archivo))
      .then(r => { if (!r || r.ok === false) throw new Error('WAV no disponible'); return r.arrayBuffer(); })
      .then(ab => ctx.decodeAudioData ? ctx.decodeAudioData(ab) : Promise.reject(new Error('sin decodificador')))
      .catch(() => sintesisDeRespaldo(archivo));
    else promesa = Promise.resolve(sintesisDeRespaldo(archivo));
    cache.set(archivo, promesa);
    promesa.then(b => { if (b) listos.set(archivo, b); else cache.delete(archivo); }).catch(() => cache.delete(archivo));
    return promesa;
  }

  function detenerVoz(voz, forzar = false) {
    if (!voz || voz.detenida) return;
    voz.detenida = true;
    try { voz.fuente?.stop?.(ctx?.currentTime ?? 0); } catch { /* ya terminó */ }
    try { voz.fuente?.disconnect?.(); } catch { /* nada */ }
    activas.delete(voz);
    if (voz.id && bucles.get(voz.id)?.voz === voz) bucles.delete(voz.id);
    void forzar;
  }

  function iniciarVoz({ id, archivo, canal, prioridad = 2, ganancia = 0.5, duracion = 0.2, bucle = false, x = 120, volumen = 1, clave = null }) {
    if (!ctx || pausado || mezclador.config.mudo || !mezclador.ganancia(canal)) return null;
    const buffer = listos.get(archivo);
    if (!buffer) return null;
    let descartada = null;
    if (activas.size >= (opciones.maxVoces ?? mezclador.limites.maxVoces ?? 24)) {
      descartada = vozDescartable([...activas], prioridad, opciones.maxVoces ?? mezclador.limites.maxVoces ?? 24);
      if (!descartada) { descartes++; return null; }
    }
    if (descartada) { detenerVoz(descartada, true); descartes++; }
    const fuente = ctx.createBufferSource?.();
    const nodoGanancia = ctx.createGain?.();
    if (!fuente || !nodoGanancia) return null;
    fuente.buffer = buffer;
    fuente.loop = bucle === true;
    const t = ctx.currentTime ?? 0;
    const variacion = 1 + (aleatorio() * 2 - 1) * 0.04;
    if (fuente.playbackRate) fuente.playbackRate.value = variacion;
    nodoGanancia.gain.value = Math.min(1, ganancia * volumen * mezclador.ganancia(canal) * (1 + (aleatorio() * 2 - 1) * 0.06));
    fuente.connect(nodoGanancia);
    espacial.aplicar(ctx, nodoGanancia, mezclador.entrada(canal), x);
    try { fuente.start(t); } catch { return null; }
    if (!bucle) { try { fuente.stop(t + Math.max(0.02, duracion)); } catch { /* nada */ } }
    const voz = { id, clave, archivo, canal, prioridad, inicio: contadorVoz++, fuente, ganancia: nodoGanancia, bucle, fin: bucle ? Infinity : t + duracion, detenida: false };
    activas.add(voz);
    fuente.onended = () => {
      activas.delete(voz);
      if (voz.id && bucles.get(voz.id)?.voz === voz) bucles.delete(voz.id);
    };
    return voz;
  }

  function definicionDeEfecto(id) {
    return gestorSonidos?.definicion(id) ?? null;
  }

  /** API compatible: `reproducir('disparo', j.eventos, { x })`. No devuelve Promesa; la primera vez puede cargar en diferido. */
  function reproducir(evento, eventosDelPaso = null, opcionesVoz = {}) {
    if (!gestorSonidos || mezclador.config.mudo || pausado) return false;
    const ids = Array.isArray(eventosDelPaso)
      ? (evento === 'disparo' && eventosDelPaso.some(e => typeof e === 'string' && e.startsWith('arma:')) ? [] : gestorSonidos.resolverPasada(evento, eventosDelPaso))
      : [gestorSonidos.resolver(evento)].filter(Boolean);
    let sonado = false;
    for (const id of ids) {
      const def = definicionDeEfecto(id);
      if (!def) continue;
      const ahoraMs = ahora();
      if (!def.bucle && id !== 'weapon-basic' && ahoraMs - (ultimo.get(id) ?? -1e9) < (mezclador.limites.antiRepeticionMs ?? 40)) continue;
      ultimo.set(id, ahoraMs);
      const bucle = opcionesVoz.bucle ?? def.bucle;
      if (listos.has(def.archivo)) {
        if (iniciarVoz({ id, archivo: def.archivo, canal: def.canal, prioridad: def.prioridad, ganancia: def.ganancia, duracion: def.duracion, bucle, x: opcionesVoz.x ?? 120, volumen: opcionesVoz.volumen ?? 1 })) sonado = true;
      } else {
        cargarBuffer(def.archivo).then(() => {
          if (!pausado && !mezclador.config.mudo) iniciarVoz({ id, archivo: def.archivo, canal: def.canal, prioridad: def.prioridad, ganancia: def.ganancia, duracion: def.duracion, bucle, x: opcionesVoz.x ?? 120, volumen: opcionesVoz.volumen ?? 1 });
        }).catch(() => {});
      }
    }
    return sonado;
  }

  async function reproducirAsync(evento, eventosDelPaso = null, opcionesVoz = {}) {
    if (!gestorSonidos) await cargar();
    const id = gestorSonidos?.resolver(evento);
    if (!id) return false;
    const def = definicionDeEfecto(id);
    if (!def) return false;
    const buffer = await cargarBuffer(def.archivo);
    if (!buffer) return false;
    return !!iniciarVoz({ id, archivo: def.archivo, canal: def.canal, prioridad: def.prioridad, ganancia: def.ganancia, duracion: def.duracion, bucle: opcionesVoz.bucle ?? def.bucle, x: opcionesVoz.x ?? 120, volumen: opcionesVoz.volumen ?? 1 });
  }

  function pistaDeMusica(id) {
    return definiciones?.musica?.pistas?.find(p => p.id === id) ?? null;
  }
  function iniciarBucle(id, opcionesVoz = {}) {
    if (!ctx || bucles.has(id)) return false;
    const pista = pistaDeMusica(id);
    if (!pista) return false;
    if (!listos.has(pista.archivo)) {
      cargarBuffer(pista.archivo).then(() => { if (!pausado && !bucles.has(id)) iniciarBucle(id, opcionesVoz); }).catch(() => {});
      return false;
    }
    const voz = iniciarVoz({ id, archivo: pista.archivo, canal: 'musica', prioridad: 2, ganancia: pista.ganancia ?? 0.4, duracion: pista.duracion ?? 30, bucle: pista.bucle !== false, x: 120, volumen: opcionesVoz.ganancia ?? 1, clave: 'musica' });
    if (!voz) return false;
    bucles.set(id, { voz, capa: opcionesVoz.capa ?? 'base' });
    return true;
  }
  function detenerBucle(id, fundido = 0.25) {
    const entrada = bucles.get(id);
    if (!entrada) return false;
    const t = ctx?.currentTime ?? 0;
    try {
      entrada.voz.ganancia?.gain?.setValueAtTime?.(entrada.voz.ganancia.gain.value, t);
      entrada.voz.ganancia?.gain?.linearRampToValueAtTime?.(0, t + Math.max(0.01, fundido));
      entrada.voz.fuente?.stop?.(t + Math.max(0.01, fundido));
    } catch { /* nada */ }
    activas.delete(entrada.voz);
    bucles.delete(id);
    return true;
  }
  function fundirMusica(saliente, entrante, duracion = 0.65) {
    iniciarBucle(entrante, { capa: 'base' });
    return detenerBucle(saliente, duracion);
  }
  function cambiarCapa(id, capa, duracion = 0.25) {
    const entrada = bucles.get(id);
    if (!entrada) return false;
    entrada.capa = capa;
    const t = ctx?.currentTime ?? 0, g = entrada.voz.ganancia?.gain;
    if (g) {
      const actual = g.value ?? 0.4;
      g.setValueAtTime?.(actual, t);
      g.linearRampToValueAtTime?.(Math.min(0.7, actual * (capa === 'critica' ? 1.18 : 1)), t + Math.max(0.01, duracion));
    }
    return true;
  }

  function musicaA(estado, contexto = {}) {
    if (!ctx || !musica) return false;
    return musica.cambiar(estado, contexto);
  }
  function detenerTodo(incluirBucles = true) {
    for (const voz of [...activas]) if (incluirBucles || !voz.bucle) detenerVoz(voz, true);
    if (incluirBucles) bucles.clear();
  }

  function pausar() {
    if (pausado) return false;
    pausado = true;
    musica?.pausar();
    detenerTodo(false);
    try { ctx?.suspend?.(); } catch { /* nada */ }
    return true;
  }
  function reanudar() {
    if (!pausado) return false;
    pausado = false;
    try { ctx?.resume?.(); } catch { /* nada */ }
    musica?.reanudar();
    return true;
  }
  function alternar() {
    const nuevo = !mezclador.config.mudo;
    mezclador.setMudo(nuevo);
    if (nuevo) { detenerTodo(); try { ctx?.suspend?.(); } catch { /* nada */ } }
    else if (!pausado) { try { ctx?.resume?.(); } catch { /* nada */ } }
    return nuevo;
  }
  function cerrar() {
    detenerTodo(true);
    musica?.detener(0);
    try { ctx?.close?.(); } catch { /* nada */ }
    ctx = null; sintetizador = null; contextoCerrado = false;
    pausado = false; pistasSuspendidas = false;
    cache.clear(); listos.clear(); ultimo.clear();
    return true;
  }

  function configurar(cambios = {}) {
    let bien = true;
    for (const [id, valor] of Object.entries(cambios)) {
      if (id === 'mudo') bien = mezclador.setMudo(valor) && bien;
      else if (id === 'volumen' && valor && typeof valor === 'object') for (const [canal, v] of Object.entries(valor)) bien = mezclador.setVolumen(canal, v) && bien;
      else if (id === 'silencio' && valor && typeof valor === 'object') for (const [canal, v] of Object.entries(valor)) bien = mezclador.setSilencio(canal, v) && bien;
      else if (id === 'ganancia' && valor && typeof valor === 'object') for (const [canal, v] of Object.entries(valor)) bien = mezclador.setGanancia(canal, v) && bien;
      else if (id === 'prioridad' && valor && typeof valor === 'object') for (const [canal, v] of Object.entries(valor)) bien = mezclador.setPrioridad(canal, v) && bien;
      else bien = false;
    }
    return bien;
  }

  /** Coste de mezclar N voces, medido sin tocar el AudioContext (para la prueba de navegador). */
  function medirMezcla(iteraciones = 200, numeroVoces = 16) {
    const tiempos = [], n = Math.max(1, Math.min(10000, Math.round(iteraciones)));
    for (let k = 0; k < n; k++) {
      const t0 = ahora();
      let suma = 0;
      for (let i = 0; i < numeroVoces; i++) {
        const canal = mezclador.ganancia(['musica', 'armamento', 'explosiones', 'motores', 'ambiente', 'interfaz', 'habilidades', 'jefes', 'eventos'][i % 9]);
        const pan = espacial.panDe((i * 31) % 241);
        suma += canal * (1 - Math.abs(pan) * 0.15);
      }
      tiempos.push(ahora() - t0);
      void suma;
    }
    const orden = [...tiempos].sort((a, b) => a - b);
    return {
      iteraciones: n, voces: numeroVoces,
      promedioMs: +(tiempos.reduce((a, b) => a + b, 0) / n).toFixed(4),
      p95Ms: +orden[Math.floor((n - 1) * 0.95)].toFixed(4),
      maxMs: +orden[n - 1].toFixed(4),
    };
  }

  return {
    activar, reproducir, reproducirAsync, alternar, cerrar, pausar, reanudar,
    cargar, precargar: async ids => {
      if (!gestorSonidos) await cargar();
      const seleccion = Array.isArray(ids) ? ids : (gestorSonidos?.canon ?? []).map(e => e.id);
      let n = 0;
      for (const id of seleccion) {
        const def = definicionDeEfecto(id);
        if (def && await cargarBuffer(def.archivo)) n++;
      }
      return n;
    },
    cargarBuffer,
    musica: musicaA,
    suspenderMusica: () => musica?.pausar() ?? false,
    reanudarMusica: () => musica?.reanudar() ?? false,
    volverMusica: () => musica?.volver() ?? false,
    detenerMusica: (fundido = 0.25) => musica?.detener(fundido) ?? false,
    mutable: () => mezclador.config.mudo,
    get mudo() { return mezclador.config.mudo; },
    get pausado() { return pausado; },
    configurar,
    volumen: (canal, v) => mezclador.setVolumen(canal, v),
    silenciar: (canal, v) => mezclador.setSilencio(canal, v),
    ganancia: (canal, v) => mezclador.setGanancia(canal, v),
    prioridad: (canal, v) => mezclador.setPrioridad(canal, v),
    configuracion: () => mezclador.estado(),
    restablecer: () => mezclador.restablecer(),
    limites: () => ({ ...mezclador.limites }),
    medirMezcla,
    panDe: x => espacial.panDe(x),
    definiciones: () => definiciones,
    gestor: () => gestorSonidos,
    estado: () => ({
      contextosFabricados: fabricado, contexto: ctx?.state ?? null, pausado, pistasSuspendidas,
      definicionesCargadas: !!definiciones, efectos: gestorSonidos?.ids.length ?? 0,
      vocesActivas: activas.size, bucles: [...bucles.keys()], descartes,
      buffersEnCache: cache.size, musica: musica?.estado() ?? null,
      configuracion: mezclador.estado(),
    }),
  };
}

export const crearAudio17 = crearMotorAudio;
export default crearMotorAudio;
