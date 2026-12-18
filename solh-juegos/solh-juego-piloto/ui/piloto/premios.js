// LH Piloto: premios y potenciadores (etapa 8). Sin DOM: lo usa la simulación (mundo.js) y se prueba solo en Node.
// - PREMIOS: registro central. Cada premio dice qué hace al recogerlo (`alRecoger`) o qué efecto temporal activa (`efecto`), su rareza, nivel mínimo, etc.
//   Agregar un premio nuevo es agregar una entrada acá: el bucle principal no cambia (usa `recogerPremio`, `actualizarActivos` y los modificadores).
// - Gestor de efectos activos: `activarEfecto`, `actualizarActivos`, `quitarEfecto`, `limpiarTemporales`. Los modificadores (`j.mods`) se derivan
//   SIEMPRE de los efectos que siguen activos: al terminar uno no se restaura ningún valor guardado, así no se pierden mejoras obtenidas en el medio.
// - Selección de premios: la probabilidad de que caiga un premio (la de cada enemigo, sin cambios) va aparte de la elección del tipo (tablas por rareza).
//   Todo usa el generador de la simulación (`j.rng`); con la configuración por omisión la campaña es idéntica a la 1.0.
import { gruposDe, potenciaMaxima } from './armas.js';

const seg = s => Math.round(s * 60);

/** Rarezas y sus pesos iniciales (tabla ampliada). Se normalizan entre las rarezas que tienen algún premio elegible. */
export const RAREZAS = {
  comun: { nombre: 'Común', peso: 55, color: '#d8d8d8' },
  pocoComun: { nombre: 'Poco común', peso: 25, color: '#5fd16a' },
  raro: { nombre: 'Raro', peso: 13, color: '#4aa8ff' },
  epico: { nombre: 'Épico', peso: 6, color: '#c45cff' },
  legendario: { nombre: 'Legendario', peso: 1, color: '#ffc93a' },
};
export const ORDEN_RAREZAS = ['comun', 'pocoComun', 'raro', 'epico', 'legendario'];

/** Categorías. `temporal`: el efecto dura un tiempo (lo maneja el gestor); si no, se aplica una vez (permanente o consumible). */
export const CATEGORIAS = {
  permanente: { nombre: 'Mejora permanente', temporal: false },
  consumible: { nombre: 'Consumible', temporal: false },
  armaTemporal: { nombre: 'Armamento temporal', temporal: true },
  defensaTemporal: { nombre: 'Defensa temporal', temporal: true },
  movilidad: { nombre: 'Movilidad', temporal: true },
  puntuacion: { nombre: 'Puntuación', temporal: true },
  especial: { nombre: 'Habilidad especial', temporal: true },
  aleatoria: { nombre: 'Recompensa aleatoria', temporal: false },
};

/** Políticas de acumulación de un efecto temporal que se vuelve a recoger mientras está activo. */
export const POLITICAS = ['noAcumulable', 'renovar', 'extender', 'intensidad', 'sustituir', 'exclusion'];

/**
 * Modificadores derivados de los efectos activos y cómo se combinan cuando hay varios:
 * max (el mayor), min (el menor), o (cualquiera), ultimo (el del efecto activado más recientemente).
 */
export const MODIFICADORES = {
  velJugador: { neutro: 1, combina: 'max' }, // factor de velocidad del jugador (hipervelocidad)
  cadencia: { neutro: 1, combina: 'max' }, // factor de frecuencia de disparo del arma principal (disparo rápido)
  puntos: { neutro: 1, combina: 'max' }, // multiplicador de puntos (doble puntuación: nunca más de x2 aunque se junten)
  lento: { neutro: 1, combina: 'min' }, // factor de velocidad de enemigos y proyectiles enemigos (tiempo lento)
  potenciaMax: { neutro: false, combina: 'o' }, // potencia máxima temporal
  armaPrincipal: { neutro: null, combina: 'ultimo' }, // arma que reemplaza al grupo principal (láser)
  armaSecundaria: { neutro: null, combina: 'ultimo' }, // grupo secundario agregado (misiles)
  iman: { neutro: 0, combina: 'max' }, // radio de atracción de premios (unidades lógicas)
  escudo: { neutro: 0, combina: 'max' }, // impactos que absorbe el escudo
};
export function modsNeutros() {
  const m = {};
  for (const [k, d] of Object.entries(MODIFICADORES)) m[k] = d.neutro;
  return m;
}

