// LH Piloto: desbloqueos centralizados y persistencia versionada (etapa 15). Sin DOM: el almacén se inyecta para poder probarlo en Node.
// El perfil v2 convive con las claves v1 de récord/nivel/opciones: migran sin borrar nada y unos datos corruptos no impiden arrancar.
import { AVIONES15, IDS_AVIONES } from './aviones.js';

export const PERFIL_VERSION = 2;
export const CLAVE_PERFIL = 'solh.games.v2.piloto.perfil';
export const CLAVES_V1 = {
  record: 'solh.games.v1.piloto.best', nivel: 'solh.games.v1.piloto.level', mudo: 'solh.games.v1.piloto.mute',
  graficos: 'solh.games.v1.piloto.graphics', contraste: 'solh.games.v1.piloto.contrast', calidad: 'solh.games.v1.piloto.quality',
  vibracion: 'solh.games.v1.piloto.shake', reducidos: 'solh.games.v1.piloto.reduced', premios: 'solh.games.v1.piloto.powerups',
};

// Un valor numérico fuera de rango se ajusta al límite (no se descarta progreso); un valor no numérico usa el por omisión.
const entero = (v, min, max, porOmision) => {
  const n = Number(v);
  return v !== null && v !== '' && Number.isFinite(n) ? Math.max(min, Math.min(max, Math.round(n))) : porOmision;
};
const lista = (v, permitidos, porOmision) => Array.isArray(v) ? [...new Set(v.filter(x => permitidos.includes(x)))] : [...porOmision];

export function perfilVacio() {
  return {
    version: PERFIL_VERSION, desbloqueados: ['lh-classic'], seleccionado: 'lh-classic',
    campana: { nivelMax: 1, capitulos: [], continuaciones: 0 },
    record: 0, logros: [], estadisticas: { porAvion: {}, niveles: 0, derrotas: 0 },
    // C pertenece al alto contraste desde la etapa 1: la propuesta del pedido se cambia a E, sin tocar el rizo (X/Shift/K).
    controles: { habilidad: 'e' }, opciones: {}, eventos: [],
  };
}

/** Normaliza cualquier perfil (v2, v1 o corrupto) sin eliminar progreso reconocible. */
export function migrar(datos = {}, v1 = {}) {
  const p = perfilVacio();
  const d = datos && typeof datos === 'object' && !Array.isArray(datos) ? datos : {};
  p.desbloqueados = lista(d.desbloqueados, IDS_AVIONES, ['lh-classic']);
  if (!p.desbloqueados.includes('lh-classic')) p.desbloqueados.unshift('lh-classic');
  p.seleccionado = IDS_AVIONES.includes(d.seleccionado) && p.desbloqueados.includes(d.seleccionado) ? d.seleccionado : 'lh-classic';
  const c = d.campana && typeof d.campana === 'object' ? d.campana : {};
  p.campana.nivelMax = Math.max(1, entero(c.nivelMax, 1, 20, entero(v1.nivel, 1, 20, 1)));
  p.campana.capitulos = Array.isArray(c.capitulos) ? [...new Set(c.capitulos.filter(x => entero(x, 1, 4, 0) > 0))] : [];
  p.campana.continuaciones = entero(c.continuaciones, 0, 9999, 0);
  p.record = entero(d.record, 0, 99_999_999, entero(v1.record, 0, 99_999_999, 0));
  p.logros = Array.isArray(d.logros) ? d.logros.filter(x => typeof x === 'string').slice(0, 200) : [];
  const e = d.estadisticas && typeof d.estadisticas === 'object' ? d.estadisticas : {};
  p.estadisticas = {
    porAvion: e.porAvion && typeof e.porAvion === 'object' ? Object.fromEntries(IDS_AVIONES.filter(id => Number.isFinite(e.porAvion[id])).map(id => [id, entero(e.porAvion[id], 0, 1e9, 0)])) : {},
    niveles: entero(e.niveles, 0, 1e6, 0), derrotas: entero(e.derrotas, 0, 1e6, 0),
  };
  p.controles = { habilidad: d.controles?.habilidad === 'c' ? 'e' : 'e' }; // C sigue siendo alto contraste; migración sin perder controles.
  p.opciones = d.opciones && typeof d.opciones === 'object' ? d.opciones : {};
  p.eventos = Array.isArray(d.eventos) ? d.eventos.filter(x => x && typeof x.tipo === 'string').slice(-50) : [];
  return p;
}

/** Lee el perfil desde un almacén con `getItem`/`setItem`. Nunca lanza: si falla, devuelve un perfil limpio que conserva las claves v1. */
export function leerPerfil(almacen = globalThis.localStorage) {
  let raw = null, v1 = {};
  try {
    for (const [k, clave] of Object.entries(CLAVES_V1)) v1[k] = almacen?.getItem(clave);
    raw = almacen?.getItem(CLAVE_PERFIL);
  } catch { /* sin almacenamiento */ }
  let datos = null;
  try { datos = raw ? JSON.parse(raw) : null; } catch { datos = null; }
  return migrar(datos, v1);
}

