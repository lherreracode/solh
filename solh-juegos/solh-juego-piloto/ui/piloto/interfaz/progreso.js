// Reglas de progreso de la interfaz (etapa 16): bloqueos, medallas, logros y estadísticas. Todo puro y sobre datos
// que el motor registra realmente. Nunca se inventan disparos, impactos ni vidas.
import { AVIONES15, IDS_AVIONES } from '../aviones.js';
import { textoDesbloqueo } from '../desbloqueos.js';
import { MEDALLAS, LOGROS, NIVELES, ULTIMO_NIVEL, MODOS } from './datos.js';
import { normalizar } from './estado.js';

/** Estados posibles de un nivel: bloqueado, disponible o completado. El bloqueo usa el nivel máximo real leído del perfil. */
export function nivelEstado(n, progreso = {}) {
  const max = Math.max(1, Math.min(ULTIMO_NIVEL, Number(progreso.nivelMax) || 1));
  const completados = Array.isArray(progreso.completados) ? progreso.completados.map(Number) : [];
  if (!Number.isInteger(n) || n < 1 || n > ULTIMO_NIVEL) return 'bloqueado';
  if (completados.includes(n)) return 'completado';
  return n <= max ? 'disponible' : 'bloqueado';
}

export const puedeJugar = (n, progreso) => nivelEstado(n, progreso) !== 'bloqueado';

/** Un avión solo se puede seleccionar si el perfil real lo tiene desbloqueado. Sin compras. */
export const avionDesbloqueado = (id, flota = {}) => IDS_AVIONES.includes(id) && (flota.desbloqueados ?? ['lh-classic']).includes(id);

/** Texto y progreso reales de la condición de desbloqueo de una aeronave. */
export function condicionAvion(id, flota = {}, progreso = {}) {
  const def = AVIONES15[id];
  if (!def) return { texto: '', progreso: 0, desbloqueado: false };
  const desbloqueado = avionDesbloqueado(id, flota);
  const cond = def.desbloqueo;
  const capitulos = progreso.capitulos ?? [];
  let avance = desbloqueado ? 1 : 0;
  if (cond.tipo === 'jefe') avance = capitulos.includes(Math.ceil(cond.nivel / 5)) ? 1 : 0;
  else if (cond.tipo === 'nivel') avance = Math.min(1, Math.max(0, ((progreso.nivelMax ?? 1) - 1) / (cond.nivel - 1 || 1)));
  else if (cond.tipo === 'capitulo') avance = capitulos.includes(cond.capitulo) ? 1 : 0;
  else if (cond.tipo === 'campaña') avance = progreso.victoria ? 1 : 0;
  else if (cond.tipo === 'inicio') avance = 1;
  return { texto: textoDesbloqueo(def), progreso: Math.round(avance * 100), desbloqueado };
}

/** Precisión: impactos / disparos solo si el motor.registra ambos; si no, null (la interfaz muestra «—»). */
export function precisionDe(resultado = {}) {
  const disparos = Number(resultado.disparos), impactos = Number(resultado.impactos);
  if (!Number.isFinite(disparos) || !Number.isFinite(impactos) || disparos <= 0 || impactos < 0) return null;
  return Math.max(0, Math.min(1, impactos / disparos));
}

export const formatoPrecision = p => p === null || p === undefined ? '—' : `${Math.round(p * 100)} %`;

/** Comparación genérica de condiciones de medallas; los campos nulos nunca cumplen una condición. */
export function compararCondicion(cond, resultado = {}) {
  if (!cond) return true;
  if (cond.todos) return cond.todos.every(c => compararCondicion(c, resultado));
  if (cond.alguno) return cond.alguno.some(c => compararCondicion(c, resultado));
  const valor = resultado[cond.campo];
  if (valor === null || valor === undefined || typeof valor === 'boolean') return false;
  if (cond.op === '==') return valor === cond.valor;
  if (cond.op === '<=') return Number(valor) <= Number(cond.valor);
  if (cond.op === '>') return Number(valor) > Number(cond.valor);
  return Number(valor) >= Number(cond.valor);
}