/**
 * Registro de premios. Campos: id (la clave), nombre, descripcion, categoria, letra (o símbolo), color, sprite (carpeta en sprites/powerups/) y
 * animaciones, rareza, peso (dentro de su rareza), nivelMin, duracion (pasos; 0 = inmediato), intensidad, maxAcumulable, acumulacion (política),
 * grupo (para sustituir), excluye (exclusión mutua), condicion(j) (si se puede activar ahora), compatibilidad (texto: cómo convive con otros),
 * alRecoger(j, api) / efecto { modificadores, alActivar, alExpirar }, sonido, efectoVisual, habilitado, original (premio de la 1.0) y maxPorNivel.
 * `api` lo da mundo.js: sumar, agregarEscoltas, potencia, superbomba, superarma, vida, rizo.
 */
export const PREMIOS = {
  // ---- originales (versión 1.0): mismas reglas
  P: {
    nombre: 'Potencia', descripcion: 'Sube un nivel de potencia; al máximo da 1000 puntos.', categoria: 'permanente', letra: 'P', color: '#e5483b',
    sprite: 'power', rareza: 'comun', peso: 3, nivelMin: 1, original: true, sonido: 'premio', efectoVisual: 'estrellas',
    alRecoger: (j, api) => api.potencia(),
  },
  E: {
    nombre: 'Escoltas', descripcion: 'Dos aviones aliados en formación lateral (entran los que falten).', categoria: 'permanente', letra: 'E', color: '#3d8bff',
    sprite: 'escort', rareza: 'pocoComun', peso: 2, nivelMin: 1, original: true, sonido: 'premio', efectoVisual: 'estrellas',
    alRecoger: (j, api) => api.agregarEscoltas(),
  },
  R: {
    nombre: 'Rizo', descripcion: 'Una carga más de rizo (hasta 9).', categoria: 'consumible', letra: 'R', color: '#3cbf6a',
    sprite: 'roll', rareza: 'comun', peso: 2, nivelMin: 1, original: true, maxAcumulable: 9, sonido: 'premio', efectoVisual: 'estrellas',
    alRecoger: (j, api) => api.rizo(),
  },
  V: {
    nombre: 'Vida extra', descripcion: 'Una vida más.', categoria: 'permanente', letra: 'V', color: '#a24dff',
    sprite: 'life', rareza: 'epico', peso: 1, nivelMin: 1, original: true, sonido: 'vida', efectoVisual: 'estrellas',
    alRecoger: (j, api) => api.vida(),
  },
  // ---- nuevos (valores iniciales del pedido, sujetos a balance)
  S: {
    nombre: 'Escudo', descripcion: 'Absorbe un impacto durante 10 s.', categoria: 'defensaTemporal', letra: 'S', color: '#5cc8ff',
    sprite: 'shield', rareza: 'comun', peso: 2, nivelMin: 1, duracion: seg(10), intensidad: 1, acumulacion: 'renovar', sonido: 'escudo', efectoVisual: 'escudo',
    compatibilidad: 'Compatible con todo. No acumula impactos: volver a recogerlo renueva la duración. El rizo no lo gasta.',
    efecto: { modificadores: { escudo: 1 } },
  },
  M: {
    nombre: 'Misiles', descripcion: 'Misiles guiados como armamento secundario durante 12 s.', categoria: 'armaTemporal', letra: 'M', color: '#ff8a2a',
    sprite: 'missiles', rareza: 'pocoComun', peso: 1, nivelMin: 6, duracion: seg(12), acumulacion: 'renovar', grupo: 'armaSecundaria', sonido: 'premioRaro', efectoVisual: 'anilloNaranja',
    compatibilidad: 'Se suma al arma principal (también al láser). Si la potencia ya trae misiles, no agrega otro grupo.',
    efecto: { modificadores: { armaSecundaria: 'misiles' } },
  },
  L: {
    nombre: 'Láser', descripcion: 'Cañón láser en lugar del arma principal durante 8 s.', categoria: 'armaTemporal', letra: 'L', color: '#b04dff',
    sprite: 'laser', rareza: 'raro', peso: 1, nivelMin: 11, duracion: seg(8), acumulacion: 'sustituir', grupo: 'armaPrincipal', sonido: 'laser', efectoVisual: 'anilloVioleta',
    compatibilidad: 'Reemplaza el arma principal temporal (sustitución). Con potencia máxima: manda el láser y, al terminar, vuelve el arma de la potencia que corresponda en ese momento. Con el superpoder LH: los dos disparan.',
    efecto: { modificadores: { armaPrincipal: 'laser' } },
  },
  T: {
    nombre: 'Tiempo lento', descripcion: 'Enemigos y proyectiles enemigos al 60 % durante 6 s.', categoria: 'especial', letra: 'T', color: '#8aa0c0',
    sprite: 'slow-time', rareza: 'raro', peso: 1, nivelMin: 16, duracion: seg(6), acumulacion: 'renovar', sonido: 'premioRaro', efectoVisual: 'ondaAzul',
    compatibilidad: 'No multiplica la ralentización. No cambia la frecuencia de la simulación ni al jugador.',
    efecto: { modificadores: { lento: 0.6 } },
  },
  B: {
    nombre: 'Superbomba', descripcion: 'Borra las balas enemigas y daña a todos los enemigos a la vista.', categoria: 'consumible', letra: 'B', color: '#ff3b30',
    sprite: 'bomb', rareza: 'raro', peso: 1, nivelMin: 11, intensidad: 6, sonido: 'superbomba', efectoVisual: 'superbomba',
    compatibilidad: 'Inmediata. Los jefes reciben daño limitado y nunca mueren por la bomba.',
    alRecoger: (j, api, def) => api.superbomba(def.intensidad, 12),
  },
  D: {
    nombre: 'Doble puntuación', descripcion: 'Puntos x2 durante 15 s.', categoria: 'puntuacion', letra: 'D', color: '#ffc93a',
    sprite: 'double-score', rareza: 'pocoComun', peso: 1, nivelMin: 6, duracion: seg(15), acumulacion: 'renovar', sonido: 'premioRaro', efectoVisual: 'monedas',
    compatibilidad: 'Nunca más de x2. No multiplica puntos anteriores ni el bono de fin de nivel.',
    efecto: { modificadores: { puntos: 2 } },
  },
  F: {
    nombre: 'Disparo rápido', descripcion: 'Arma principal un 50 % más rápida durante 10 s.', categoria: 'armaTemporal', letra: 'F', color: '#ff6a00',
    sprite: 'rapid-fire', rareza: 'comun', peso: 1, nivelMin: 1, duracion: seg(10), acumulacion: 'renovar', sonido: 'premio', efectoVisual: 'chispas',
    compatibilidad: 'No cambia el daño de cada proyectil. Vale también para el arma temporal.',
    efecto: { modificadores: { cadencia: 1.5 } },
  },
  H: {
    nombre: 'Hipervelocidad', descripcion: 'El avión un 25 % más rápido durante 8 s.', categoria: 'movilidad', letra: 'H', color: '#2f6bff',
    sprite: 'hyper-speed', rareza: 'raro', peso: 1, nivelMin: 11, duracion: seg(8), acumulacion: 'renovar', sonido: 'premioRaro', efectoVisual: 'estela',
    compatibilidad: 'Mismos límites de pantalla y misma caja de choque.',
    efecto: { modificadores: { velJugador: 1.25 } },
  },
  U: {
    nombre: 'Potencia máxima', descripcion: 'El nivel de potencia más alto habilitado durante 8 s.', categoria: 'armaTemporal', letra: 'U', color: '#ff3df0',
    sprite: 'max-power', rareza: 'epico', peso: 1, nivelMin: 16, duracion: seg(8), acumulacion: 'renovar', sonido: 'premioRaro', efectoVisual: 'anilloMagenta',
    compatibilidad: 'No toca la potencia permanente: los P recogidos mientras dura se conservan. Con el láser, el grupo principal es el láser.',
    efecto: { modificadores: { potenciaMax: true } },
  },
  C: {
    nombre: 'Imán', descripcion: 'Atrae los premios a menos de 64 unidades durante 15 s.', categoria: 'especial', letra: 'C', color: '#e5483b',
    sprite: 'magnet', rareza: 'pocoComun', peso: 1, nivelMin: 6, duracion: seg(15), acumulacion: 'renovar', sonido: 'premio', efectoVisual: 'iman',
    compatibilidad: 'Solo atrae premios (ni enemigos ni proyectiles).',
    efecto: { modificadores: { iman: 64 } },
  },
  '?': {
    nombre: 'Premio sorpresa', descripcion: 'Una recompensa al azar de la tabla (nunca negativa).', categoria: 'aleatoria', letra: '?', color: '#ffc93a',
    sprite: 'mystery', rareza: 'epico', peso: 1, nivelMin: 16, sonido: 'premioRaro', efectoVisual: 'revelar',
    alRecoger: (j, api) => api.sorpresa(),
  },
  LH: {
    nombre: 'Superpoder LH', descripcion: 'La superarma de LH durante 5 s.', categoria: 'especial', letra: 'LH', color: '#ffc93a',
    sprite: 'lh-special', rareza: 'legendario', peso: 1, nivelMin: 16, duracion: seg(5), acumulacion: 'noAcumulable', maxPorNivel: 1, sonido: 'legendario', efectoVisual: 'legendario',
    compatibilidad: 'Sin acumulación. No da invulnerabilidad, no salta niveles ni mata jefes de una vez. Convive con el láser y la potencia máxima.',
    condicion: j => !j.jugador.super,
    efecto: { alActivar: (j, api, a) => api.superarma(a.duracion) },
  },
};
for (const [id, d] of Object.entries(PREMIOS)) {
  d.id = id;
  d.duracion ??= 0; d.intensidad ??= 1; d.maxAcumulable ??= 1; d.acumulacion ??= d.duracion ? 'renovar' : null;
  d.habilitado ??= true; d.original ??= false; d.peso ??= 1;
  d.animaciones ??= { aparicion: 'procedural', normal: 'normal', flotacion: 'procedural', destello: 'procedural', recogida: 'effects/pickup', activacion: 'procedural', expiracion: 'procedural' };
  d.compatibilidad ??= 'Compatible con todos.';
}
export const ORIGINALES = ['P', 'E', 'R', 'V'];
export const NUEVOS = Object.keys(PREMIOS).filter(k => !PREMIOS[k].original);

