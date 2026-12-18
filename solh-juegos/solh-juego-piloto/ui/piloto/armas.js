// LH Piloto: registro central de armas, proyectiles y patrones de disparo (etapa 6). Solo datos y funciones puras, sin estado ni DOM:
// el motor (proyectiles.js) los interpreta y el dibujo (dibujoProyectiles.js) los pinta. Agregar un arma o un proyectil es agregar una entrada acá;
// el bucle principal (mundo.js) no cambia.
//
// Unidades: posiciones y cajas en píxeles lógicos (240×320); velocidades en píxeles por paso; tiempos en pasos de simulación (1/60 s).
// Las cajas de choque son propias de cada proyectil: NO salen del tamaño del dibujo (los brillos, halos y estelas no chocan).
// Etapa 15: la tabla de potencia puede venir del registro de aeronaves; sin `avion`, se usa la tabla original (campaña 1.0).
import { POTENCIAS_AVION } from './aviones.js';

/**
 * Familias de proyectiles. Campos:
 * - propietario: 'aliado' | 'enemigo'.        - forma: cómo se dibuja (trazadora, bola, rombo, misil, haz, anillo, onda, mina…).
 * - color: nombre de la paleta (ver COLORES).  - celda: tamaño de la celda gráfica de referencia (8, 16, 32, 32×64 o 64).
 * - caja: { w, h } de choque.                  - dano: daño por impacto (o por toque del haz).
 * - vel: velocidad por omisión.                - vida: pasos antes de desaparecer (0: hasta salir de la pantalla).
 * - penetra: cuántos blancos más atraviesa (cada uno una sola vez).
 * - barrido: comprueba el segmento recorrido en el paso (proyectiles rápidos que podrían saltarse una caja).
 * - aceleracion: se suma a la velocidad cada paso (hasta velMax).
 * - guiado: { giro (rad/paso), busca (pasos entre búsquedas), sigue (pasos que persigue antes de seguir recto) }.
 * - crece: { de, a, en } la caja (ancho) crece de `de` a `a` en `en` pasos (pulsos y ondas).
 * - fragmenta: { en, n, vel, tipo } a los `en` pasos se parte en `n` proyectiles en círculo.
 * - haz: { ancho, carga, activo, toque } láser: `carga` pasos de aviso sin daño, `activo` pasos de daño, un toque cada `toque` pasos por blanco.
 * - hp: si tiene, el jugador lo puede destruir a balazos (minas).
 * - estela: tipo de estela del dibujo ('humo', 'corta', 'chispas', null).
 * - impacto: efecto al pegar (ver IMPACTOS).
 */
