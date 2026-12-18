// LH Piloto: pixel art dibujado en código (sin archivos de imagen salvo la mascota) y una tipografía de 3×5 píxeles estilo arcade.

/** Convierte filas de caracteres en un lienzo: cada carácter es un píxel del color de la paleta (espacio = transparente). */
export function sprite(filas, paleta) {
  const c = document.createElement('canvas');
  c.width = Math.max(...filas.map(f => f.length));
  c.height = filas.length;
  const ctx = c.getContext('2d');
  filas.forEach((fila, y) => [...fila].forEach((ch, x) => {
    if (ch !== ' ' && paleta[ch]) { ctx.fillStyle = paleta[ch]; ctx.fillRect(x, y, 1, 1); }
  }));
  return c;
}

/** Silueta oscura de un lienzo, para la sombra sobre el terreno. */
export function sombra(lienzo) {
  const c = document.createElement('canvas');
  c.width = lienzo.width;
  c.height = lienzo.height;
  const ctx = c.getContext('2d');
  ctx.drawImage(lienzo, 0, 0);
  ctx.globalCompositeOperation = 'source-in';
  ctx.fillStyle = 'rgba(0, 0, 0, 0.32)';
  ctx.fillRect(0, 0, c.width, c.height);
  return c;
}

/** El mismo lienzo con todos sus píxeles en blanco: el destello cuando un enemigo recibe un disparo. */
export function blanco(lienzo) {
  const c = document.createElement('canvas');
  c.width = lienzo.width;
  c.height = lienzo.height;
  const ctx = c.getContext('2d');
  ctx.drawImage(lienzo, 0, 0);
  ctx.globalCompositeOperation = 'source-in';
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, c.width, c.height);
  return c;
}

const K = '#16161c';
// El avión de LH: amarillo y negro como la mascota, que va en la cabina (la gorra negra se ve desde arriba). Nariz hacia arriba.
export const AVION = [
  '      KKK      ',
  '     KYYYK     ',
  '     KYKYK     ',
  '     KYKYK     ',
  'KKKKKKYYYKKKKKK',
  'KYYYYYYYYYYYYYK',
  'KROYYYYYYYYYORK',
  'KKKKKKYYYKKKKKK',
  '      KYK      ',
  '      KYK      ',
  '    KKKYKKK    ',
  '    KYYYYYK    ',
  '    KKKKKKK    ',
];
export const PALETA_AVION = { K, Y: '#f7c51e', O: '#d99a12', R: '#e5483b' };

export const ESCOLTA = [
  '   KKK   ',
  '   KYK   ',
  'KKKKYKKKK',
  'KYYYYYYYK',
  'KKKKYKKKK',
  '   KYK   ',
  '  KKYKK  ',
  '  KKKKK  ',
];

// Cazas enemigos (nariz hacia abajo). El rojo es el líder de una escuadrilla que deja premio.
export const CAZA = [
  '    KKKKK    ',
  '    KDGDK    ',
  '     KGK     ',
  '     KGK     ',
  'KKKKKKGKKKKKK',
  'KGGOGGGGGOGGK',
  'KDDDDDGDDDDDK',
  'KKKKKKGKKKKKK',
  '     KGK     ',
  '     KWK     ',
  '     KGK     ',
  '      K      ',
];
export const PALETA_CAZA = { K, G: '#4f9a55', D: '#2f6436', O: '#f08a24', W: '#cfe8ff' };
export const PALETA_ROJO = { K, G: '#d8433a', D: '#8f2620', O: '#ffd23d', W: '#cfe8ff' };

export const PESADO = [
  '      KKKKK      ',
  '      KbBbK      ',
  '       KBK       ',
  'KKKKKKKKBKKKKKKKK',
  'KBBOBBBBBBBBBOBBK',
  'KbbbbbbbBbbbbbbbK',
  'KKKKKKKKBKKKKKKKK',
  '     KKKBKKK     ',
  '     KbBBBbK     ',
  '      KBWBK      ',
  '      KBBBK      ',
  '       KBK       ',
  '        K        ',
];
export const PALETA_PESADO = { K, B: '#6d7fa3', b: '#46557a', O: '#f08a24', W: '#cfe8ff' };

export const LANCHA = [
  '   KK   ',
  '  KGGK  ',
  ' KGGGGK ',
  ' KGggGK ',
  'KGGggGGK',
  'KGGKKGGK',
  'KGGKKGGK',
  'KGGggGGK',
  'KGGGGGGK',
  'KGGKKGGK',
  'KGGKKGGK',
  'KGGGGGGK',
  'KGGggGGK',
  'KGGGGGGK',
  ' KGGGGK ',
  ' KKKKKK ',
];
export const PALETA_LANCHA = { K, G: '#8d97a0', g: '#5a636b' };

export const BATERIA = [
  '   KKKKKKK   ',
  '  KGGGGGGGK  ',
  ' KGGgggggGGK ',
  'KGGgKKKKKgGGK',
  'KGgKKKKKKKgGK',
  'KGgKKKKKKKgGK',
  'KGgKKKKKKKgGK',
  'KGgKKKKKKKgGK',
  'KGGgKKKKKgGGK',
  ' KGGgggggGGK ',
  '  KGGGGGGGK  ',
  '   KKKKKKK   ',
];
export const PALETA_BATERIA = { K, G: '#a59a82', g: '#7a705c' };