/**
 * Configuración de premios de una partida. Por omisión, la campaña original: solo P, E, R y V con las reglas de la 1.0.
 * `ampliados`: experimental (activa los premios nuevos en las fuentes configuradas, con las tablas por rareza).
 * `nivelMin`: reemplaza el nivel mínimo de cada premio (distribución progresiva configurable). `deshabilitar`: premios apagados.
 * `origenes`: de dónde salen premios. `prob` (probabilidad de que caiga uno; 'def' = la del enemigo, como en la 1.0) va aparte de `tabla`
 * ('original': P, E o R por igual, como en la 1.0; 'ampliada': por rareza; o una lista de ids; o 'secuencia').
 * `porNivel` y `porCapitulo` (5 niveles por capítulo) permiten tablas distintas: { [n]: { [origen]: {...} } }.
 */
export const CONFIG_PREMIOS = {
  ampliados: false,
  rarezas: Object.fromEntries(ORDEN_RAREZAS.map(r => [r, RAREZAS[r].peso])),
  nivelMin: {},
  deshabilitar: [],
  duraciones: {}, // id → pasos (laboratorio y balance)
  origenes: {
    escuadraRoja: { tabla: 'secuencia', secuencia: ['P', 'E', 'P', 'R'] }, // la secuencia original no cambia nunca
    bombardero: { prob: 'def', tabla: 'original', tablaAmpliada: 'ampliada' },
    superficie: { prob: 'def', tabla: 'original', tablaAmpliada: 'ampliada' }, // vehículos especiales y embarcaciones (prob. de cada modelo)
    elite: { prob: 0, probAmpliada: 0.25, tabla: 'ampliada' },
    minijefe: { tabla: ['P'] }, // la 1.0: el minijefe deja P
    jefe: { tabla: ['V'] }, // la 1.0: los jefes dejan V
    evento: { prob: 0, tabla: 'ampliada' }, // eventos especiales (futuro)
    nivel: { prob: 0, probAmpliada: 0, tabla: 'ampliada' }, // recompensa de fin de nivel (preparada, apagada)
  },
  porNivel: {},
  porCapitulo: {},
};
export function configPremios(c = {}) {
  return { ...CONFIG_PREMIOS, ...c, origenes: { ...CONFIG_PREMIOS.origenes, ...(c.origenes ?? {}) }, rarezas: { ...CONFIG_PREMIOS.rarezas, ...(c.rarezas ?? {}) } };
}
export const capituloDe = nivel => Math.ceil(nivel / 5);
/** Configuración de un origen para un nivel (por nivel, si no por capítulo, si no la general). */
export function origenPara(config, origen, nivel) {
  return config.porNivel[nivel]?.[origen] ?? config.porCapitulo[capituloDe(nivel)]?.[origen] ?? config.origenes[origen] ?? { prob: 0 };
}
export const nivelMinDe = (config, id) => config.nivelMin[id] ?? PREMIOS[id].nivelMin;
/** Si el premio `id` puede salir en este nivel (habilitado, desbloqueado, y si es nuevo, solo con los premios ampliados). */
export function elegible(config, id, nivel, j = null) {
  const d = PREMIOS[id];
  if (!d || !d.habilitado || config.deshabilitar.includes(id) || nivelMinDe(config, id) > nivel) return false;
  if (!d.original && !config.ampliados) return false;
  if (d.maxPorNivel && j && (j.premiosNivel?.[id] ?? 0) >= d.maxPorNivel) return false;
  return true;
}

