// Etapa 14: registro centralizado de los cuatro jefes principales (niveles 5, 10, 15 y 20). Datos puros: la simulación (mundo.js) los ejecuta y
// dibujo.js lee los mismos identificadores para elegir capas. Reutiliza las fábricas de componentes y fases de la etapa 13; no hay un segundo motor.
// Como los minijefes, están apagados por omisión: hace falta `crearJuego({ jefes: true })` (URL `?jefes`). Los jefes originales siguen disponibles.
import { componente, fases2, fases3 } from './minijefes.js';

/** Los catorce estados de la máquina. Cada transición se ejecuta una sola vez y todos tienen plazo (mundo.js). */
export const ESTADOS_JEFE = [
  'esperando', 'advertencia', 'entrada', 'presentacion', 'preparacion', 'combate', 'transicionFase',
  'transformacion', 'danoCritico', 'derrota', 'destruccion', 'recompensa', 'finalizacionNivel', 'eliminacion',
];

/** Un componente destructible con blindaje, dependencias y visibilidad por fase (amplía el de la etapa 13). */
const pieza = (id, nombre, dx, dy, w, h, hp, puntos, sprite, armamento, extra = {}) => ({
  ...componente(id, nombre, dx, dy, w, h, hp, puntos, sprite, armamento),
  blindaje: 0, estado: 'intacto', visible: true, apareceEnFase: 0, dependencias: [], animacion: 'combate', efectos: [],
  ...extra,
});

/** Punto débil: solo cuenta cuando su fase está activa (y, si procede, tras la transformación). */
const debil = (id, dx, dy, w, h, multiplicador, desdeFase, componenteAsociado, indicador = 'nucleo', hastaFase = 99) => ({
  id, dx, dy, w, h, multiplicador, desdeFase, hastaFase, componente: componenteAsociado, indicador,
});

/** Fase configurable: porcentaje de vida hasta el que rige, nombre, cadencia, movimiento, patrones y opciones. */
const fase = (hasta, nombre, cadencia, movimiento, patrones, extra = {}) => ({ hasta, nombre, cadencia, movimiento, patrones, ...extra });

/** Secuencia de destrucción: diez pasos con efecto propio, todos con plazo para que nada bloquee el nivel. */
const secuencia = (pasos, pasoPasos = 14) => ({ duracion: pasoPasos, pasos });