/** Un bombardero de cuatro motores dibujado con rectángulos (30×24), en los colores dados. */
export function bombardero(color, oscuro) {
  const c = document.createElement('canvas');
  c.width = 32; c.height = 26;
  const x = c.getContext('2d');
  const r = (col, a, b, w, h) => { x.fillStyle = col; x.fillRect(a, b, w, h); };
  r(K, 0, 7, 32, 7); r(color, 1, 8, 30, 5); r(oscuro, 1, 11, 30, 2);               // ala
  r(K, 12, 0, 8, 26); r(color, 13, 1, 6, 24); r(oscuro, 17, 2, 2, 22);             // fuselaje
  r(K, 8, 20, 16, 4); r(color, 9, 21, 14, 2);                                      // cola
  for (const m of [3, 8, 21, 26]) { r(K, m - 1, 13, 4, 5); r(oscuro, m, 14, 2, 3); } // motores
  r('#cfe8ff', 14, 22, 4, 2);                                                       // cabina (atrás: va hacia abajo)
  r('#f08a24', 4, 9, 2, 2); r('#f08a24', 26, 9, 2, 2);                              // insignias
  return c;
}

/** Los jefes: un avión enorme (78×50) con torretas; cada uno con sus colores. */
export const COLORES_JEFE = [null, ['#7d8f9e', '#4c5b68'], ['#6b8a4a', '#3f5a2c'], ['#b38a55', '#7a5a33'], ['#4a4f6e', '#2a2d45']];
export function jefe(v) {
  const [color, oscuro] = COLORES_JEFE[v];
  const c = document.createElement('canvas');
  c.width = 80; c.height = 52;
  const x = c.getContext('2d');
  const r = (col, a, b, w, h) => { x.fillStyle = col; x.fillRect(a, b, w, h); };
  r(K, 0, 14, 80, 14); r(color, 1, 15, 78, 12); r(oscuro, 1, 23, 78, 4);          // ala
  r(K, 30, 0, 20, 52); r(color, 31, 1, 18, 50); r(oscuro, 41, 2, 7, 48);           // fuselaje
  r(K, 18, 40, 44, 8); r(color, 19, 41, 42, 6);                                     // cola
  for (const m of [8, 20, 56, 68]) { r(K, m - 3, 24, 9, 10); r(oscuro, m - 2, 25, 7, 8); r('#999', m, 34, 1, 3); }
  for (const t of [[22, 18], [54, 18], [40, 30]]) { r(K, t[0] - 3, t[1] - 3, 7, 7); r('#c33', t[0] - 2, t[1] - 2, 5, 5); r('#f88', t[0] - 1, t[1] - 1, 2, 2); }
  r('#cfe8ff', 36, 46, 8, 3);                                                       // cabina
  r('#f08a24', 6, 17, 4, 4); r('#f08a24', 70, 17, 4, 4);
  return c;
}

/** Caja de premio con su letra (P potencia, E escoltas, R rizo, V vida). */
export const COLOR_PREMIO = { P: '#e5483b', E: '#3a8be0', R: '#3cbf6a', V: '#f7c51e' };

// ---------------------------------------------------------------- tipografía 3×5

const G = {
  '0': '111101101101111', '1': '010110010010111', '2': '111001111100111', '3': '111001111001111', '4': '101101111001001',
  '5': '111100111001111', '6': '111100111101111', '7': '111001010010010', '8': '111101111101111', '9': '111101111001111',
  A: '010101111101101', B: '110101110101110', C: '011100100100011', D: '110101101101110', E: '111100110100111',
  F: '111100110100100', G: '011100101101011', H: '101101111101101', I: '111010010010111', J: '001001001101010',
  K: '101101110101101', L: '100100100100111', M: '101111111101101', N: '110101101101101', 'Ñ': '111000110101101',
  O: '010101101101010', P: '110101110100100', Q: '010101101110011', R: '110101110101101', S: '011100010001110',
  T: '111010010010010', U: '101101101101111', V: '101101101101010', W: '101101111111101', X: '101101010101101',
  Y: '101101010010010', Z: '111001010100111', ' ': '000000000000000', ':': '000010000010000', '.': '000000000000010',
  ',': '000000000010100', '!': '010010010000010', '?': '111001010000010', '-': '000000111000000', '+': '000010111010000',
  '/': '001001010100100', '%': '101001010100101', '×': '000101010101000', '<': '001010100010001', '>': '100010001010100',
  '(': '010100100100010', ')': '010001001001010', "'": '010010000000000', '=': '000111000111000', '¡': '010000010010010',
  '¿': '010000010100111', '·': '000000010000000',
};
/** Mayúsculas sin tildes (salvo la Ñ), que es lo que dibuja la tipografía. */
const normal = s => [...String(s).toUpperCase()].map(ch => (ch === 'Ñ' ? ch : ch.normalize('NFD').replace(/\p{M}/gu, ''))).join('');

export function anchoTexto(s, esc = 1) {
  return normal(s).length * 4 * esc - esc;
}

/** Texto en píxeles. `alinear`: 'izq', 'centro' o 'der' respecto de `x`. Con `sombra`, un contorno oscuro debajo para que se lea sobre cualquier fondo. */
export function texto(ctx, s, x, y, color = '#fff', { esc = 1, alinear = 'izq', sombra = true } = {}) {
  const t = normal(s);
  const ancho = anchoTexto(t, esc);
  let x0 = Math.round(alinear === 'centro' ? x - ancho / 2 : alinear === 'der' ? x - ancho : x);
  y = Math.round(y);
  const pintar = (dx, dy, col) => {
    ctx.fillStyle = col;
    let cx = x0 + dx;
    for (const ch of t) {
      const g = G[ch] ?? G['?'];
      for (let i = 0; i < 15; i++) if (g[i] === '1') ctx.fillRect(cx + (i % 3) * esc, y + dy + Math.floor(i / 3) * esc, esc, esc);
      cx += 4 * esc;
    }
  };
  if (sombra) pintar(esc, esc, 'rgba(0, 0, 0, 0.75)');
  pintar(0, 0, color);
}