export const PROYECTILES = {
  // ------------------------------------------------ aliados (amarillo, dorado, verde, celeste, blanco)
  ametralladora: { propietario: 'aliado', nombre: 'Bala de ametralladora', forma: 'trazadora', color: 'amarillo', celda: 8, caja: { w: 3, h: 6 }, dano: 1, vel: 5, vida: 0, penetra: 0, impacto: 'metalico' },
  canon: { propietario: 'aliado', nombre: 'Obús de cañón', forma: 'obus', color: 'dorado', celda: 16, caja: { w: 5, h: 7 }, dano: 4, vel: 4, vida: 0, penetra: 0, impacto: 'pesado', estela: 'chispas' },
  plasma: { propietario: 'aliado', nombre: 'Plasma', forma: 'plasma', color: 'celeste', celda: 16, caja: { w: 4, h: 6 }, dano: 2, vel: 4.5, vida: 0, penetra: 0, impacto: 'energetico', estela: 'corta' },
  laser: { propietario: 'aliado', nombre: 'Láser concentrado', forma: 'haz', color: 'verde', celda: 16, caja: { w: 5, h: 0 }, dano: 1, vel: 0, vida: 0, penetra: 99, impacto: 'laser', haz: { ancho: 5, carga: 14, activo: 48, toque: 5 } },
  misil: { propietario: 'aliado', nombre: 'Misil guiado', forma: 'misil', color: 'blanco', celda: '32x64', caja: { w: 3, h: 5 }, dano: 3, vel: 2.2, velMax: 3.6, aceleracion: 0.06, vida: 150, penetra: 0, impacto: 'misil', estela: 'humo', guiado: { giro: 0.07, busca: 8, sigue: 150 } },
  pulso: { propietario: 'aliado', nombre: 'Pulso', forma: 'anillo', color: 'violetaAliado', celda: 32, caja: { w: 4, h: 4 }, dano: 1, vel: 3.2, vida: 90, penetra: 2, impacto: 'energetico', crece: { de: 4, a: 12, en: 30 } },
  super: { propietario: 'aliado', nombre: 'Onda dorada LH', forma: 'onda', color: 'dorado', celda: 64, caja: { w: 12, h: 6 }, dano: 3, vel: 3, vida: 90, penetra: 99, impacto: 'energetico', crece: { de: 12, a: 150, en: 60 } }, // la onda llega a cubrir casi todo el ancho

  // ------------------------------------------------ enemigos (rojo, naranja, violeta, magenta)
  // `circular` y `misil` (de superficie) son los proyectiles de la versión 1.0: su caja y su movimiento no cambian.
  circular: { propietario: 'enemigo', nombre: 'Bala circular', forma: 'bola', color: 'magenta', celda: 8, caja: { w: 3, h: 3 }, dano: 1, vel: 2, vida: 0, penetra: 0, impacto: 'metalico' },
  rapida: { propietario: 'enemigo', nombre: 'Bala rápida', forma: 'dardo', color: 'rojo', celda: 8, caja: { w: 2, h: 4 }, dano: 1, vel: 4.2, vida: 0, penetra: 0, barrido: true, impacto: 'metalico' },
  pesada: { propietario: 'enemigo', nombre: 'Proyectil pesado', forma: 'bolaGrande', color: 'naranja', celda: 16, caja: { w: 6, h: 6 }, dano: 1, vel: 1.3, vida: 0, penetra: 0, impacto: 'pesado' },
  energia: { propietario: 'enemigo', nombre: 'Proyectil energético', forma: 'rombo', color: 'violeta', celda: 16, caja: { w: 4, h: 4 }, dano: 1, vel: 1.8, vida: 0, penetra: 0, impacto: 'energetico' },
  misilEnemigo: { propietario: 'enemigo', nombre: 'Misil', forma: 'misil', color: 'naranja', celda: '32x64', caja: { w: 3, h: 3 }, dano: 1, vel: 1.6, vida: 0, penetra: 0, impacto: 'misil', estela: 'humo' },
  perseguidor: { propietario: 'enemigo', nombre: 'Misil perseguidor', forma: 'misil', color: 'rojo', celda: '32x64', caja: { w: 3, h: 4 }, dano: 1, vel: 1.25, vida: 260, penetra: 0, impacto: 'misil', estela: 'humo', hp: 1, guiado: { giro: 0.035, busca: 1, sigue: 110 } },
  cohete: { propietario: 'enemigo', nombre: 'Cohete', forma: 'cohete', color: 'naranja', celda: '32x64', caja: { w: 3, h: 5 }, dano: 1, vel: 0.5, velMax: 3.4, aceleracion: 0.05, vida: 0, penetra: 0, barrido: true, impacto: 'misil', estela: 'humo' },
  mina: { propietario: 'enemigo', nombre: 'Mina flotante', forma: 'mina', color: 'rojo', celda: 16, caja: { w: 6, h: 6 }, dano: 1, vel: 0.45, vida: 480, penetra: 0, impacto: 'pesado', hp: 2 },
  laserEnemigo: { propietario: 'enemigo', nombre: 'Láser', forma: 'haz', color: 'magenta', celda: 16, caja: { w: 5, h: 0 }, dano: 1, vel: 0, vida: 0, penetra: 99, impacto: 'laser', haz: { ancho: 5, carga: 45, activo: 40, toque: 1 } },
  onda: { propietario: 'enemigo', nombre: 'Onda energética', forma: 'onda', color: 'violeta', celda: 64, caja: { w: 4, h: 3 }, dano: 1, vel: 1.1, vida: 200, penetra: 0, impacto: 'energetico', crece: { de: 4, a: 26, en: 120 } },
  fragmentada: { propietario: 'enemigo', nombre: 'Proyectil fragmentado', forma: 'bolaGrande', color: 'magenta', celda: 16, caja: { w: 5, h: 5 }, dano: 1, vel: 1.2, vida: 0, penetra: 0, impacto: 'pesado', fragmenta: { en: 55, n: 8, vel: 1.3, tipo: 'circular' } },
};

/**
 * Paleta por color: borde oscuro, cuerpo, núcleo (y brillo exterior). Aliados en amarillo/dorado/verde/celeste/blanco y enemigos en rojo/naranja/
 * violeta/magenta: además de colores distintos, tienen formas distintas (trazadoras alargadas hacia arriba contra bolas, rombos y dardos hacia abajo).
 */
