// Persistencia de la interfaz (etapa 16): esquema propio v1, migración desde las claves v1 y el perfil v2,
// tolerancia a JSON roto e importación/exportación validada. Sin DOM y sin eval: los datos nunca se ejecutan.
import { CLAVES_V1, PERFIL_VERSION, migrar as migrarPerfil, leerPerfil as leerPerfilV2 } from '../desbloqueos.js';
import { IDS_AVIONES } from '../aviones.js';
import { AJUSTES_POR_OMISION, MODOS, CATEGORIAS_MEDALLAS, LOGROS, ULTIMO_NIVEL } from './datos.js';

export const ESQUEMA = 1;
export const FORMATO = 'lh-piloto-interfaz';
export const CLAVE_ESTADO = 'solh.games.v1.piloto.interfaz';
/** Un perfil de 20 niveles cabe con holgura en 200 KB; importaciones más grandes se rechazan sin analizarlas. */
export const LIMITE_BYTES = 200_000;

const DIFICULTADES = ['normal', 'experto'];
const CLAVES_ESTADISTICA = ['partidasIniciadas', 'partidasCompletadas', 'tiempoJuego', 'enemigos', 'jefes', 'minijefes', 'disparos', 'impactos', 'rizos', 'habilidades', 'premios', 'mejorPuntuacion', 'puntosTotales', 'derrotas', 'continuaciones'];
const MAX_NUMERO = 99_999_999;
const Tiempo = globalThis.TextEncoder ? texto => new TextEncoder().encode(texto).length : texto => texto.length;

const entero = (v, min, max, porOmision) => {
  const n = Number(v);
  return v !== null && v !== undefined && v !== '' && Number.isFinite(n) ? Math.max(min, Math.min(max, Math.round(n))) : porOmision;
};
const decimal = (v, min, max, porOmision) => {
  const n = Number(v);
  return v !== null && v !== undefined && v !== '' && Number.isFinite(n) ? Math.max(min, Math.min(max, n)) : porOmision;
};
const booleano = (v, porOmision) => typeof v === 'boolean' ? v : (v === '1' || v === '0' ? v === '1' : porOmision);
const texto = (v, porOmision, max = 80) => typeof v === 'string' ? v.slice(0, max) : porOmision;
const deLista = (v, permitidos, porOmision) => (permitidos instanceof Set ? permitidos.has(v) : permitidos.includes(v)) ? v : porOmision;
const ids = new Set([...LOGROS.map(l => l.id)]);
const categorias = new Set(CATEGORIAS_MEDALLAS.map(c => c.id));
const modos = new Set(MODOS.map(m => m.id));

/** Lista acotada de cadenas, sin duplicados y sin objetos: lo único que se admite son identificadores conocidos. */
function lista(v, permitidos, max = 30) {
  if (!Array.isArray(v)) return [];
  const salida = [];
  const aceptado = x => {
    if (!permitidos) return true;
    if (permitidos instanceof Set) return permitidos.has(x);
    if (Array.isArray(permitidos)) return permitidos.includes(x);
    return typeof permitidos === 'function' ? permitidos(x) : true;
  };
  for (const x of v) if (typeof x === 'string' && aceptado(x) && !salida.includes(x)) salida.push(x);
  return salida.slice(0, max);
}

function fecha(v) {
  if (typeof v !== 'string' || !/^\d{4}-\d{2}-\d{2}T/.test(v)) return null;
  const d = new Date(v);
  return Number.isFinite(d.getTime()) ? d.toISOString() : null;
}

/** Estado inicial: todos los campos que se persistirán, con tipos simples y sin referencias al DOM. */
export function estadoVacio() {
  return {
    formato: FORMATO, version: ESQUEMA,
    ajustes: {
      graficos: { ...AJUSTES_POR_OMISION.graficos },
      audio: { ...AJUSTES_POR_OMISION.audio },
      controles: { ...AJUSTES_POR_OMISION.controles },
      accesibilidad: { ...AJUSTES_POR_OMISION.accesibilidad },
    },
    progreso: { nivelMax: 1, completados: [], capitulos: [], victoria: false, seleccion: 'lh-classic' },
    flota: { desbloqueados: ['lh-classic'], seleccionado: 'lh-classic' },
    logros: {}, medallas: {}, recordes: [],
    estadisticas: Object.fromEntries(CLAVES_ESTADISTICA.map(k => [k, 0])),
    porAvion: {}, jefesDerrotados: [], legado: {},
  };
}

