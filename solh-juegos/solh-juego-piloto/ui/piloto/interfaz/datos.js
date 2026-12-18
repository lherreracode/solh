// Interfaz de la etapa 16: catálogo estático y datos reales del juego. Sin DOM: se puede importar en Node.
// Los nombres de niveles y las condiciones de aeronave vienen de los módulos del motor, no se duplican a mano.
import { NOMBRES, jefeDe, minijefeDe, TEMAS, generarNivel } from '../niveles.js';
import { AVIONES15, IDS_AVIONES } from '../aviones.js';
import { MINIJEFES13, minijefe13De } from '../minijefes.js';
import { JEFES14 } from '../jefes.js';
import { ULTIMO_NIVEL } from '../constantes.js';

/** Las 18 pantallas de la etapa 16, en el orden del pedido. El orden del arreglo es la navegación por defecto. */
export const PANTALLAS = Object.freeze([
  'splash', 'menu', 'hangar', 'bloqueados', 'modo', 'mapa', 'mision', 'hud',
  'jefes', 'pausa', 'resultados', 'medallas', 'gameover', 'victoria',
  'records', 'logros', 'estadisticas', 'configuracion',
]);

/** Pantallas que son un menú: al entrar en una de ellas no debe quarse ningún bucle de simulación detrás. */
export const PANTALLAS_MENU = Object.freeze(PANTALLAS.filter(id => !['hud', 'jefes', 'mision', 'resultados', 'gameover', 'victoria'].includes(id)));

/** Capítulos y niveles: los nombres son exactamente los de `niveles.js` (pedido de la etapa 16). */
export const CAPITULOS = Object.freeze([
  { id: 1, nombre: 'Marítimo', tema: 'mar', niveles: [1, 2, 3, 4, 5] },
  { id: 2, nombre: 'Selva', tema: 'selva', niveles: [6, 7, 8, 9, 10] },
  { id: 3, nombre: 'Desierto', tema: 'desierto', niveles: [11, 12, 13, 14, 15] },
  { id: 4, nombre: 'Nocturno', tema: 'noche', niveles: [16, 17, 18, 19, 20] },
]);

export const NOMBRES_JEFES = Object.freeze({ 1: 'Poseidón', 2: 'Coloso', 3: 'Anubis', 4: 'Omega' });

/** Nivel 1..20: número, nombre, capítulo, jefe principal y minijefe (el de la campaña original o el experimental opt-in). */
export const NIVELES = Object.freeze(NOMBRES.map((nombre, i) => {
  const n = i + 1;
  return Object.freeze({
    n, nombre, capitulo: Math.ceil(n / 5), tema: TEMAS[Math.floor(i / 5)].id,
    jefe: jefeDe(n), nombreJefe: NOMBRES_JEFES[jefeDe(n)] ?? null,
    minijefe: minijefeDe(n), minijefe13: minijefe13De(n),
  });
}));

/** El minijefe que se anuncia en el mapa: el experimental solo si la partida se crea con `minijefes: true`. */
export function minijefeDeNivel(n, experimental = false) {
  const def = NIVELES[n - 1];
  if (!def || def.jefe) return null;
  return experimental ? (def.minijefe13 ? MINIJEFES13[def.minijefe13]?.nombre ?? def.minijefe13 : null) : def.minijefe;
}

/** Los seis modos de juego; sus reglas están en modos.js. */
export const MODOS = Object.freeze([
  { id: 'campaña', nombre: 'Campaña', implementado: true, descripcion: 'Los 20 niveles con jefes en 5, 10, 15 y 20.' },
  { id: 'arcade', nombre: 'Arcade', implementado: true, descripcion: 'Los niveles encadenados sin pantallas intermedias: vidas, puntos y armas pasan de uno al siguiente.' },
  { id: 'supervivencia', nombre: 'Supervivencia', implementado: true, descripcion: 'Una sola vida y sin vidas extra por puntos. ¿Hasta qué nivel llegas?' },
  { id: 'boss-rush', nombre: 'Boss Rush', implementado: true, descripcion: 'Los cuatro jefes, uno tras otro y sin oleadas. No avanza la campaña.' },
  { id: 'contrarreloj', nombre: 'Contrarreloj', implementado: true, descripcion: 'Termina el nivel en 2:30. Cada segundo que sobra suma 50 puntos.' },
  { id: 'entrenamiento', nombre: 'Entrenamiento', implementado: true, descripcion: 'Sin daño ni récords: practica cualquier nivel a tu ritmo.' },
]);