/**
 * Elige un premio por rareza en dos pasos (dos números de `rng`): primero la rareza (pesos normalizados entre las que tienen premios elegibles),
 * después el premio dentro de ella (por su `peso`). `excluir`: ids que no pueden salir (el sorpresa no se entrega a sí mismo).
 */
export function elegirPorRareza(rng, config, nivel, { excluir = [], j = null, ids = null } = {}) {
  const grupos = {};
  for (const id of ids ?? Object.keys(PREMIOS)) {
    if (excluir.includes(id) || !elegible(config, id, nivel, j)) continue;
    (grupos[PREMIOS[id].rareza] ??= []).push(id);
  }
  const rarezas = ORDEN_RAREZAS.filter(r => grupos[r] && config.rarezas[r] > 0);
  if (!rarezas.length) return null;
  const total = rarezas.reduce((a, r) => a + config.rarezas[r], 0);
  let x = rng() * total, rareza = rarezas[rarezas.length - 1];
  for (const r of rarezas) { if (x < config.rarezas[r]) { rareza = r; break; } x -= config.rarezas[r]; }
  const lista = grupos[rareza], suma = lista.reduce((a, id) => a + PREMIOS[id].peso, 0);
  let y = rng() * suma;
  for (const id of lista) { if (y < PREMIOS[id].peso) return id; y -= PREMIOS[id].peso; }
  return lista[lista.length - 1];
}
/** Probabilidad teórica de cada premio con `elegirPorRareza` (para las pruebas estadísticas y el laboratorio). */
export function probabilidades(config, nivel, { excluir = [], ids = null } = {}) {
  const grupos = {};
  for (const id of ids ?? Object.keys(PREMIOS)) if (!excluir.includes(id) && elegible(config, id, nivel)) (grupos[PREMIOS[id].rareza] ??= []).push(id);
  const rarezas = ORDEN_RAREZAS.filter(r => grupos[r] && config.rarezas[r] > 0), total = rarezas.reduce((a, r) => a + config.rarezas[r], 0), out = {};
  for (const r of rarezas) {
    const suma = grupos[r].reduce((a, id) => a + PREMIOS[id].peso, 0);
    for (const id of grupos[r]) out[id] = (config.rarezas[r] / total) * (PREMIOS[id].peso / suma);
  }
  return out;
}