/** Medallas ganadas en una misión; `definiciones` permite configurarlas por misión. */
export function medallasPara(resultado = {}, definiciones = MEDALLAS) {
  const lista = Array.isArray(definiciones) ? definiciones : definiciones?.[resultado.nivel] ?? definiciones?.default ?? MEDALLAS;
  return lista.filter(d => compararCondicion(d.condicion, resultado)).map(d => d.id);
}

/** Traduce un estado real del motor (`j`) a datos de resultados; omite lo que el motor no registra. */
export function resultadoDe(j = {}, extras = {}) {
  const stats = j.stats ?? {};
  const resultado = {
    puntos: Number(j.puntos) || 0,
    vidas: Number(j.vidas) || 0,
    nivel: Number(j.nivel) || 1,
    fase: j.fase ?? 'jugando',
    derribados: Number(stats.derribados) || 0,
    total: Number(stats.total) || 0,
    porcentaje: Number.isFinite(j.porcentaje) ? j.porcentaje : (stats.total ? Math.round((stats.derribados / stats.total) * 100) : null),
    bonus: Number(j.bonus) || 0,
    premios: Object.values(j.premiosNivel ?? {}).reduce((a, b) => a + (Number(b) || 0), 0),
    tiempo: Number(j.t) || 0,
    avion: extras.avion ?? j.avion15?.id ?? 'lh-classic',
    modo: extras.modo ?? 'campaña',
    dificultad: extras.dificultad ?? 'normal',
    fecha: extras.fecha ?? new Date().toISOString(),
  };
  // El motor no cuenta disparos ni impactos: solo se aceptan si el integrador los aporta explícitamente desde una fuente real.
  if (Number.isFinite(extras.disparos)) resultado.disparos = extras.disparos;
  if (Number.isFinite(extras.impactos)) resultado.impactos = extras.impactos;
  if (Number.isFinite(extras.componentes)) resultado.componentes = extras.componentes;
  resultado.precision = precisionDe(resultado);
  return resultado;
}

/**
 * Registra un resultado: estadísticas reales, récord por nivel/avión/modo/fecha/dificultad y medallas.
 * Devuelve un estado nuevo; la fecha se puede inyectar para que la prueba sea determinista.
 */
/** `progreso: false` guarda estadísticas y récord pero no avanza la campaña (niveles, capítulos, medallas ni victoria). */
export function registrarResultado(estado, resultado, { fecha = resultado.fecha ?? new Date().toISOString(), progreso = true } = {}) {
  const e = normalizar(estado), r = { ...resultado, fecha };
  const mejorAnterior = e.estadisticas.mejorPuntuacion;
  const completa = r.fase === 'victoria' || r.fase === 'completo' || (r.fase === 'fin' && r.porcentaje !== null && r.porcentaje >= 0);
  const medallas = medallasPara(r);
  const avion = IDS_AVIONES.includes(r.avion) ? r.avion : 'lh-classic';
  const modo = MODOS.some(m => m.id === r.modo && m.implementado) ? r.modo : 'campaña';
  const nivel = Math.max(1, Math.min(ULTIMO_NIVEL, Number(r.nivel) || 1));
  e.estadisticas.tiempoJuego += Math.max(0, Number(r.tiempo) || 0);
  e.estadisticas.enemigos += Math.max(0, Number(r.derribados) || 0);
  e.estadisticas.premios += Math.max(0, Number(r.premios) || 0);
  e.estadisticas.mejorPuntuacion = Math.max(e.estadisticas.mejorPuntuacion, Number(r.puntos) || 0);
  e.estadisticas.puntosTotales += Math.max(0, Number(r.puntos) || 0);
  e.porAvion[avion] = (e.porAvion[avion] ?? 0) + 1;
  if (completa) e.estadisticas.partidasCompletadas++;
  if (r.fase === 'fin' && r.vidas <= 0) e.estadisticas.derrotas++;
  if (r.jefe) {
    e.estadisticas.jefes++;
    if (r.jefe && !e.jefesDerrotados.includes(r.jefe)) e.jefesDerrotados.push(r.jefe);
  }
  if (r.minijefe) e.estadisticas.minijefes++;
  if (Number.isFinite(r.disparos)) e.estadisticas.disparos += Math.max(0, r.disparos);
  if (Number.isFinite(r.impactos)) e.estadisticas.impactos += Math.max(0, r.impactos);

  if (progreso) {
    e.medallas[nivel] = [...new Set([...(e.medallas[nivel] ?? []), ...medallas])];
    if (completa && !e.progreso.completados.includes(nivel)) e.progreso.completados.push(nivel);
    e.progreso.completados.sort((a, b) => a - b);
    e.progreso.nivelMax = Math.max(e.progreso.nivelMax, Math.min(ULTIMO_NIVEL, nivel + (completa ? 1 : 0)));
    const cap = Math.ceil(nivel / 5);
    if (completa && !e.progreso.capitulos.includes(cap)) e.progreso.capitulos.push(cap);
    if (r.fase === 'victoria') e.progreso.victoria = true;
  }

  if ((Number(r.puntos) || 0) > 0) e.recordes.push({
    id: `r-${nivel}-${avion}-${modo}-${fecha}`,
    nivel, avion, modo, fecha, dificultad: r.dificultad ?? 'normal',
    puntos: Number(r.puntos), nivelAlcanzado: nivel,
  });
  e.recordes = e.recordes.sort((a, b) => b.puntos - a.puntos || a.fecha.localeCompare(b.fecha)).slice(0, 100);
  return { estado: e, medallas, nuevoRecord: (Number(r.puntos) || 0) > mejorAnterior };
}