/** Normaliza un objeto cualquiera: descarta prototipos, funciones y campos desconocidos; conserva lo reconocible. */
export function normalizar(datos = {}, { v1 = {}, perfil = null } = {}) {
  const e = estadoVacio(), d = datos && typeof datos === 'object' && !Array.isArray(datos) ? datos : {};
  const a = d.ajustes && typeof d.ajustes === 'object' ? d.ajustes : {};
  const g = a.graficos && typeof a.graficos === 'object' ? a.graficos : {};
  // Claves v1: se leen como respaldo, nunca se sobrescriben ni se borran.
  const v1Graficos = deLista(v1.graficos, ['clasico', 'mejorado'], 'mejorado');
  e.ajustes.graficos = {
    modo: deLista(g.modo, ['clasico', 'mejorado'], v1Graficos),
    escala: entero(g.escala, 1, 2, v1Graficos === 'clasico' ? 1 : 2),
    calidad: deLista(g.calidad, ['bajo', 'medio', 'alto', 'ultra'], deLista(v1.calidad, ['bajo', 'medio', 'alto', 'ultra'], 'medio')),
    particulas: booleano(g.particulas, true), sombras: booleano(g.sombras, true),
    iluminacion: booleano(g.iluminacion, false), reflejos: booleano(g.reflejos, false),
    lluvia: booleano(g.lluvia, true), tormentas: booleano(g.tormentas, true),
    vibracion: booleano(g.vibracion, v1.vibracion === undefined ? true : booleano(v1.vibracion, true)),
    fps: booleano(g.fps, false),
  };
  const au = a.audio && typeof a.audio === 'object' ? a.audio : {};
  const v1Mudo = v1.mudo === '1' || v1.mudo === true;
  e.ajustes.audio = {
    general: decimal(au.general, 0, 1, 0.8), musica: decimal(au.musica, 0, 1, 0.7),
    efectos: decimal(au.efectos, 0, 1, 0.9), ambiente: decimal(au.ambiente, 0, 1, 0.6),
    interfaz: decimal(au.interfaz, 0, 1, 0.7), mudo: booleano(au.mudo, v1Mudo),
  };
  const c = a.controles && typeof a.controles === 'object' ? a.controles : {};
  for (const [k, v] of Object.entries(AJUSTES_POR_OMISION.controles)) e.ajustes.controles[k] = texto(c[k], v, 24);
  if (perfil?.controles?.habilidad === 'c') e.ajustes.controles.habilidad = 'e'; // C es alto contraste desde la etapa 1.
  const ac = a.accesibilidad && typeof a.accesibilidad === 'object' ? a.accesibilidad : {};
  e.ajustes.accesibilidad = {
    focoVisible: booleano(ac.focoVisible, true), reducirMovimiento: booleano(ac.reducirMovimiento, false),
    sinDestellos: booleano(ac.sinDestellos, false), sinVibracion: booleano(ac.sinVibracion, false),
    altoContraste: booleano(ac.altoContraste, v1.contraste === '1'),
  };

  const pr = d.progreso && typeof d.progreso === 'object' ? d.progreso : {};
  const p2 = perfil && typeof perfil === 'object' ? migrarPerfil(perfil, v1) : null;
  const capitulosPerfil = p2?.campana?.capitulos ?? [];
  e.progreso = {
    nivelMax: Math.max(entero(pr.nivelMax, 1, ULTIMO_NIVEL, 1), entero(v1.nivel, 1, ULTIMO_NIVEL, 1), p2?.campana?.nivelMax ?? 1),
    completados: [...new Set([...lista(pr.completados, null, ULTIMO_NIVEL).map(x => entero(x, 1, ULTIMO_NIVEL, 0)), ...capitulosPerfil.flatMap(cap => Array.from({ length: 5 }, (_, i) => (cap - 1) * 5 + i + 1))].filter(n => n >= 1))].sort((x, y) => x - y).slice(0, ULTIMO_NIVEL),
    capitulos: [...new Set([...lista(pr.capitulos, null, 4).map(x => entero(x, 1, 4, 0)), ...capitulosPerfil].filter(x => x >= 1))].sort((x, y) => x - y).slice(0, 4),
    victoria: booleano(pr.victoria, false),
    seleccion: deLista(pr.seleccion, IDS_AVIONES, 'lh-classic'),
  };
  const fl = d.flota && typeof d.flota === 'object' ? d.flota : {};
  const desbloqueados = lista(fl.desbloqueados, new Set(IDS_AVIONES), IDS_AVIONES.length).length
    ? lista(fl.desbloqueados, new Set(IDS_AVIONES), IDS_AVIONES.length)
    : lista(p2?.desbloqueados, new Set(IDS_AVIONES), IDS_AVIONES.length);
  if (!desbloqueados.includes('lh-classic')) desbloqueados.unshift('lh-classic');
  e.flota = {
    desbloqueados,
    seleccionado: deLista(fl.seleccionado, IDS_AVIONES, deLista(p2?.seleccionado, desbloqueados, 'lh-classic')),
  };

  const lo = d.logros && typeof d.logros === 'object' ? d.logros : {};
  for (const def of LOGROS) {
    const x = lo[def.id];
    if (!x || typeof x !== 'object') continue;
    e.logros[def.id] = { id: def.id, progreso: decimal(x.progreso, 0, 1, 0), fecha: fecha(x.fecha) };
  }
  for (const id of lista(p2?.logros, ids, LOGROS.length)) if (!e.logros[id]) e.logros[id] = { id, progreso: 1, fecha: null };

  const me = d.medallas && typeof d.medallas === 'object' ? d.medallas : {};
  for (let n = 1; n <= ULTIMO_NIVEL; n++) {
    const ganadas = lista(me[n], null, 20).filter(x => categorias.has(x) || ids.has(x));
    if (ganadas.length) e.medallas[n] = ganadas;
  }

  if (Array.isArray(d.recordes)) {
    for (const r of d.recordes.slice(0, 100)) {
      if (!r || typeof r !== 'object') continue;
      const avion = deLista(r.avion, IDS_AVIONES, 'lh-classic');
      const modo = deLista(r.modo, modos, 'campaña');
      const puntos = entero(r.puntos, 0, MAX_NUMERO, 0);
      if (!puntos) continue;
      e.recordes.push({
        id: texto(r.id, `r${e.recordes.length + 1}`, 80), nivel: entero(r.nivel, 1, ULTIMO_NIVEL, 1),
        avion, modo, fecha: fecha(r.fecha) ?? new Date(0).toISOString(),
        dificultad: deLista(r.dificultad, DIFICULTADES, 'normal'), puntos,
        nivelAlcanzado: entero(r.nivelAlcanzado, 1, ULTIMO_NIVEL, entero(r.nivel, 1, ULTIMO_NIVEL, 1)),
      });
    }
  }
  // Récord general antiguo: se conserva como récord de campaña, sin mezclarlo con otros modos.
  const recordV1 = entero(v1.record, 0, MAX_NUMERO, 0), recordP2 = entero(p2?.record, 0, MAX_NUMERO, 0);
  const mejor = Math.max(recordV1, recordP2);
  if (mejor > 0 && !e.recordes.some(r => r.puntos === mejor && r.modo === 'campaña')) {
    e.recordes.push({ id: 'legacy-v1', nivel: 1, avion: 'lh-classic', modo: 'campaña', fecha: new Date(0).toISOString(), dificultad: 'normal', puntos: mejor, nivelAlcanzado: e.progreso.nivelMax });
  }

  const es = d.estadisticas && typeof d.estadisticas === 'object' ? d.estadisticas : {};
  for (const k of CLAVES_ESTADISTICA) e.estadisticas[k] = entero(es[k], 0, MAX_NUMERO, 0);
  e.estadisticas.mejorPuntuacion = Math.max(e.estadisticas.mejorPuntuacion, mejor);
  e.estadisticas.enemigos = Math.max(e.estadisticas.enemigos, entero(p2?.estadisticas?.niveles, 0, MAX_NUMERO, 0) * 0); // no inventar enemigos
  e.estadisticas.derrotas = Math.max(e.estadisticas.derrotas, entero(p2?.estadisticas?.derrotas, 0, MAX_NUMERO, 0));
  const pa = es.porAvion && typeof es.porAvion === 'object' ? es.porAvion : (p2?.estadisticas?.porAvion ?? {});
  for (const id of IDS_AVIONES) e.porAvion[id] = entero(pa[id], 0, MAX_NUMERO, 0);
  e.jefesDerrotados = lista(d.jefesDerrotados, new Set(['b01-poseidon', 'b02-coloso', 'b03-anubis', 'b04-omega']), 8);
  if (d.legado && typeof d.legado === 'object' && Object.keys(d.legado).length <= 20) {
    for (const [k, v] of Object.entries(d.legado)) if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') e.legado[k.slice(0, 40)] = v;
  }
  return e;
}