/**
 * El tipo de premio de un origen cuya probabilidad ya se tiró. Bombarderos y superficie conservan su tirada de la 1.0 en mundo.js (`rng() < prob`)
 * y acá, con la configuración por omisión, el mismo P/E/R con `floor(rng() * 3)`: la secuencia de números no cambia.
 */
export function tipoDe(j, origen) {
  const C = j.configPremios, O = origenPara(C, origen, j.nivel);
  if (O.tabla === 'secuencia') return O.secuencia[j.proximoPremio++ % O.secuencia.length];
  const tabla = C.ampliados ? O.tablaAmpliada ?? O.tabla : O.tabla;
  if (tabla === 'original') return ['P', 'E', 'R'][Math.floor(j.rng() * 3)];
  if (Array.isArray(tabla)) return tabla.length === 1 ? tabla[0] : tabla[Math.floor(j.rng() * tabla.length)];
  return elegirPorRareza(j.rng, C, j.nivel, { j }) ?? ['P', 'E', 'R'][Math.floor(j.rng() * 3)];
}
/**
 * Orígenes nuevos (enemigos de élite, eventos, recompensa de nivel): tira la probabilidad y elige el tipo. Con probabilidad 0 (la campaña original)
 * no gasta ningún número del generador.
 */
export function tirarPremio(j, origen) {
  const C = j.configPremios, O = origenPara(C, origen, j.nivel), p = (C.ampliados ? O.probAmpliada ?? O.prob : O.prob) ?? 0;
  if (!(p > 0)) return null;
  if (p < 1 && j.rng() >= p) return null;
  return tipoDe(j, origen);
}