/** Valor real de un logro, a partir del estado persistido y del evento que acaba de ocurrir. */
export function valorLogro(tipo, estado, evento = {}) {
  const es = estado.estadisticas ?? {};
  switch (tipo) {
    case 'partidas': return es.partidasIniciadas;
    case 'niveles': return (estado.progreso?.completados ?? []).length;
    case 'enemigos': return es.enemigos;
    case 'precision': return precisionDe(evento);
    case 'rizos': return es.rizos;
    case 'premios': return es.premios;
    case 'capitulo': return (estado.progreso?.capitulos ?? []).includes(evento.objetivo) ? 1 : 0;
    case 'jefe': return (estado.jefesDerrotados ?? []).includes(evento.objetivo) ? 1 : 0;
    case 'aviones': return (estado.flota?.desbloqueados ?? []).length;
    case 'campaña-perfecta': return estado.progreso?.victoria && (es.continuaciones ?? 0) === 0 ? 1 : 0;
    case 'puntos-totales': return es.puntosTotales;
    default: return 0;
  }
}

/**
 * Evalúa los logros con eventos reales. No duplica fechas ni recompensas: un logro ya obtenido mantiene su fecha.
 * `evento` puede traer `tipo: 'resultado'` con los campos del motor ya traducidos.
 */
export function evaluarLogros(estado, evento = {}, definiciones = LOGROS) {
  const e = normalizar(estado), nuevos = [];
  if (evento.tipo === 'resultado') {
    const r = evento.resultado ?? evento;
    if (r.jefe) {
      const j = r.jefe, id = NIVELES.find(n => n.nombreJefe === j) ? e.jefesDerrotados : null;
      if (!e.jefesDerrotados.includes(j)) e.jefesDerrotados.push(j);
      void id;
    }
    if (evento.partidaIniciada) e.estadisticas.partidasIniciadas++;
    if (evento.rizos) e.estadisticas.rizos += Math.max(0, evento.rizos);
    if (evento.habilidades) e.estadisticas.habilidades += Math.max(0, evento.habilidades);
  }
  if (evento.tipo === 'partida') e.estadisticas.partidasIniciadas++;
  if (evento.tipo === 'derrota') e.estadisticas.derrotas++;
  if (evento.tipo === 'continuacion') e.estadisticas.continuaciones++;
  for (const def of definiciones) {
    const actual = e.logros[def.id];
    if (actual?.fecha) continue;
    const valor = valorLogro(def.condicion.tipo, e, { ...evento, ...(evento.resultado ?? {}) });
    const objetivo = def.condicion.objetivo;
    const logrado = typeof objetivo === 'number' ? valor >= objetivo : valor >= 1 && valor === (objetivo === true ? 1 : valor);
    const progreso = typeof objetivo === 'number' && objetivo > 0 ? Math.max(0, Math.min(1, valor / objetivo)) : (logrado ? 1 : 0);
    if (actual && actual.progreso >= progreso) continue;
    e.logros[def.id] = { id: def.id, progreso, fecha: logrado ? (evento.fecha ?? new Date().toISOString()) : null };
    if (logrado) nuevos.push(def.id);
  }
  return { estado: e, nuevos };
}

