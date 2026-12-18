// LH Piloto: los 20 niveles. Cada nivel se genera siempre igual a partir de su número (semilla fija): el terreno que pasa por debajo y la lista de
// oleadas, que aparecen cuando el scroll llega a su posición. Cada cinco niveles cambia el escenario y el último de cada tramo termina con un jefe.
import { ANCHO, ALTO, CELDA, ULTIMO_NIVEL } from './constantes.js';
import { TIPOS_BOMBARDERO, NIVEL_MIN } from './bombarderos.js';

export const NOMBRES = [
  'Mar abierto', 'Archipiélago', 'Arrecife', 'Bahía de las gaviotas', 'La fortaleza del mar',
  'Costa verde', 'Selva espesa', 'Río ancho', 'Manglar', 'El coloso de la selva',
  'Dunas', 'Oasis', 'Cañones', 'Tormenta de arena', 'El gigante del desierto',
  'Mar nocturno', 'Tormenta', 'Rayos', 'Último frente', 'La gran escuadra',
];

/** Clases de celda del mapa. */
export const C = { HONDO: 0, BAJO: 1, ARENA: 2, TIERRA: 3, DENSO: 4 };

/** Escenarios: colores de cada clase de celda (dos tonos para dar textura) y cómo se reparte el terreno. */
export const TEMAS = [
  { id: 'mar', colores: [['#1d5c96', '#1b5890'], ['#2f86c0', '#2c80b8'], ['#e8d6a0', '#dfcb93'], ['#4f9d4b', '#4a9446'], ['#2f6e34', '#2a6530']],
    brillo: '#8fd0ff', umbrales: [0.62, 0.68, 0.72, 0.8], sesgo: 0, noche: false },
  { id: 'selva', colores: [['#1f5a7a', '#1d5573'], ['#2f8a99', '#2b8290'], ['#cdbb7c', '#c4b172'], ['#3d8a3a', '#388236'], ['#1f5a26', '#1b5222']],
    brillo: '#9fe0e8', umbrales: [0.5, 0.56, 0.6, 0.68], sesgo: 0.35, noche: false },
  { id: 'desierto', colores: [['#2a6f8f', '#276987'], ['#3d9bb0', '#3893a8'], ['#e6c98c', '#ddbf82'], ['#d2a866', '#c99f5e'], ['#9c7442', '#916b3c']],
    brillo: '#bff0ff', umbrales: [0.16, 0.22, 0.26, 0.74], sesgo: 0, noche: false },
  { id: 'noche', colores: [['#0f2a4a', '#0e2745'], ['#173f66', '#163b60'], ['#6b6650', '#645f4a'], ['#2a4a33', '#27452f'], ['#1b3322', '#182f1f']],
    brillo: '#7fa8d8', umbrales: [0.64, 0.7, 0.74, 0.82], sesgo: 0, noche: true },
];

export const temaDe = n => TEMAS[Math.min(3, Math.floor((n - 1) / 5))];
/** Niveles con lluvia y relámpagos. */
export const tormenta = n => n >= 17 && n <= 19;
/** Número de jefe (1–4) en los niveles 5, 10, 15 y 20; 0 en los demás. */
export const jefeDe = n => (n % 5 === 0 ? n / 5 : 0);
/** Minijefe al final de los niveles que lo tienen (por ahora el nivel de referencia, el 1). */
export const minijefeDe = n => (n === 1 ? 'bombardero-pesado' : null);

/**
 * Guiones de oleadas diseñados a mano (`s`: posición de scroll en píxeles). Los niveles sin guion usan el generador. El del nivel 1 sigue el ritmo
 * introducción → desarrollo → tensión → evento → final: cazas sueltos para aprender, una escuadrilla roja temprana para enseñar los premios, descansos
 * breves, un convoy de lanchas a mitad de camino y el bombardero pesado al final.
 */