/** Categorías visuales de medallas. El rojo queda reservado a alertas, así que platino es azul energía. */
export const CATEGORIAS_MEDALLAS = Object.freeze([
  { id: 'bronce', nombre: 'Bronce', color: '#b87a45' },
  { id: 'plata', nombre: 'Plata', color: '#b8c6d2' },
  { id: 'oro', nombre: 'Oro', color: '#E9B83E' },
  { id: 'platino', nombre: 'Platino', color: '#39BDF8' },
]);

/** Condiciones configurables: `campo` solo puede ser un dato que el motor registra realmente. */
export const MEDALLAS = Object.freeze([
  { id: 'm-bronce-puntos', nombre: 'Vuelo productivo', categoria: 'bronce', descripcion: 'Alcanzar 10.000 puntos en la misión.', condicion: { campo: 'puntos', op: '>=', valor: 10000 } },
  { id: 'm-plata-supervivencia', nombre: 'Sin daño', categoria: 'plata', descripcion: 'Terminar con las tres vidas iniciales.', condicion: { campo: 'vidas', op: '>=', valor: 3 } },
  { id: 'm-oro-derribos', nombre: 'Cielo despejado', categoria: 'oro', descripcion: 'Derribar al menos el 90 % de los enemigos del nivel.', condicion: { campo: 'porcentaje', op: '>=', valor: 90 } },
  { id: 'm-oro-precision', nombre: 'Puntero de élite', categoria: 'oro', descripcion: 'Precisión del 60 % o superior (solo si el motor registra disparos e impactos).', condicion: { campo: 'precision', op: '>=', valor: 0.6 } },
  { id: 'm-platino-experto', nombre: 'Maestría', categoria: 'platino', descripcion: '50.000 puntos en dificultad experto.', condicion: { todos: [{ campo: 'puntos', op: '>=', valor: 50000 }, { campo: 'dificultad', op: '==', valor: 'experto' }] } },
]);

/** Diecisiete logros del pedido. `condicion.tipo` se evalúa contra contadores reales del perfil y del evento. */
export const LOGROS = Object.freeze([
  { id: 'primer-vuelo', nombre: 'Primer vuelo', descripcion: 'Iniciar una partida.', icono: 'avion', condicion: { tipo: 'partidas', objetivo: 1 } },
  { id: 'primera-victoria', nombre: 'Primera victoria', descripcion: 'Completar un nivel.', icono: 'medalla', condicion: { tipo: 'niveles', objetivo: 1 } },
  { id: 'cazador-enemigos', nombre: 'Cazador de enemigos', descripcion: 'Derribar 100 enemigos.', icono: 'enemigo', condicion: { tipo: 'enemigos', objetivo: 100 } },
  { id: 'piloto-preciso', nombre: 'Piloto preciso', descripcion: 'Alcanzar un 60 % de precisión con disparos registrados.', icono: 'diana', condicion: { tipo: 'precision', objetivo: 0.6 } },
  { id: 'maestro-rizo', nombre: 'Maestro del rizo', descripcion: 'Realizar 50 rizos registrados.', icono: 'rizo', condicion: { tipo: 'rizos', objetivo: 50 } },
  { id: 'coleccionista-premios', nombre: 'Coleccionista de premios', descripcion: 'Recoger 50 premios.', icono: 'premio', condicion: { tipo: 'premios', objetivo: 50 } },
  { id: 'dominador-mar', nombre: 'Dominador del mar', descripcion: 'Completar el capítulo Marítimo.', icono: 'capitulo', condicion: { tipo: 'capitulo', objetivo: 1 } },
  { id: 'guardián-selva', nombre: 'Guardián de la selva', descripcion: 'Completar el capítulo Selva.', icono: 'capitulo', condicion: { tipo: 'capitulo', objetivo: 2 } },
  { id: 'conquistador-desierto', nombre: 'Conquistador del desierto', descripcion: 'Completar el capítulo Desierto.', icono: 'capitulo', condicion: { tipo: 'capitulo', objetivo: 3 } },
  { id: 'piloto-nocturno', nombre: 'Piloto nocturno', descripcion: 'Completar el capítulo Nocturno.', icono: 'capitulo', condicion: { tipo: 'capitulo', objetivo: 4 } },
  { id: 'destructor-poseidon', nombre: 'Destructor de Poseidón', descripcion: 'Derrotar al jefe del nivel 5.', icono: 'jefe', condicion: { tipo: 'jefe', objetivo: 'b01-poseidon' } },
  { id: 'destructor-coloso', nombre: 'Destructor de Coloso', descripcion: 'Derrotar al jefe del nivel 10.', icono: 'jefe', condicion: { tipo: 'jefe', objetivo: 'b02-coloso' } },
  { id: 'destructor-anubis', nombre: 'Destructor de Anubis', descripcion: 'Derrotar al jefe del nivel 15.', icono: 'jefe', condicion: { tipo: 'jefe', objetivo: 'b03-anubis' } },
  { id: 'destructor-omega', nombre: 'Destructor de Omega', descripcion: 'Derrotar al jefe del nivel 20.', icono: 'jefe', condicion: { tipo: 'jefe', objetivo: 'b04-omega' } },
  { id: 'flota-completa', nombre: 'Flota completa', descripcion: 'Desbloquear las seis aeronaves.', icono: 'hangar', condicion: { tipo: 'aviones', objetivo: IDS_AVIONES.length } },
  { id: 'campaña-perfecta', nombre: 'Campaña perfecta', descripcion: 'Terminar la campaña sin continuaciones ni asistencias.', icono: 'trofeo', condicion: { tipo: 'campaña-perfecta', objetivo: true } },
  { id: 'maestro-lh-piloto', nombre: 'Maestro de LH Piloto', descripcion: 'Un millón de puntos acumulados.', icono: 'trofeo', condicion: { tipo: 'puntos-totales', objetivo: 1000000 } },
]);