export const COLORES = {
  amarillo: { borde: '#5a3a00', cuerpo: '#ffe680', nucleo: '#ffffff', brillo: 'rgba(255,200,60,0.45)' },
  dorado: { borde: '#4a2800', cuerpo: '#ffc21e', nucleo: '#fff6c8', brillo: 'rgba(255,190,40,0.5)' },
  verde: { borde: '#0a3a10', cuerpo: '#6dff7a', nucleo: '#f0fff0', brillo: 'rgba(90,255,120,0.4)' },
  celeste: { borde: '#06304a', cuerpo: '#5ad8ff', nucleo: '#f0fcff', brillo: 'rgba(80,200,255,0.45)' },
  blanco: { borde: '#2a2e36', cuerpo: '#e8ecf2', nucleo: '#ffffff', brillo: 'rgba(255,255,255,0.4)' },
  violetaAliado: { borde: '#2a0a4a', cuerpo: '#c08cff', nucleo: '#ffffff', brillo: 'rgba(190,140,255,0.45)' },
  rojo: { borde: '#2a0004', cuerpo: '#ff3a3a', nucleo: '#ffe0d0', brillo: 'rgba(255,60,40,0.45)' },
  naranja: { borde: '#2a0a00', cuerpo: '#ff8a1e', nucleo: '#ffd23a', brillo: 'rgba(255,140,30,0.45)' },
  violeta: { borde: '#1a0030', cuerpo: '#a64bff', nucleo: '#f4e0ff', brillo: 'rgba(170,80,255,0.45)' },
  magenta: { borde: '#2a0a1e', cuerpo: '#ff4fa8', nucleo: '#ffffff', brillo: 'rgba(255,80,170,0.45)', alterno: '#ff7ac0' },
};

/** Efectos de impacto (los dibuja dibujoProyectiles.js con el sistema de partículas). La clase del blanco cambia los detalles. */
export const IMPACTOS = ['metalico', 'energetico', 'pesado', 'misil', 'laser'];
/** Clase del blanco: aeronave, vehiculo, embarcacion o estructura (para el efecto de impacto). */
export function claseDeBlanco(e) {
  if (!e?.sup) return 'aeronave';
  if (e.sup.categoria === 'agua') return 'embarcacion';
  return e.sup.movimiento?.tipo === 'fijo' ? 'estructura' : 'vehiculo';
}
// ---------------------------------------------------------------- armas del jugador

const boca = (dx, ang = 0, dy = -8) => ({ dx, dy, ang });
/** Bocas repartidas: `n` proyectiles en abanico de `dispersion` radianes, separados `sep` píxeles. */
export function repartir(n, dispersion, sep = 2) {
  return Array.from({ length: n }, (_, i) => { const k = n === 1 ? 0 : i / (n - 1) - 0.5; return boca(Math.round(k * sep * (n - 1) * 10) / 10, k * dispersion); });
}

/**
 * Armas. Campos del pedido: id, nombre, categoria, propietario, proyectil (tipo), dano, vel, cadencia (pasos entre disparos), recarga (pasos de espera
 * después de un haz o de una carga especial), cantidad, dispersion (rad), alcance (px; 0 = toda la pantalla), duracion (haz y superarma), penetracion,
 * sprite y animacion (los del proyectil), caja, impacto, fogonazo (efecto de disparo), sonido, desbloqueo (nivel; 0 = desde el principio) y especial.
 * `bocas` son los puntos de salida respecto del avión; si faltan, salen de `cantidad` y `dispersion`. Las escoltas siempre usan la ametralladora.
 */