/** Escribe el perfil. Los datos v1 NO se tocan: siguen sirviendo de respaldo si el nuevo esquema se corrompe. */
export function guardarPerfil(perfil, almacen = globalThis.localStorage) {
  const p = migrar(perfil);
  try { almacen?.setItem(CLAVE_PERFIL, JSON.stringify(p)); } catch { /* sin almacenamiento: solo en memoria */ }
  return p;
}

/** ¿La condición de desbloqueo se cumple con este evento? Las condiciones futuras se añaden aquí, sin tocar el motor. */
export function condicionCumplida(cond, evento, perfil) {
  if (!cond || !evento) return false;
  if (cond.tipo === 'inicio') return true;
  if (cond.tipo === 'nivel') return evento.tipo === 'nivel' && evento.nivel >= cond.nivel;
  if (cond.tipo === 'jefe') return evento.tipo === 'jefe' && evento.id === cond.id && evento.nivel === cond.nivel;
  if (cond.tipo === 'capitulo') return evento.tipo === 'capitulo' && evento.capitulo === cond.capitulo;
  if (cond.tipo === 'campaña') return evento.tipo === 'campaña'
    && (!cond.sinContinuaciones || evento.continuaciones === 0)
    && (!cond.sinAsistencias || (evento.asistencias ?? 0) === 0);
  return false;
}

/**
 * Aplica un evento al perfil y devuelve `{ perfil, nuevos }` con los ids recién desbloqueados. No duplica recompensas ni muta el perfil de entrada.
 * Eventos: nivel, jefe, capitulo, campaña, continuacion, derrota y jugador (estadísticas de uso).
 */
export function aplicarEvento(perfil, evento) {
  const p = migrar(perfil), nuevos = [];
  if (!evento || typeof evento.tipo !== 'string') return { perfil: p, nuevos };
  const e = { ...evento, paso: Date.now() };
  if (evento.tipo === 'nivel') {
    p.campana.nivelMax = Math.max(p.campana.nivelMax, entero(evento.nivel, 1, 20, 1));
    p.estadisticas.niveles++;
  } else if (evento.tipo === 'jefe') {
    const cap = entero(evento.nivel, 1, 20, 0);
    if (cap && !p.campana.capitulos.includes(Math.ceil(cap / 5))) p.campana.capitulos.push(Math.ceil(cap / 5));
  } else if (evento.tipo === 'capitulo') {
    const cap = entero(evento.capitulo, 1, 4, 0);
    if (cap && !p.campana.capitulos.includes(cap)) p.campana.capitulos.push(cap);
  } else if (evento.tipo === 'continuacion') {
    p.campana.continuaciones++;
  } else if (evento.tipo === 'derrota') {
    p.estadisticas.derrotas++;
  } else if (evento.tipo === 'jugador') {
    const id = IDS_AVIONES.includes(evento.id) ? evento.id : null;
    if (id) p.estadisticas.porAvion[id] = (p.estadisticas.porAvion[id] ?? 0) + 1;
  }
  for (const [id, def] of Object.entries(AVIONES15)) {
    if (!p.desbloqueados.includes(id) && condicionCumplida(def.desbloqueo, evento, p)) { p.desbloqueados.push(id); nuevos.push(id); }
  }
  p.eventos = [...p.eventos, e].slice(-50);
  return { perfil: p, nuevos };
}

/** Aplica varios eventos de una sola vez (por ejemplo, los que ocurrieron en un paso). */
export function aplicarEventos(perfil, eventos) {
  let p = migrar(perfil); const nuevos = [];
  for (const ev of eventos) {
    const r = aplicarEvento(p, ev);
    p = r.perfil; nuevos.push(...r.nuevos);
  }
  return { perfil: p, nuevos };
}

/** Selecciona una aeronave ya desbloqueada; devuelve el perfil sin cambios si no está disponible. */
export function seleccionarAvion(perfil, id) {
  const p = migrar(perfil);
  if (!IDS_AVIONES.includes(id) || !p.desbloqueados.includes(id)) return p;
  p.seleccionado = id;
  return p;
}

/** Texto de la condición pendiente para la interfaz provisional de selección. */
export function textoDesbloqueo(def) {
  const c = def?.desbloqueo;
  if (!c || c.tipo === 'inicio') return 'Disponible desde el inicio';
  if (c.tipo === 'jefe') return `Derrota a ${({ 'b01-poseidon': 'Poseidón', 'b02-coloso': 'Coloso', 'b03-anubis': 'Anubis', 'b04-omega': 'Omega' })[c.id] ?? 'los jefes'} (nivel ${c.nivel})`;
  if (c.tipo === 'nivel') return `Llega al nivel ${c.nivel}`;
  if (c.tipo === 'capitulo') return `Termina el capítulo ${c.capitulo}`;
  if (c.tipo === 'campaña') return 'Completa la campaña sin continuaciones ni asistencias';
  return 'Condición no disponible';
}