const GUIONES = {
  1: { largo: 3500, oleadas: [
    // Introducción: de a pocos y en línea recta.
    { s: 120, tipo: 'escuadra', clase: 'caza', ruta: 'recta', n: 3, x: 120, lado: 1, sep: 20 },
    { s: 300, tipo: 'escuadra', clase: 'caza', ruta: 'recta', n: 3, x: 60, lado: 1, sep: 20 },
    { s: 430, tipo: 'escuadra', clase: 'caza', ruta: 'recta', n: 3, x: 180, lado: -1, sep: 20 },
    { s: 600, tipo: 'escuadra', clase: 'rojo', ruta: 'picada', n: 5, x: 120, lado: 1, sep: 14 },
    // Desarrollo: picadas desde los costados.
    { s: 820, tipo: 'escuadra', clase: 'caza', ruta: 'picada', n: 4, x: 70, lado: 1, sep: 12 },
    { s: 900, tipo: 'escuadra', clase: 'caza', ruta: 'picada', n: 4, x: 170, lado: -1, sep: 12 },
    { s: 1000, tipo: 'superficie', x: 60 },
    { s: 1120, tipo: 'escuadra', clase: 'caza', ruta: 'lateral', n: 5, x: 100, lado: 1, sep: 12 },
    { s: 1280, tipo: 'escuadra', clase: 'rojo', ruta: 'lateral', n: 5, x: 140, lado: -1, sep: 14 },
    // Descanso breve y evento: convoy de lanchas cruzando.
    { s: 1520, tipo: 'superficie', x: 40 }, { s: 1545, tipo: 'superficie', x: 110 }, { s: 1570, tipo: 'superficie', x: 180 },
    { s: 1620, tipo: 'escuadra', clase: 'caza', ruta: 'recta', n: 4, x: 120, lado: 1, sep: 16 },
    // Tensión: dos frentes a la vez.
    { s: 1850, tipo: 'escuadra', clase: 'caza', ruta: 'picada', n: 5, x: 50, lado: 1, sep: 10 },
    { s: 1880, tipo: 'escuadra', clase: 'caza', ruta: 'picada', n: 5, x: 190, lado: -1, sep: 10 },
    { s: 2050, tipo: 'escuadra', clase: 'rojo', ruta: 'picada', n: 5, x: 120, lado: 1, sep: 12 },
    { s: 2200, tipo: 'superficie', x: 150 },
    { s: 2300, tipo: 'escuadra', clase: 'caza', ruta: 'lateral', n: 6, x: 60, lado: 1, sep: 10 },
    { s: 2380, tipo: 'escuadra', clase: 'caza', ruta: 'lateral', n: 6, x: 180, lado: -1, sep: 10 },
    { s: 2600, tipo: 'escuadra', clase: 'caza', ruta: 'recta', n: 5, x: 90, lado: 1, sep: 12 },
    { s: 2640, tipo: 'escuadra', clase: 'caza', ruta: 'recta', n: 5, x: 150, lado: -1, sep: 12 },
    { s: 2800, tipo: 'escuadra', clase: 'rojo', ruta: 'lateral', n: 5, x: 100, lado: 1, sep: 12 },
    { s: 2950, tipo: 'superficie', x: 90 }, { s: 2980, tipo: 'superficie', x: 170 },
    // Antes del minijefe: un último ataque y calma.
    { s: 3080, tipo: 'escuadra', clase: 'caza', ruta: 'picada', n: 6, x: 120, lado: 1, sep: 10 },
  ] },
};

/** Generador pseudoaleatorio con semilla (xorshift): el mismo nivel sale siempre igual. */
export function azar(semilla) {
  let s = (semilla >>> 0) || 1;
  return () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; return s / 4294967296; };
}

/** Cuánto aprieta cada nivel: velocidad de los enemigos y de sus balas, cada cuánto disparan y con qué probabilidad. */
export function dificultad(n) {
  const k = Math.max(1, Math.min(ULTIMO_NIVEL, n)) - 1;
  return {
    vel: 0.9 + k * 0.035,
    bala: 1.15 + k * 0.055,
    cadencia: Math.max(48, 150 - k * 5),
    punteria: Math.min(0.85, 0.3 + k * 0.03),
  };
}

/** Ruido de valores suave (dos octavas), en [0, 1]. */
function ruido(semilla) {
  const r = azar(semilla);
  const T = 64, rejilla = new Float32Array(T * T).map(() => r());
  const v = (x, y) => rejilla[((y % T) + T) % T * T + ((x % T) + T) % T];
  const suave = t => t * t * (3 - 2 * t);
  const capa = (x, y) => {
    const x0 = Math.floor(x), y0 = Math.floor(y), fx = suave(x - x0), fy = suave(y - y0);
    const a = v(x0, y0) + (v(x0 + 1, y0) - v(x0, y0)) * fx;
    const b = v(x0, y0 + 1) + (v(x0 + 1, y0 + 1) - v(x0, y0 + 1)) * fx;
    return a + (b - a) * fy;
  };
  return (x, y) => capa(x / 14, y / 14) * 0.7 + capa(x / 5 + 31, y / 5 + 17) * 0.3;
}