export const ARMAS = {
  simple: { nombre: 'Ametralladora simple', categoria: 'ametralladora', proyectil: 'ametralladora', cadencia: 7, cantidad: 1, dispersion: 0, bocas: [boca(0)], fogonazo: 'amarillo', sonido: 'disparo', desbloqueo: 0 },
  doble: { nombre: 'Ametralladora doble', categoria: 'ametralladora', proyectil: 'ametralladora', cadencia: 7, cantidad: 2, dispersion: 0, bocas: [boca(-3), boca(3)], fogonazo: 'amarillo', sonido: 'disparo', desbloqueo: 0 },
  triple: { nombre: 'Ametralladora triple', categoria: 'ametralladora', proyectil: 'ametralladora', cadencia: 7, cantidad: 3, dispersion: 0.24, bocas: [boca(-4, -0.12), boca(0), boca(4, 0.12)], fogonazo: 'amarillo', sonido: 'disparo', desbloqueo: 0 },
  canon: { nombre: 'Cañón pesado', categoria: 'canon', proyectil: 'canon', cadencia: 16, cantidad: 1, dispersion: 0, bocas: [boca(0, 0, -9)], fogonazo: 'canon', sonido: 'canon', desbloqueo: 0 },
  abanico: { nombre: 'Disparo en abanico', categoria: 'ametralladora', proyectil: 'ametralladora', cadencia: 8, cantidad: 5, dispersion: 0.9, fogonazo: 'amarillo', sonido: 'disparo', desbloqueo: 0 },
  plasma: { nombre: 'Cañón de plasma', categoria: 'energia', proyectil: 'plasma', cadencia: 9, cantidad: 2, dispersion: 0, bocas: [boca(-3), boca(3)], fogonazo: 'celeste', sonido: 'plasma', desbloqueo: 0 },
  laser: { nombre: 'Láser concentrado', categoria: 'energia', proyectil: 'laser', cadencia: 1, cantidad: 1, dispersion: 0, bocas: [boca(0, 0, -9)], duracion: 48, recarga: 40, fogonazo: 'verde', sonido: 'laser', desbloqueo: 0, especial: 'haz' },
  misiles: { nombre: 'Misiles guiados', categoria: 'misil', proyectil: 'misil', cadencia: 30, cantidad: 2, dispersion: 0.5, bocas: [boca(-6, -0.25, -2), boca(6, 0.25, -2)], fogonazo: 'humo', sonido: 'misil', desbloqueo: 0, especial: 'guiado' },
  pulsos: { nombre: 'Cañón de pulsos', categoria: 'energia', proyectil: 'pulso', cadencia: 14, cantidad: 1, dispersion: 0, bocas: [boca(0)], fogonazo: 'violeta', sonido: 'pulso', desbloqueo: 0 },
  superarma: { nombre: 'Superarma LH', categoria: 'especial', proyectil: 'super', cadencia: 20, cantidad: 1, dispersion: 0, bocas: [boca(0, 0, -6)], duracion: 300, recarga: 0, fogonazo: 'dorado', sonido: 'superarma', desbloqueo: 0, especial: 'superarma' },
};
for (const [id, a] of Object.entries(ARMAS)) {
  const P = PROYECTILES[a.proyectil];
  a.id = id; a.propietario = 'aliado';
  a.bocas ??= repartir(a.cantidad, a.dispersion);
  a.dano ??= P.dano; a.vel ??= P.vel; a.recarga ??= 0; a.alcance ??= 0; a.duracion ??= P.vida; a.penetracion ??= P.penetra;
  a.sprite ??= P.forma; a.animacion ??= P.forma; a.caja ??= P.caja; a.impacto ??= P.impacto;
}

/**
 * Niveles de potencia. Cada nivel es una lista de grupos { arma, bocas?, cadencia? }: el primero dispara con el botón y la cadencia del avión;
 * los demás (por ejemplo, los misiles del nivel máximo) llevan su propio contador.
 * - original: los cuatro niveles de la versión 1.0, idénticos (las mismas balas, en los mismos lugares). Es la configuración por omisión.
 * - ampliada: ocho niveles (se activa con la configuración `potencia: 'ampliada'`; no reemplaza a la original hasta validar el balance).
 */
const AM = 'simple';
export const POTENCIAS = {
  original: [
    [{ arma: AM, bocas: [boca(0)] }],
    [{ arma: AM, bocas: [boca(-3), boca(3)] }],
    [{ arma: AM, bocas: [boca(-3), boca(3), boca(-5, -0.2), boca(5, 0.2)] }],
    [{ arma: AM, bocas: [boca(-4), boca(0), boca(4), boca(-6, -0.22), boca(6, 0.22)] }],
  ],
  ampliada: [
    [{ arma: 'simple' }],
    [{ arma: 'doble' }],
    [{ arma: 'triple' }],
    [{ arma: AM, bocas: [boca(-4), boca(0), boca(4), boca(-6, -0.22), boca(6, 0.22)] }], // reforzado (el nivel 4 original)
    [{ arma: 'abanico' }],
    [{ arma: 'plasma' }],
    [{ arma: 'plasma', bocas: [boca(-5, -0.1), boca(0), boca(5, 0.1)] }], // plasma reforzado
    [{ arma: 'plasma', bocas: [boca(-5, -0.1), boca(0), boca(5, 0.1)] }, { arma: 'misiles' }], // armamento máximo: plasma reforzado + misiles
  ],
};
export const NOMBRES_POTENCIA = {
  original: ['Simple', 'Doble', 'Doble con laterales', 'Quíntuple'],
  ampliada: ['Disparo simple', 'Disparo doble', 'Disparo triple', 'Disparo reforzado', 'Disparo en abanico', 'Plasma', 'Plasma reforzado', 'Armamento máximo'],
};