/** Filas de estadísticas: solo datos que el motor registra; precisión «—» cuando faltan disparos o impactos. */
export function resumenEstadisticas(estado, ultimoResultado = null) {
  const es = estado.estadisticas ?? {};
  const precision = ultimoResultado ? precisionDe(ultimoResultado) : (es.disparos > 0 && es.impactos >= 0 ? es.impactos / es.disparos : null);
  const avionMasUsado = IDS_AVIONES.reduce((mejor, id) => (estado.porAvion?.[id] ?? 0) > (estado.porAvion?.[mejor] ?? 0) ? id : mejor, 'lh-classic');
  return [
    { etiqueta: 'Partidas iniciadas', valor: es.partidasIniciadas },
    { etiqueta: 'Partidas completadas', valor: es.partidasCompletadas },
    { etiqueta: 'Tiempo de juego', valor: `${Math.round((es.tiempoJuego ?? 0) / 60)} s` },
    { etiqueta: 'Enemigos destruidos', valor: es.enemigos },
    { etiqueta: 'Jefes derrotados', valor: es.jefes },
    { etiqueta: 'Minijefes derrotados', valor: es.minijefes },
    { etiqueta: 'Disparos realizados', valor: es.disparos > 0 ? es.disparos : '—' },
    { etiqueta: 'Impactos', valor: es.impactos > 0 ? es.impactos : '—' },
    { etiqueta: 'Precisión', valor: formatoPrecision(precision) },
    { etiqueta: 'Rizos utilizados', valor: es.rizos > 0 ? es.rizos : '—' },
    { etiqueta: 'Habilidades activadas', valor: es.habilidades > 0 ? es.habilidades : '—' },
    { etiqueta: 'Premios recogidos', valor: es.premios },
    { etiqueta: 'Aeronave más utilizada', valor: AVIONES15[avionMasUsado].nombre },
    { etiqueta: 'Mejor puntuación', valor: es.mejorPuntuacion },
    { etiqueta: 'Progreso de campaña', valor: `${(estado.progreso?.completados ?? []).length} de ${ULTIMO_NIVEL}` },
  ];
}

/** Fila de resultados de misión: cada valor existe en `j` o se marca explícitamente como no registrado. */
export function resumenResultado(resultado) {
  return [
    ['Puntuación', resultado.puntos],
    ['Enemigos destruidos', resultado.derribados],
    ['Disparos realizados', Number.isFinite(resultado.disparos) ? resultado.disparos : '—'],
    ['Impactos registrados', Number.isFinite(resultado.impactos) ? resultado.impactos : '—'],
    ['Precisión', formatoPrecision(resultado.precision)],
    ['Vidas restantes', resultado.vidas],
    ['Tiempo de misión', `${Math.round((resultado.tiempo ?? 0) / 60)} s`],
    ['Componentes destruidos', Number.isFinite(resultado.componentes) ? resultado.componentes : '—'],
    ['Premios recogidos', resultado.premios],
    ['Bonificación', resultado.bonus],
  ];
}

/** Determinar qué pantalla sigue a resultados sin saltarse niveles bloqueados. */
export function siguienteNivel(estado, nivel) {
  for (let n = nivel + 1; n <= ULTIMO_NIVEL; n++) if (puedeJugar(n, estado.progreso)) return n;
  return null;
}