const RUTAS_POR_NIVEL = n => ['recta', 'picada', ...(n >= 2 ? ['lateral'] : []), ...(n >= 4 ? ['bucle'] : []), ...(n >= 6 ? ['zigzag'] : [])];

/**
 * Crea el nivel `n`: `largo` (píxeles de scroll), el mapa en celdas de 4 px (`celdas`, `columnas`, `filas`; la fila 0 es lo último que se ve) y `eventos`
 * ordenados por la posición de scroll `s` en que aparecen.
 */
const memoria = new Map();
/**
 * El nivel `n` (ver `crearNivel`). El terreno es caro de calcular (~10 ms) y es siempre igual para el mismo nivel: se guarda una copia de los últimos
 * niveles generados (el dibujo los precarga durante el cartel de «nivel completo», así el cambio de nivel no traba un cuadro). Cada llamada recibe su
 * propia lista de oleadas, para que nadie modifique la compartida.
 */
/** El modelo de bombardero de un evento: casi siempre el clásico; los nuevos disponibles en ese nivel se reparten el resto. */
function claseDeBombardero(n, r, primero) {
  const u = r(), nuevos = TIPOS_BOMBARDERO.filter(t => t !== 'bombardero' && NIVEL_MIN[t] <= n);
  // Presentación: el primer bombardero del nivel mínimo de un modelo (y del siguiente) es ese modelo.
  const estreno = primero && nuevos.filter(t => n - NIVEL_MIN[t] <= 1).pop();
  if (estreno) return estreno;
  if (u < 0.4 || !nuevos.length) return 'bombardero';
  return nuevos[Math.min(nuevos.length - 1, Math.floor(((u - 0.4) / 0.6) * nuevos.length))];
}

export function generarNivel(n) {
  let base = memoria.get(n);
  if (!base) {
    base = crearNivel(n);
    memoria.set(n, base);
    if (memoria.size > 3) memoria.delete(memoria.keys().next().value);
  }
  return { ...base, eventos: base.eventos.map(e => ({ ...e })) };
}