export const JEFES14 = {
  'b01-poseidon': {
    id: 'b01-poseidon', nombre: 'Poseidón', encuentro: 'La fortaleza del mar', etapa14: true,
    descripcion: 'Acorazado gigantesco de blindaje naval gris azulado. Abre su núcleo al perder el casco.',
    nivel: 5, capitulo: 'mar', tipo: 'acorazado', w: 76, h: 44, hp: 230, puntos: 22000, aviso: 30,
    movimiento: 'mar', velocidad: 0.7,
    anclas: { nariz: [0, 20], canion: [0, 12], nucleo: [0, -2] },
    componentes: [
      pieza('torretaFrontalIzq', 'Torreta frontal izquierda', -16, 12, 12, 12, 30, 2000, 'turrets', 'frontal'),
      pieza('torretaFrontalDer', 'Torreta frontal derecha', 16, 12, 12, 12, 30, 2000, 'turrets', 'frontal'),
      pieza('torretaLateralIzq', 'Torreta lateral izquierda', -32, -2, 12, 12, 26, 1800, 'turrets', 'lateral'),
      pieza('torretaLateralDer', 'Torreta lateral derecha', 32, -2, 12, 12, 26, 1800, 'turrets', 'lateral'),
      pieza('propulsionIzq', 'Módulo de propulsión izquierdo', -20, -16, 14, 10, 24, 1600, 'engines', 'alternado'),
      pieza('propulsionDer', 'Módulo de propulsión derecho', 20, -16, 14, 10, 24, 1600, 'engines', 'alternado'),
      pieza('canionPrincipal', 'Cañón principal', 0, 8, 14, 14, 36, 2400, 'turrets', 'pesado', { apareceEnFase: 1, blindaje: 8 }),
      pieza('nucleoCentral', 'Núcleo central', 0, -2, 14, 14, 40, 2600, 'core', 'apuntado', { blindaje: 10 }),
    ],
    puntosDebiles: [debil('nucleoExpuesto', 0, -2, 12, 12, 2, 2, 'nucleoCentral')],
    fases: [
      fase(0.65, 'Defensa naval', 54, 'mar', ['frontal', 'apuntado', 'abanico', 'alternado']),
      fase(0.30, 'Armamento pesado', 42, 'mar', ['cruzado', 'circular', 'pesado', 'doble'], { transformacion: 0 }),
      fase(0, 'Núcleo expuesto', 32, 'rapido', ['circular', 'pesado', 'rafaga', 'abanico'], { humo: true }),
    ],
    transformaciones: { 1: { nombre: 'Cañón desplegado', duracion: 48, w: 80, h: 46, patrones: ['cruzado', 'circular', 'pesado'] } },
    escudo: null,
    eventos: ['jefe:advertencia', 'jefe:entrada', 'jefe:combate', 'jefe:fase', 'jefe:critico', 'jefe:componente', 'jefe:derrota'],
    musica: 'jefe:musica:b01-poseidon', sonidos: ['jefe:advertencia', 'jefe:entrada', 'jefe:fase', 'jefe:componente', 'jefe:derrota'],
    efectos: ['humo', 'chispas', 'espuma', 'salpicaduras', 'hundimiento', 'ondaExpansiva'],
    recompensas: { puntos: 22000, premio: 'V', componentes: 2400, rendimiento: true, capitulo: 'mar' },
    aparicion: 'al terminar el scroll del nivel 5, con advertencia y entrada animadas',
    finalizacion: 'núcleo a 0; secuencia de hundimiento y explosión final',
    destruccion: secuencia(['desactivarArmamento', 'destruirMotores', 'perderTorretas', 'explosionesInternas', 'abrirCasco', 'hundimiento', 'espuma', 'salpicaduras', 'explosionFinal', 'recuperacion']),
  },

  'b02-coloso': {
    id: 'b02-coloso', nombre: 'Coloso', encuentro: 'El coloso de la selva', etapa14: true,
    descripcion: 'Fortaleza terrestre móvil con grandes orugas, blindaje verde militar y estructuras mecánicas.',
    nivel: 10, capitulo: 'selva', tipo: 'fortaleza', w: 78, h: 48, hp: 340, puntos: 32000, aviso: 34,
    movimiento: 'tierra', velocidad: 0.55,
    anclas: { nariz: [0, 22], reactor: [0, -8], nucleo: [0, -8] },
    componentes: [
      pieza('torreta1', 'Torreta 1', -26, 10, 12, 12, 32, 2200, 'turrets', 'apuntado'),
      pieza('torreta2', 'Torreta 2', 26, 10, 12, 12, 32, 2200, 'turrets', 'apuntado'),
      pieza('torreta3', 'Torreta 3', -26, -12, 12, 12, 30, 2000, 'turrets', 'lateral'),
      pieza('torreta4', 'Torreta 4', 26, -12, 12, 12, 30, 2000, 'turrets', 'lateral'),
      pieza('orugaIzq', 'Oruga principal izquierda', -32, 0, 12, 32, 34, 2200, 'components', 'ninguno'),
      pieza('orugaDer', 'Oruga principal derecha', 32, 0, 12, 32, 34, 2200, 'components', 'ninguno'),
      pieza('moduloIzq', 'Módulo de armamento izquierdo', -16, -8, 14, 12, 28, 1800, 'components', 'fragmentada', { apareceEnFase: 1 }),
      pieza('moduloDer', 'Módulo de armamento derecho', 16, -8, 14, 12, 28, 1800, 'components', 'fragmentada', { apareceEnFase: 1 }),
      pieza('generador', 'Generador', 0, -8, 16, 14, 42, 2800, 'components', 'energia', { apareceEnFase: 2, blindaje: 6 }),
      pieza('nucleoCentral', 'Núcleo central', 0, 0, 16, 16, 46, 3000, 'core', 'apuntado', { blindaje: 8 }),
    ],
    puntosDebiles: [
      debil('reactor', 0, -8, 12, 12, 2, 2, 'generador', 'reactor'),
      debil('nucleoExpuesto', 0, 0, 12, 12, 1.75, 3, 'nucleoCentral'),
    ],
    fases: [
      fase(0.75, 'Fortaleza blindada', 58, 'tierra', ['apuntado', 'alternado', 'frontal']),
      fase(0.50, 'Defensa perimetral', 46, 'tierra', ['lateral', 'cruzado', 'fragmentada', 'secuencial']),
      fase(0.25, 'Reactor activo', 36, 'tierra', ['energia', 'laser', 'abanico', 'circular'], { transformacion: 1, avisoLargo: true }),
      fase(0, 'Colapso estructural', 28, 'lento', ['laser', 'fragmentada', 'pesado', 'rafaga'], { humo: true }),
    ],
    transformaciones: { 2: { nombre: 'Compartimientos abiertos', duracion: 60, w: 84, h: 52, patrones: ['energia', 'laser', 'abanico'] } },
    escudo: null,
    eventos: ['jefe:advertencia', 'jefe:entrada', 'jefe:combate', 'jefe:fase', 'jefe:transformacion', 'jefe:critico', 'jefe:componente', 'jefe:derrota'],
    musica: 'jefe:musica:b02-coloso', sonidos: ['jefe:advertencia', 'jefe:entrada', 'jefe:transformacion', 'jefe:componente', 'jefe:derrota'],
    efectos: ['polvo', 'fragmentos', 'explosionesTerrestres', 'humoIntenso', 'ondaExpansiva'],
    recompensas: { puntos: 32000, premio: 'V', componentes: 2800, rendimiento: true, capitulo: 'selva' },
    aparicion: 'al terminar el scroll del nivel 10; ocupa solo caminos y plataformas compatibles',
    finalizacion: 'colapso de estructuras y destrucción progresiva del núcleo',
    destruccion: secuencia(['desactivarArmamento', 'destruirOrugas', 'perderTorretas', 'colapsoEstructuras', 'explosionesInternas', 'humoIntenso', 'fragmentos', 'destruccionNucleo', 'explosionFinal', 'recuperacion']),
  },

  'b03-anubis': {
    id: 'b03-anubis', nombre: 'Anubis', encuentro: 'El gigante del desierto', etapa14: true,
    descripcion: 'Máquina experimental de seis patas mecánicas, blindaje dorado y negro y módulos energéticos.',
    nivel: 15, capitulo: 'desierto', tipo: 'asesino', w: 74, h: 46, hp: 430, puntos: 42000, aviso: 36,
    movimiento: 'mecanico', velocidad: 0.72,
    anclas: { nariz: [0, 20], reactor: [0, -10], nucleo: [0, 0] },
    componentes: [
      pieza('pata1', 'Pata mecánica 1', -30, -14, 10, 12, 24, 1500, 'components', 'ninguno'),
      pieza('pata2', 'Pata mecánica 2', -18, -14, 10, 12, 24, 1500, 'components', 'ninguno'),
      pieza('pata3', 'Pata mecánica 3', -6, -14, 10, 12, 24, 1500, 'components', 'ninguno'),
      pieza('pata4', 'Pata mecánica 4', 6, -14, 10, 12, 24, 1500, 'components', 'ninguno'),
      pieza('pata5', 'Pata mecánica 5', 18, -14, 10, 12, 24, 1500, 'components', 'ninguno'),
      pieza('pata6', 'Pata mecánica 6', 30, -14, 10, 12, 24, 1500, 'components', 'ninguno'),
      pieza('torretaIzq', 'Torreta izquierda', -22, 6, 12, 12, 32, 2200, 'turrets', 'frontal'),
      pieza('torretaDer', 'Torreta derecha', 22, 6, 12, 12, 32, 2200, 'turrets', 'frontal'),
      pieza('generadorIzq', 'Módulo energético izquierdo', -14, -4, 14, 12, 34, 2400, 'components', 'energia', { blindaje: 6 }),
      pieza('generadorDer', 'Módulo energético derecho', 14, -4, 14, 12, 34, 2400, 'components', 'energia', { blindaje: 6 }),
      pieza('generadorEscudo', 'Generador defensivo', 0, -10, 15, 13, 40, 2800, 'components', 'onda', { blindaje: 8 }),
      pieza('nucleoCentral', 'Núcleo central', 0, 0, 16, 16, 50, 3400, 'core', 'apuntado', { blindaje: 10 }),
    ],
    puntosDebiles: [
      debil('generadores', 0, -4, 12, 12, 2, 3, 'generadorIzq', 'reactor'),
      debil('nucleoExpuesto', 0, 0, 12, 12, 2, 3, 'nucleoCentral'),
    ],
    fases: [
      fase(0.75, 'Máquina de asedio', 56, 'mecanico', ['pesado', 'frontal', 'alternado']),
      fase(0.50, 'Defensa energética', 44, 'mecanico', ['energia', 'abanico', 'circular'], { escudo: true }),
      fase(0.25, 'Transformación', 36, 'rapido', ['energia', 'onda', 'circular', 'cruzado'], { transformacion: 1 }),
      fase(0, 'Reactor crítico', 26, 'rapido', ['onda', 'plasma', 'rafaga', 'laser'], { humo: true }),
    ],
    transformaciones: { 2: { nombre: 'Blindaje abierto', duracion: 66, w: 86, h: 52, patrones: ['energia', 'onda', 'circular'] } },
    escudo: { desdeFase: 1, hastaFase: 3, capacidad: 70, periodo: 300, ventana: 90, generador: 'generadorEscudo' },
    eventos: ['jefe:advertencia', 'jefe:entrada', 'jefe:combate', 'jefe:fase', 'jefe:transformacion', 'jefe:escudo', 'jefe:critico', 'jefe:componente', 'jefe:derrota'],
    musica: 'jefe:musica:b03-anubis', sonidos: ['jefe:advertencia', 'jefe:transformacion', 'jefe:escudo', 'jefe:componente', 'jefe:derrota'],
    efectos: ['polvo', 'chispas', 'escudo', 'ondaEnergetica', 'fragmentos', 'inestabilidad'],
    recompensas: { puntos: 42000, premio: 'V', componentes: 3400, rendimiento: true, capitulo: 'desierto' },
    aparicion: 'al terminar el scroll del nivel 15; el escudo avisa sus ventanas de vulnerabilidad',
    finalizacion: 'colapso de patas, destrucción del reactor y explosión final',
    destruccion: secuencia(['desactivarArmamento', 'colapsoPatas', 'perderBlindaje', 'polvo', 'fragmentos', 'explosionesInternas', 'destruirGeneradores', 'reactorCritico', 'explosionFinal', 'recuperacion'], 15),
  },

  'b04-omega': {
    id: 'b04-omega', nombre: 'Omega', encuentro: 'La gran escuadra', etapa14: true,
    descripcion: 'La mayor superfortaleza aérea de la campaña: ocho motores, alas desplegables, módulos independientes y núcleo de plasma.',
    nivel: 20, capitulo: 'noche', tipo: 'superfortaleza', w: 88, h: 52, hp: 620, puntos: 60000, aviso: 40,
    movimiento: 'aire', velocidad: 0.6,
    anclas: { nariz: [0, 24], nucleo: [0, 0], alaIzq: [-38, 0], alaDer: [38, 0] },
    componentes: [
      ...[-28, -20, -12, -4, 4, 12, 20, 28].map((dx, i) => pieza('motor' + (i + 1), 'Motor ' + (i + 1), dx, 16, 9, 9, 26, 1600, 'engines', 'alternado')),
      ...[-26, -8, 8, 26].map((dx, i) => pieza('torreta' + (i + 1), 'Torreta ' + (i + 1), dx, -4, 12, 12, 34, 2200, 'turrets', 'coordinado')),
      pieza('alaIzq', 'Ala izquierda', -38, 0, 16, 14, 40, 2600, 'components', 'lateral', { apareceEnFase: 2 }),
      pieza('alaDer', 'Ala derecha', 38, 0, 16, 14, 40, 2600, 'components', 'lateral', { apareceEnFase: 2 }),
      pieza('moduloEnergiaIzq', 'Módulo de energía izquierdo', -16, -14, 14, 12, 38, 2600, 'components', 'energia', { blindaje: 6 }),
      pieza('moduloEnergiaDer', 'Módulo de energía derecho', 16, -14, 14, 12, 38, 2600, 'components', 'energia', { blindaje: 6 }),
      pieza('generadorEscudo', 'Generador de escudo', 0, -14, 16, 14, 48, 3200, 'components', 'onda', { blindaje: 8 }),
      pieza('nucleoPlasma', 'Núcleo central de plasma', 0, 0, 18, 18, 62, 4200, 'core', 'plasma', { blindaje: 12 }),
    ],
    puntosDebiles: [
      debil('generadores', 0, -14, 14, 12, 1.6, 2, 'generadorEscudo', 'reactor'),
      debil('nucleoPlasma', 0, 0, 14, 14, 2, 3, 'nucleoPlasma'),
    ],
    fases: [
      fase(0.80, 'Aproximación', 52, 'aire', ['coordinado', 'lateral', 'abanico', 'frontal']),
      fase(0.60, 'Defensa total', 42, 'aire', ['cruzado', 'circular', 'secuencial'], { escudo: true }),
      fase(0.40, 'Transformación', 34, 'rapido', ['coordinado', 'abanico', 'onda', 'circular'], { transformacion: 1 }),
      fase(0.20, 'Núcleo de plasma', 28, 'rapido', ['laser', 'onda', 'rafaga', 'plasma'], { avisoLargo: true }),
      fase(0, 'Omega crítico', 22, 'rapido', ['laser', 'circular', 'abanico', 'coordinado', 'rafaga'], { humo: true }),
    ],
    transformaciones: { 2: { nombre: 'Alas desplegadas', duracion: 72, w: 100, h: 56, patrones: ['coordinado', 'abanico', 'onda'] } },
    escudo: { desdeFase: 1, hastaFase: 2, capacidad: 90, periodo: 360, ventana: 110, generador: 'generadorEscudo' },
    eventos: ['jefe:advertencia', 'jefe:entrada', 'jefe:combate', 'jefe:fase', 'jefe:transformacion', 'jefe:escudo', 'jefe:critico', 'jefe:componente', 'jefe:derrota', 'jefe:victoria'],
    musica: 'jefe:musica:b04-omega', sonidos: ['jefe:advertencia', 'jefe:entrada', 'jefe:transformacion', 'jefe:escudo', 'jefe:componente', 'jefe:derrota', 'jefe:victoria'],
    efectos: ['luz', 'humo', 'energia', 'ondasExpansivas', 'fragmentos', 'iluminacionDinamica'],
    recompensas: { puntos: 60000, premio: 'V', componentes: 4200, rendimiento: true, capitulo: 'noche', desbloqueo: 'evento:etapa15:hangar' },
    aparicion: 'al terminar el scroll del nivel 20; entrada cinematográfica con enfoque y vibración moderada',
    finalizacion: 'desactivación de armamento, pérdida de motores y alas, colapso del núcleo y finalización de campaña',
    destruccion: secuencia([
      'desactivarArmamento', 'destruirMotores', 'perderAlasComponentes', 'explosionesInternas', 'colapsoNucleo',
      'explosionPrincipal', 'dispersionFragmentos', 'desaparicionProgresiva', 'recuperacionEscenario', 'finalizacionCampana',
    ], 16),
  },
};

export const NIVEL_A_JEFE = Object.fromEntries(Object.values(JEFES14).map(d => [d.nivel, d.id]));

/** El jefe experimental asignado a un nivel, o null en los niveles sin jefe principal. */
export function jefe14De(n) {
  return NIVEL_A_JEFE[n] ?? null;
}

/** Índice de fase a partir de la fracción de vida total restante. */
export function fase14De(b, def) {
  const fraccion = Math.max(0, b.hp / b.hpMax);
  const i = def.fases.findIndex(f => fraccion > f.hasta);
  return i < 0 ? def.fases.length - 1 : i;
}