/** Valores por omisión de la configuración; solo se guardan opciones que la interfaz sabe aplicar. */
export const AJUSTES_POR_OMISION = Object.freeze({
  graficos: Object.freeze({ modo: 'mejorado', escala: 2, calidad: 'medio', particulas: true, sombras: true, iluminacion: false, reflejos: false, lluvia: true, tormentas: true, vibracion: true, fps: false }),
  audio: Object.freeze({ general: 0.8, musica: 0.7, efectos: 0.9, ambiente: 0.6, interfaz: 0.7, mudo: false }),
  controles: Object.freeze({ izq: 'ArrowLeft', der: 'ArrowRight', arr: 'ArrowUp', aba: 'ArrowDown', fuego: ' ', rizo: 'x', habilidad: 'e', pausa: 'p', silencio: 'm', menu: 'Escape' }),
  accesibilidad: Object.freeze({ focoVisible: true, reducirMovimiento: false, sinDestellos: false, sinVibracion: false, altoContraste: false }),
});

/** Teclas originales del juego: «restaurar controles» vuelve exactamente a este mapa. */
export const CONTROLES_ORIGINALES = Object.freeze({ ...AJUSTES_POR_OMISION.controles });

/** Objetivos de misión que se pueden mostrar con datos reales del nivel. */
export function objetivosDe(n) {
  const def = NIVELES[n - 1];
  if (!def) return [];
  const objetivos = [`Derribar los enemigos del nivel ${n} (${def.nombre}).`];
  if (def.jefe) objetivos.push(`Derrotar a ${def.nombreJefe} al final del nivel.`);
  else if (def.minijefe) objetivos.push(`Enfrentarse a ${minijefeDeNivel(n)} al final del nivel.`);
  if (n >= 17 && n <= 19) objetivos.push('Mantenerse firme durante la tormenta nocturna.');
  return objetivos;
}

/** Enemigos previstos: se leen de las oleadas generadas por el motor, sin inventarlos. */
export function enemigosPrevistos(n, generador = generarNivel) {
  if (typeof generador !== 'function') return [];
  const mapa = generador(n);
  const conteo = new Map();
  for (const ev of mapa.eventos) {
    const tipo = ev.clase ?? (ev.tipo === 'superficie' ? 'superficie' : ev.tipo === 'bombardero' ? 'bombardero' : null);
    if (!tipo) continue;
    const cantidad = ev.n ?? 1;
    conteo.set(tipo, (conteo.get(tipo) ?? 0) + cantidad);
  }
  return [...conteo].map(([tipo, cantidad]) => ({ tipo, cantidad })).sort((a, b) => b.cantidad - a.cantidad).slice(0, 8);
}

export { AVIONES15, IDS_AVIONES, JEFES14, ULTIMO_NIVEL, TEMAS, generarNivel };