/** Alias explícito: la migración es la normalización con los datos v1 y el perfil v2 disponibles. */
export const migrar = normalizar;

/** Lee el estado desde un almacén tipo localStorage. Nunca lanza: un JSON roto se migra desde las claves v1. */
export function leerEstado(almacen = globalThis.localStorage) {
  let raw = null, v1 = {}, perfil = null;
  try {
    for (const [k, clave] of Object.entries(CLAVES_V1)) v1[k] = almacen?.getItem(clave);
    raw = almacen?.getItem(CLAVE_ESTADO);
    perfil = leerPerfilV2(almacen);
  } catch { /* sin almacenamiento */ }
  let datos = null;
  if (raw && Tiempo(raw) <= LIMITE_BYTES) { try { datos = JSON.parse(raw); } catch { datos = null; } }
  return normalizar(datos, { v1, perfil });
}

/** Guarda el estado normalizeado. Devuelve el estado efectivamente escrito. */
export function guardarEstado(estado, almacen = globalThis.localStorage) {
  const e = normalizar(estado);
  try { almacen?.setItem(CLAVE_ESTADO, JSON.stringify(e)); } catch { /* sin almacenamiento: solo en memoria */ }
  return e;
}

/** Exportación local: JSON legible, sin functions, sin prototipos y con el formato marcado. */
export function exportarEstado(estado) {
  return JSON.stringify(normalizar(estado), null, 2);
}