// ---------------------------------------------------------------- premios en pantalla (máquina de estados)

/**
 * Estados de un premio en pantalla: generado → aparicion (los primeros pasos; ya se puede recoger, como en la 1.0) → disponible → atraccion (imán)
 * → recogido → eliminado. Los efectos que activa siguen en el gestor: activacion → activo → expiracion → eliminado.
 */
export const ESTADOS_PREMIO = ['generado', 'aparicion', 'disponible', 'atraccion', 'recogido', 'activacion', 'expiracion', 'eliminado'];
export const PASOS_APARICION = 16;
export function nuevoPremio(j, x, y, tipo, origen) {
  j.sigPremio = (j.sigPremio ?? 0) + 1;
  const pr = { x, y, tipo, t: 0, id: j.sigPremio, estado: 'generado', origen };
  suceso(j, 'generado', tipo, x, y);
  return pr;
}
/** Suceso para el dibujo y el sonido (no cambia la partida). Se guardan los de los últimos 60 pasos; `n` crece siempre. */
export function suceso(j, tipo, id, x, y, extra = null) {
  j.sucesos ??= [];
  j.nSuceso = (j.nSuceso ?? 0) + 1;
  j.sucesos.push({ n: j.nSuceso, t: j.t, tipo, id, x, y, rareza: PREMIOS[id]?.rareza ?? null, ...extra });
}
export function podarSucesos(j) {
  const L = j.sucesos;
  if (!L?.length) return;
  let k = 0;
  for (let i = 0; i < L.length; i++) if (j.t - L[i].t <= 60) L[k++] = L[i];
  L.length = k;
}

// ---------------------------------------------------------------- gestor de efectos activos

/** Recalcula los modificadores desde los efectos activos (se llama solo cuando algo cambia, no en cada paso). */
export function recalcular(j) {
  const m = j.mods;
  for (const [k, d] of Object.entries(MODIFICADORES)) m[k] = d.neutro;
  // En orden de activación: 'ultimo' queda con el más reciente.
  for (const a of j.activos) for (const [k, v] of Object.entries(a.modificadores)) {
    const c = MODIFICADORES[k].combina;
    m[k] = c === 'max' ? Math.max(m[k], v) : c === 'min' ? Math.min(m[k], v) : c === 'o' ? m[k] || v : v;
  }
}
export const activo = (j, id) => j.activos.find(a => a.id === id) ?? null;

/**
 * Activa el efecto temporal de `id` según su política. Devuelve qué pasó: 'nuevo', 'renovado', 'extendido', 'intensificado', 'sustituido' o 'rechazado'.
 * Un efecto rechazado (no acumulable ya activo, exclusión mutua o condición falsa) se convierte en puntos.
 */