function crearNivel(n) {
  const tema = temaDe(n);
  const guion = GUIONES[n];
  const largo = guion?.largo ?? 2300 + n * 45;
  const columnas = ANCHO / CELDA, filas = Math.ceil((largo + ALTO) / CELDA);
  const celdas = new Uint8Array(columnas * filas);
  // La altura de cada celda: el modo gráfico mejorado la interpola para dibujar costas suaves (la simulación solo usa la clase).
  const alturas = new Float32Array(columnas * filas);
  const h = ruido(n * 1013 + 7);
  const [u0, u1, u2, u3] = tema.umbrales;
  for (let f = 0; f < filas; f++) {
    for (let c = 0; c < columnas; c++) {
      // Selva: la costa va a la izquierda (más tierra cuanto más a la izquierda); en el desierto casi todo es tierra y el agua son oasis.
      const v = h(c, f) + tema.sesgo * (1 - c / columnas) - (tema.sesgo ? 0.12 : 0);
      alturas[f * columnas + c] = v;
      celdas[f * columnas + c] = v < u0 ? C.HONDO : v < u1 ? C.BAJO : v < u2 ? C.ARENA : v < u3 ? C.TIERRA : C.DENSO;
    }
  }

  const r = azar(n * 7919 + 13);
  const elegir = lista => lista[Math.floor(r() * lista.length)];
  const rutas = RUTAS_POR_NIVEL(n);
  const eventos = guion ? guion.oleadas.map(o => ({ ...o })) : [];
  let s = 140, k = 0;
  while (!guion && s < largo - 180) {
    k++;
    const lado = r() < 0.5 ? -1 : 1, x = 40 + r() * (ANCHO - 80);
    // Cazas de la etapa 3, desde su nivel mínimo (los niveles 1–3 no consumen azar acá y quedan iguales).
    if (n >= 18 && r() < 0.09) eventos.push({ s, tipo: 'escuadra', clase: 'experimental', ruta: 'experimental', n: 1, x, lado, sep: 0 });
    else if (n >= 16 && r() < 0.13) eventos.push({ s, tipo: 'escuadra', clase: 'nocturno', ruta: 'emboscada', n: 2, x, lado, sep: 0 });
    else if (n >= 9 && r() < 0.1) eventos.push({ s, tipo: 'escuadra', clase: 'elite', ruta: 'elite', n: n > 14 ? 2 : 1, x, lado, sep: 50 });
    else if (n >= 6 && r() < 0.14) eventos.push({ s, tipo: 'escuadra', clase: 'ataque', ruta: 'diagonal', n: 4, x, lado, sep: 16 });
    else if (n >= 4 && r() < 0.16) eventos.push({ s, tipo: 'escuadra', clase: 'interceptor', ruta: 'rapida', n: 3, x, lado, sep: 10 });
    else if (k % 5 === 0) eventos.push({ s, tipo: 'escuadra', clase: 'rojo', ruta: elegir(rutas.filter(q => q !== 'recta')), n: 5, x, lado, sep: 14 });
    else if (n >= 4 && k % 7 === 3) {
      const bx = 50 + r() * (ANCHO - 100);
      // Desde el nivel 6 entran los modelos nuevos, cada uno a partir de su nivel mínimo y de a poco (los niveles 4 y 5 no consumen azar extra: quedan igual).
      if (n < 6) eventos.push({ s, tipo: 'bombardero', x: bx });
      else {
        // Como mucho un bombardero de cada modelo nuevo por nivel (que no se junten demasiados pesados): el repetido pasa a ser el clásico.
        let clase = claseDeBombardero(n, r, !eventos.some(e => e.tipo === 'bombardero'));
        if (clase !== 'bombardero' && eventos.some(e => e.clase === clase)) clase = 'bombardero';
        eventos.push({ s, tipo: 'bombardero', x: bx, clase, lado: r() < 0.5 ? -1 : 1 });
      }
    }
    else if (n >= 3 && r() < 0.16 + n * 0.012) eventos.push({ s, tipo: 'escuadra', clase: 'pesado', ruta: elegir(['recta', 'zigzag']), n: n > 12 ? 3 : 2, x, lado, sep: 34 });
    else eventos.push({ s, tipo: 'escuadra', clase: 'caza', ruta: elegir(rutas), n: 3 + Math.floor(r() * (2 + n / 5)), x, lado, sep: 12 });
    // Blancos de superficie: lanchas en el agua y baterías en tierra, que pasan con el escenario.
    if (r() < 0.4 + n * 0.015) eventos.push({ s: s + 30 + r() * 50, tipo: 'superficie', x: 16 + r() * (ANCHO - 32) });
    // Desierto: convoyes de tanques cruzando de costado (el modelo pedido solo aparece si cabe en el terreno; si no, se elige otro).
    if (n >= 11 && n <= 15 && r() < 0.16) {
      const cx = 20 + r() * (ANCHO - 40), lado = r() < 0.5 ? -1 : 1;
      for (let i = 0; i < 3; i++) eventos.push({ s: s + 40 + i * 20, tipo: 'superficie', x: cx, convoy: lado, clase: i === 1 ? 'tanquePesado' : 'tanqueLigero' });
    }
    s += (150 - n * 3) * (0.75 + r() * 0.5);
  }
  eventos.sort((a, b) => a.s - b.s);
  return { n, nombre: NOMBRES[n - 1], tema, largo, columnas, filas, celdas, alturas, eventos, jefe: jefeDe(n), minijefe: minijefeDe(n) };
}

/** Clase de la celda bajo el punto (`x`, `y`) en píxeles del mapa (y = 0 arriba del todo), o `null` si está fuera. */
export function claseEn(mapa, x, y) {
  const c = Math.floor(x / CELDA), f = Math.floor(y / CELDA);
  if (c < 0 || c >= mapa.columnas || f < 0 || f >= mapa.filas) return null;
  return mapa.celdas[f * mapa.columnas + c];
}

/** Alto del mapa en píxeles. Con scroll `s`, la pantalla muestra desde `altoMapa - ALTO - s` hasta `altoMapa - s`. */
export const altoMapa = mapa => mapa.filas * CELDA;