/** Configuración de armamento de una partida (lo que no se indique queda como en la versión 1.0). */
export const CONFIG_ARMAS = {
  potencia: 'original', // 'original' (4 niveles) | 'ampliada' (8)
  avion: null, // etapa 15: id del registro de aeronaves (null: tabla original, sin cambios)
  arma: null, // desarrollo: fuerza un arma del registro en todos los niveles (null: la del nivel de potencia)
  superarma: false, // desarrollo: habilita la superarma (se activa con `entrada.especial`)
  cargasSuper: 0, // cargas de la superarma al empezar
  maxBalasEnemigas: 220, // tope de proyectiles enemigos en pantalla (el de la 1.0); las pruebas de estrés lo suben
};
export const configArmas = (c = {}) => ({ ...CONFIG_ARMAS, ...c });

/** Los grupos de disparo de este momento: según el arma forzada (desarrollo) o el nivel de potencia. */
export function gruposDe(armas, potencia) {
  if (armas.arma) return [{ arma: armas.arma }];
  const tabla = POTENCIAS_AVION[armas.avion] ?? POTENCIAS[armas.potencia] ?? POTENCIAS.original;
  return tabla[Math.max(1, Math.min(tabla.length, potencia)) - 1];
}
export const potenciaMaxima = armas => (POTENCIAS_AVION[armas.avion] ?? POTENCIAS[armas.potencia] ?? POTENCIAS.original).length;

// ---------------------------------------------------------------- patrones de disparo enemigos

/**
 * Patrones reutilizables. Cada patrón recibe el origen { x, y }, el ángulo hacia el jugador (`ang`) y sus opciones, y llama a `emitir(x, y, ang, vel,
 * tipo)` una vez por proyectil (en el paso actual). Los que duran varios pasos (ráfaga, espiral, secuencial, coordinado) devuelven un programa
 * { pasos, cada, paso(k) } que el motor ejecuta en los pasos siguientes. Las opciones por omisión son seguras: dejan huecos por donde pasar.
 *
 * Las fórmulas de `abanico` y `circular` son exactamente las de la versión 1.0 (las usa la campaña: mismas trayectorias).
 */