export function activarEfecto(j, id, api, origen = 'premio') {
  const d = PREMIOS[id], dur = j.configPremios?.duraciones?.[id] ?? d.duracion, ya = activo(j, id);
  if (d.condicion && !d.condicion(j)) return 'rechazado';
  if (d.excluye?.some(o => activo(j, o))) return 'rechazado';
  if (ya) {
    switch (d.acumulacion) {
      case 'noAcumulable': case 'exclusion': return 'rechazado';
      case 'extender': ya.restante = Math.min(ya.restante + dur, d.maxDuracion ?? dur * 2); ya.duracion = Math.max(ya.duracion, ya.restante); suceso(j, 'renovado', id, j.jugador.x, j.jugador.y); return 'extendido';
      case 'intensidad': ya.intensidad = Math.min(d.maxAcumulable, ya.intensidad + 1); ya.restante = ya.duracion = dur; aplicarIntensidad(ya, d); recalcular(j); suceso(j, 'renovado', id, j.jugador.x, j.jugador.y); return 'intensificado';
      default: ya.restante = ya.duracion = dur; suceso(j, 'renovado', id, j.jugador.x, j.jugador.y); return 'renovado'; // renovar y sustituir del mismo id
    }
  }
  let r = 'nuevo';
  if (d.acumulacion === 'sustituir' && d.grupo) {
    for (const o of j.activos.filter(a => PREMIOS[a.id].grupo === d.grupo)) { quitarEfecto(j, o.id, api, 'sustituido'); r = 'sustituido'; }
  }
  const a = {
    id, origen, inicio: j.t, duracion: dur, restante: dur, intensidad: d.intensidad, politica: d.acumulacion, estado: 'activacion', t: 0,
    fin: ['tiempo', ...(d.efecto?.modificadores?.escudo ? ['impacto'] : []), 'muerte'], modificadores: { ...(d.efecto?.modificadores ?? {}) },
    efectoVisual: d.efectoVisual, sonido: d.sonido,
  };
  aplicarIntensidad(a, d);
  j.activos.push(a);
  recalcular(j);
  d.efecto?.alActivar?.(j, api, a);
  suceso(j, 'activado', id, j.jugador.x, j.jugador.y, { resultado: r });
  return r;
}
function aplicarIntensidad(a, d) {
  if (d.efecto?.escalar) for (const [k, f] of Object.entries(d.efecto.escalar)) a.modificadores[k] = f(a.intensidad);
}
/** Quita un efecto activo (expiró, se gastó o lo reemplazó otro). */
export function quitarEfecto(j, id, api, motivo = 'tiempo') {
  const i = j.activos.findIndex(a => a.id === id);
  if (i < 0) return false;
  const [a] = j.activos.splice(i, 1);
  recalcular(j);
  PREMIOS[id].efecto?.alExpirar?.(j, api, a, motivo);
  suceso(j, 'expirado', id, j.jugador.x, j.jugador.y, { motivo });
  return true;
}
/** Un paso de simulación activa: descuenta el tiempo de cada efecto (nunca durante transiciones, pausa ni la muerte). */
export function actualizarActivos(j, api) {
  for (let i = j.activos.length - 1; i >= 0; i--) {
    const a = j.activos[i];
    a.t++;
    if (a.estado === 'activacion' && a.t >= 20) a.estado = 'activo';
    if (a.restante <= seg(2) && a.estado === 'activo') a.estado = 'expiracion'; // aviso suave en el HUD
    if (--a.restante <= 0) quitarEfecto(j, a.id, api, 'tiempo');
  }
}
/** Política de muerte: se pierden todos los efectos temporales (las mejoras permanentes siguen las reglas de la 1.0). */
export function limpiarTemporales(j, api, motivo = 'muerte') {
  while (j.activos.length) quitarEfecto(j, j.activos[j.activos.length - 1].id, api, motivo);
}

// ---------------------------------------------------------------- armamento con efectos

const cacheGrupos = new WeakMap();
/**
 * Los grupos de disparo de este momento con los efectos: potencia máxima temporal (no toca `j.potencia`), arma principal temporal (láser) y grupo
 * secundario temporal (misiles, sin duplicar si la potencia ya los trae). Sin efectos devuelve exactamente lo mismo que `gruposDe`. Cacheado: no crea
 * objetos por paso.
 */
export function gruposConEfectos(armas, potencia, m) {
  const base = gruposDe(armas, m.potenciaMax ? potenciaMaxima(armas) : potencia);
  if (!m.armaPrincipal && !m.armaSecundaria) return base;
  let porClave = cacheGrupos.get(base);
  if (!porClave) cacheGrupos.set(base, (porClave = new Map()));
  const clave = m.armaPrincipal + '|' + m.armaSecundaria;
  let g = porClave.get(clave);
  if (!g) {
    g = [m.armaPrincipal ? { arma: m.armaPrincipal } : base[0], ...base.slice(1)];
    if (m.armaSecundaria && !g.some(x => x.arma === m.armaSecundaria)) g.push({ arma: m.armaSecundaria });
    porClave.set(clave, g);
  }
  return g;
}