/** Une dos estados sin perder progreso: máximos, uniones y el récord más alto por partida. */
export function fusionar(actual, entrante, { reemplazar = false } = {}) {
  if (reemplazar) return normalizar(entrante);
  const a = normalizar(actual), b = normalizar(entrante), salida = normalizar(a);
  salida.progreso.nivelMax = Math.max(a.progreso.nivelMax, b.progreso.nivelMax);
  salida.progreso.victoria = a.progreso.victoria || b.progreso.victoria;
  for (const k of ['completados', 'capitulos']) salida.progreso[k] = [...new Set([...a.progreso[k], ...b.progreso[k]])].sort((x, y) => x - y).slice(0, k === 'completados' ? ULTIMO_NIVEL : 4);
  salida.flota.desbloqueados = [...new Set([...a.flota.desbloqueados, ...b.flota.desbloqueados])].filter(id => IDS_AVIONES.includes(id));
  for (const id of LOGROS) {
    const x = a.logros[id.id], y = b.logros[id.id];
    if (!y) continue;
    if (!x || y.progreso > x.progreso) salida.logros[id.id] = { ...y, fecha: y.fecha ?? x?.fecha ?? null };
    else if (!x.fecha && y.fecha) salida.logros[id.id] = { ...x, fecha: y.fecha };
  }
  for (let n = 1; n <= ULTIMO_NIVEL; n++) salida.medallas[n] = [...new Set([...(a.medallas[n] ?? []), ...(b.medallas[n] ?? [])])];
  for (const k of CLAVES_ESTADISTICA) salida.estadisticas[k] = Math.max(a.estadisticas[k], b.estadisticas[k]);
  for (const id of IDS_AVIONES) salida.porAvion[id] = Math.max(a.porAvion[id], b.porAvion[id]);
  salida.jefesDerrotados = [...new Set([...a.jefesDerrotados, ...b.jefesDerrotados])];
  const porClave = new Map();
  for (const r of [...a.recordes, ...b.recordes]) {
    const clave = `${r.nivel}|${r.avion}|${r.modo}|${r.dificultad}|${r.fecha}`;
    const previo = porClave.get(clave);
    if (!previo || r.puntos > previo.puntos) porClave.set(clave, r);
  }
  salida.recordes = [...porClave.values()].slice(0, 100);
  // «No borrar sin confirmación»: los ajustes del estado actual ganan en una fusión normal.
  salida.ajustes = a.ajustes;
  for (const [k, v] of Object.entries(b.legado)) if (!(k in salida.legado)) salida.legado[k] = v;
  return salida;
}

/**
 * Importa un archivo de progreso. Sin `eval`: solo JSON.parse y normalización campo por campo.
 * Rechaza tamaños desproporcionados y formatos ajenos. Por omisión fusiona (no borra nada);
 * `reemplazar: true` exige confirmación explícita del llamador (la interfaz la pide en un diálogo).
 */
export function importarEstado(texto, { actual = estadoVacio(), almacen = null, reemplazar = false } = {}) {
  if (typeof texto !== 'string' || !texto.trim()) return { ok: false, error: 'Archivo vacío.' };
  if (Tiempo(texto) > LIMITE_BYTES) return { ok: false, error: `Archivo demasiado grande (máximo ${LIMITE_BYTES} bytes).` };
  let datos;
  try { datos = JSON.parse(texto); } catch { return { ok: false, error: 'JSON no válido.' }; }
  if (!datos || typeof datos !== 'object' || Array.isArray(datos) || datos.formato !== FORMATO) return { ok: false, error: 'Formato de progreso desconocido.' };
  if (entero(datos.version, 0, 999, -1) !== ESQUEMA) return { ok: false, error: 'Versión de progreso no compatible.' };
  const entrante = normalizar(datos);
  const estado = fusionar(actual, entrante, { reemplazar });
  if (almacen) guardarEstado(estado, almacen);
  return { ok: true, estado };
}

/** Borrado explícito: requiere confirmación; sin ella no toca el almacén. */
export function borrarEstado(almacen = globalThis.localStorage, confirmacion = false) {
  if (confirmacion !== true) return false;
  try { almacen?.removeItem(CLAVE_ESTADO); } catch { /* nada */ }
  return true;
}

