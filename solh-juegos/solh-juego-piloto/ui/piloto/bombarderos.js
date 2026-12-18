// LH Piloto: registro de bombarderos enemigos (etapa 4). Datos puros, sin DOM: los usan la simulación (mundo.js, niveles.js) y el dibujo (dibujo.js).
// Cada modelo declara su caja de choque, vida, puntos, nivel mínimo, probabilidad de premio, motores, puntos de disparo (anclados dentro del sprite),
// su patrón de movimiento y su patrón de ataque. Los patrones están implementados una sola vez en mundo.js y se eligen por nombre.
//
// Valores del pedido de la etapa 4 (vida «base»: se suma 1 cada tres niveles, como en el bombardero original); sujetos a balance.
// Medidas en unidades lógicas (pantalla de 240×320). `ancho`: ancho con que se dibuja el sprite (no es la caja de choque).
export const BOMBARDEROS = {
  bombardero: {
    id: 'B-01', nombre: 'Clásico', hoja: 'classic', w: 30, h: 20, ancho: 36, hp: 18, puntos: 2000, nivelMin: 4, premio: 0.35,
    motores: [{ dx: -12, dy: 1 }, { dx: -5, dy: 0 }, { dx: 5, dy: 0 }, { dx: 12, dy: 1 }],
    puntosDisparo: { nariz: { dx: 0, dy: 8 } },
    movimiento: { tipo: 'cruce', vy: 0.45, amplitud: 40, w: 0.01, permanencia: 420, retiro: 0.55 }, // conserva el comportamiento original (~7 s en pantalla)
    ataque: { tipo: 'abanico3' }, aviso: false,
  },
  bpesado: {
    id: 'B-02', nombre: 'Pesado', hoja: 'heavy', w: 34, h: 22, ancho: 40, hp: 30, puntos: 3000, nivelMin: 6, premio: 0.40,
    motores: [{ dx: -13, dy: 2 }, { dx: -6, dy: 0 }, { dx: 6, dy: 0 }, { dx: 13, dy: 2 }],
    puntosDisparo: { izq: { dx: -10, dy: 6 }, der: { dx: 10, dy: 6 } },
    movimiento: { tipo: 'cruce', vy: 0.3, amplitud: 32, w: 0.007, permanencia: 520, retiro: 0.45 },
    ataque: { tipo: 'rafagaDoble', ciclo: 1.3 }, aviso: true,
  },
  bnaval: {
    id: 'B-03', nombre: 'Naval', hoja: 'naval', w: 30, h: 20, ancho: 34, hp: 25, puntos: 2500, nivelMin: 8, premio: 0.35,
    motores: [{ dx: -9, dy: 1 }, { dx: 9, dy: 1 }],
    puntosDisparo: { izq: { dx: -14, dy: 2 }, der: { dx: 14, dy: 2 } },
    movimiento: { tipo: 'diagonal', vx: 0.6, vy: 0.5 },
    ataque: { tipo: 'alternado', ciclo: 0.8 }, aviso: true,
  },
  bfortaleza: {
    id: 'B-04', nombre: 'Fortaleza', hoja: 'fortress', w: 44, h: 26, ancho: 52, hp: 45, puntos: 4500, nivelMin: 11, premio: 0.45,
    motores: [{ dx: -20, dy: 1 }, { dx: -13, dy: 0 }, { dx: -6, dy: -1 }, { dx: 6, dy: -1 }, { dx: 13, dy: 0 }, { dx: 20, dy: 1 }],
    puntosDisparo: { nariz: { dx: 0, dy: 10 } },
    movimiento: { tipo: 'cruce', vy: 0.3, amplitud: 46, w: 0.006, permanencia: 560, retiro: 0.45 },
    ataque: { tipo: 'abanico5', ciclo: 1.5 }, aviso: true,
  },
  bfantasma: {
    id: 'B-05', nombre: 'Fantasma', hoja: 'phantom', w: 34, h: 22, ancho: 40, hp: 35, puntos: 4000, nivelMin: 16, premio: 0.40,
    motores: [{ dx: -12, dy: 2 }, { dx: -5, dy: 0 }, { dx: 5, dy: 0 }, { dx: 12, dy: 2 }],
    puntosDisparo: { izq: { dx: -10, dy: 6 }, der: { dx: 10, dy: 6 } },
    movimiento: { tipo: 'fantasma', vx: 1.1, vy: 0.45, cambio: 150 },
    ataque: { tipo: 'intermitente', ciclo: 1.6 }, aviso: true,
  },
  btitan: {
    id: 'B-06', nombre: 'Titán', hoja: 'titan', w: 48, h: 28, ancho: 56, hp: 60, puntos: 6000, nivelMin: 18, premio: 0.50,
    motores: [{ dx: -22, dy: 1 }, { dx: -14, dy: 0 }, { dx: -6, dy: -1 }, { dx: 6, dy: -1 }, { dx: 14, dy: 0 }, { dx: 22, dy: 1 }],
    puntosDisparo: { izq: { dx: -18, dy: 4 }, der: { dx: 18, dy: 4 }, nariz: { dx: 0, dy: 10 } },
    movimiento: { tipo: 'posiciones', vy: 0.35, posiciones: [0.25, 0.75, 0.5], cada: 200, permanencia: 600, retiro: 0.5 },
    ataque: { tipo: 'combinado', ciclo: 1.1 }, aviso: true,
  },
};

export const TIPOS_BOMBARDERO = Object.keys(BOMBARDEROS);
export const esBombardero = tipo => tipo in BOMBARDEROS;
/** Vida de un bombardero en un nivel: la base más 1 cada tres niveles (como el original). */
export const vidaBombardero = (tipo, nivel) => BOMBARDEROS[tipo].hp + Math.floor(nivel / 3);

/** Pasos que se muestra la advertencia de entrada antes de que aparezca un bombardero grande (discreta: una flecha en el borde superior). */
export const AVISO_ENTRADA = 70;
/** Pasos de la secuencia de destrucción (explosiones sucesivas) antes de quitar la entidad. */
export const DURACION_DESTRUCCION = 70;

/** Estado visual de daño según el porcentaje de vida: 0 intacto (100–76 %), 1 leve (75–51), 2 humo intermitente (50–26), 3 humo intenso y fuego (25–1). */
export function estadoDano(hp, hpMax) {
  if (hp <= 0) return 4; // destrucción
  const p = hp / hpMax;
  return p > 0.75 ? 0 : p > 0.5 ? 1 : p > 0.25 ? 2 : 3;
}

/** Nivel mínimo del primer bombardero nuevo (los niveles anteriores no ven bombarderos grandes nuevos). */
export const NIVEL_MIN = Object.fromEntries(TIPOS_BOMBARDERO.map(t => [t, BOMBARDEROS[t].nivelMin]));