export const PATRONES = {
  frontal: (o, { vel = 2, tipo = 'circular' } = {}, emitir) => emitir(o.x, o.y, Math.PI / 2, vel, tipo),
  apuntado: (o, { ang, vel = 2, tipo = 'circular' } = {}, emitir) => emitir(o.x, o.y, ang, vel, tipo),
  doble: (o, { ang, vel = 2, sep = 4, tipo = 'circular' } = {}, emitir) => { for (const l of [-1, 1]) emitir(o.x + l * sep, o.y, ang, vel, tipo); },
  triple: (o, { ang, vel = 2, apertura = 0.35, tipo = 'circular' } = {}, emitir) => PATRONES.abanico(o, { ang, n: 3, apertura, vel, tipo }, emitir),
  abanico: (o, { ang, n = 5, apertura = 1.0, vel = 2, tipo = 'circular' } = {}, emitir) => {
    for (let i = 0; i < n; i++) emitir(o.x, o.y, ang + (n === 1 ? 0 : (i / (n - 1) - 0.5) * apertura), vel, tipo);
  },
  circular: (o, { n = 10, giro = 0, vel = 1.6, tipo = 'circular' } = {}, emitir) => {
    for (let i = 0; i < n; i++) emitir(o.x, o.y, (i / n) * Math.PI * 2 + giro, vel, tipo);
  },
  cruzado: (o, { vel = 1.8, giro = 0, tipo = 'circular' } = {}, emitir) => { for (let i = 0; i < 4; i++) emitir(o.x, o.y, giro + Math.PI / 4 + (i * Math.PI) / 2, vel, tipo); },
  ondas: (o, { ang, vel = 1.1, tipo = 'onda' } = {}, emitir) => emitir(o.x, o.y, ang, vel, tipo),
  fragmentado: (o, { ang, vel = 1.2, tipo = 'fragmentada' } = {}, emitir) => emitir(o.x, o.y, ang, vel, tipo),
  // Programas (varios pasos): `paso(k, c)` corre en el paso k (0, 1, …) con c = { ang: ángulo actual al jugador desde el origen, emitir, apuntar(x, y) }.
  rafaga: (o, { n = 3, cada = 6, vel = 2.2, tipo = 'rapida' } = {}) => ({ pasos: n, cada, paso: (k, c) => c.emitir(o.x, o.y, c.ang, vel, tipo) }),
  espiral: (o, { brazos = 2, vueltas = 1, cada = 6, vel = 1.5, tipo = 'energia' } = {}) => ({
    pasos: Math.round(vueltas * 12), cada,
    paso: (k, c) => { for (let b = 0; b < brazos; b++) c.emitir(o.x, o.y, (k / 12) * Math.PI * 2 + (b * Math.PI * 2) / brazos, vel, tipo); },
  }),
  alternado: (o, { n = 4, cada = 10, sep = 8, vel = 2, tipo = 'circular' } = {}) => ({ pasos: n, cada, paso: (k, c) => { const x = o.x + (k % 2 ? sep : -sep); c.emitir(x, o.y, c.apuntar(x, o.y), vel, tipo); } }),
  secuencial: (o, { cada = 24, vel = 1.8 } = {}) => ({
    pasos: 3, cada,
    paso: (k, c) => {
      if (k === 0) PATRONES.triple(o, { ang: c.ang, vel, tipo: 'circular' }, c.emitir);
      else if (k === 1) PATRONES.abanico(o, { ang: c.ang, n: 5, apertura: 1.0, vel, tipo: 'energia' }, c.emitir);
      else c.emitir(o.x, o.y, c.ang, vel * 0.8, 'pesada');
    },
  }),
  coordinado: (o, { cada = 16, sep = 40, vel = 1.8 } = {}) => ({
    // Varias bocas separadas atacan en orden (izquierda, centro, derecha): nunca todas a la vez.
    pasos: 3, cada,
    paso: (k, c) => { const x = o.x + (k - 1) * sep; c.emitir(x, o.y, c.apuntar(x, o.y), vel, 'circular'); },
  }),
  // Especiales (con aviso propio en el proyectil):
  laser: (o, { tipo = 'laserEnemigo' } = {}, emitir) => emitir(o.x, o.y, Math.PI / 2, 0, tipo),
  misiles: (o, { ang, vel = 1.25, tipo = 'perseguidor', n = 2, sep = 8 } = {}, emitir) => { for (let i = 0; i < n; i++) emitir(o.x + (i - (n - 1) / 2) * sep, o.y, ang, vel, tipo); },
  cohetes: (o, { n = 3, sep = 10, tipo = 'cohete' } = {}, emitir) => { for (let i = 0; i < n; i++) emitir(o.x + (i - (n - 1) / 2) * sep, o.y, Math.PI / 2, PROYECTILES[tipo].vel, tipo); },
  minas: (o, { n = 3, sep = 30, tipo = 'mina' } = {}, emitir) => { for (let i = 0; i < n; i++) emitir(o.x + (i - (n - 1) / 2) * sep, o.y, Math.PI / 2, PROYECTILES[tipo].vel, tipo); },
};
/** Patrones que exige el pedido (los demás de PATRONES son ataques especiales de las familias nuevas). */
export const PATRONES_PEDIDOS = ['frontal', 'apuntado', 'doble', 'triple', 'abanico', 'rafaga', 'circular', 'espiral', 'alternado', 'cruzado', 'ondas', 'fragmentado', 'secuencial', 'coordinado'];

/**
 * Hueco mínimo (px) entre dos proyectiles vecinos de un patrón a `distancia` del origen: con el avión de LH (caja 4×4) y balas de 3 px, un hueco de
 * 8 px o más deja pasar. Las pruebas lo verifican para cada patrón con sus opciones por omisión (sin situaciones inevitables).
 */
export function huecoMinimo(angulos, distancia) {
  const a = [...angulos].sort((x, y) => x - y);
  if (a.length < 2) return Infinity;
  let min = Infinity;
  for (let i = 1; i < a.length; i++) min = Math.min(min, (a[i] - a[i - 1]) * distancia);
  return min;
}
