// Compara la aritmética de anchos de columna de Hojas (anchos-hoja.js) con un cálculo columna por columna, con tramos al azar.
import assert from 'node:assert/strict';
import { ANCHO_PRED, anchoAjustado, anchoDe, caracteresDe, colEnX, ponerAncho, posX, pxDe, tramosConLotes, tramosDeArchivo } from '../solh-hojas/ui/oficina/anchos-hoja.js';

// Modelo lento y obvio: el ancho de cada columna en una tabla.
const anchosPlano = (tramos, n) => Array.from({ length: n }, (_, c) => { const t = tramos.find(([a, b]) => c >= a && c <= b); return t ? t[2] : ANCHO_PRED; });
const N = 300;
let semilla = 12345;
const azar = n => { semilla = (semilla * 1103515245 + 12345) & 0x7fffffff; return semilla % n; };

for (let vuelta = 0; vuelta < 300; vuelta++) {
  let tramos = [];
  // rangos de varias columnas como los de un archivo de Excel (sin solaparse)
  for (let a = azar(10); a < N && azar(5) !== 0; a += 1 + azar(40)) { const largo = 1 + azar(8); tramos.push([a, a + largo - 1, 20 + azar(250)]); a += largo; }
  // operaciones al azar: poner o quitar el ancho de una columna
  for (let i = 0; i < azar(12); i++) tramos = ponerAncho(tramos, azar(N), azar(4) === 0 ? null : 20 + azar(300));
  // y un par de rangos grandes como los de un archivo de Excel
  if (azar(3) === 0) { const a = azar(100); tramos = ponerAncho(tramos, a, 150); }
  const plano = anchosPlano(tramos, N + 1);
  // los tramos siguen ordenados y sin solaparse
  for (let i = 1; i < tramos.length; i++) assert.ok(tramos[i - 1][1] < tramos[i][0], JSON.stringify(tramos));
  let x = 0;
  for (let c = 0; c <= N; c++) {
    assert.equal(anchoDe(tramos, c), plano[c], `ancho de ${c}`);
    assert.equal(posX(tramos, c), x, `posición de ${c} con ${JSON.stringify(tramos)}`);
    // cualquier punto dentro de la columna cae en ella: el primero, uno intermedio y el último píxel
    for (const dx of [0, Math.floor(plano[c] / 2), plano[c] - 1]) assert.equal(colEnX(tramos, x + dx), c, `columna en x=${x + dx}`);
    x += plano[c];
  }
}

// Rangos como los del archivo: una columna dentro de un rango lo parte y no toca las vecinas.
let t = tramosDeArchivo([[1, 5, 12]]);
assert.deepEqual(t, [[1, 5, pxDe(12)]]);
t = ponerAncho(t, 3, 300);
assert.deepEqual(t, [[1, 2, pxDe(12)], [3, 3, 300], [4, 5, pxDe(12)]]);
assert.deepEqual(ponerAncho(t, 3, null), [[1, 2, pxDe(12)], [4, 5, pxDe(12)]]);
assert.equal(ponerAncho(ponerAncho([], 7, 40), 7, null).length, 0);

// Las operaciones pendientes se aplican en orden sobre las del archivo, y solo las de la hoja pedida.
const base = [[0, 0, 8]];
const lote = [{ op: 'ancho', h: 0, c: 2, ancho: 20 }, { op: 'ancho', h: 1, c: 2, ancho: 99 }, { f: 0, c: 0, t: 'x' }, { op: 'ancho', h: 0, c: 0, ancho: null }, { op: 'ancho', h: 0, c: 2, ancho: 30 }];
assert.deepEqual(tramosConLotes(base, lote, 0), [[2, 2, pxDe(30)]]);
assert.deepEqual(tramosConLotes(base, lote, 1), [[0, 0, pxDe(8)], [2, 2, pxDe(99)]]);
assert.deepEqual(tramosConLotes(undefined, [], 0), []);

// píxeles ↔ caracteres: ida y vuelta con el error de redondeo de un píxel
for (const ch of [1, 8, 8.43, 12, 30, 142.86, 255]) assert.ok(Math.abs(caracteresDe(pxDe(ch)) - ch) < 0.08, `${ch}`);
assert.equal(posX([], 26), 26 * ANCHO_PRED);
assert.equal(colEnX([], -5), 0, 'a la izquierda del todo es la columna 0');
// ancho automático al contenido: el texto más ancho más el relleno, acotado
const medir = t => t.length * 7;
assert.equal(anchoAjustado(['a', 'abcdef', 'abc'], medir), 6 * 7 + 14);
assert.equal(anchoAjustado(['x'], medir), 30, 'mínimo');
assert.equal(anchoAjustado(['x'.repeat(500)], medir), 600, 'máximo');
assert.equal(anchoAjustado([], medir), null, 'sin textos no se cambia');
assert.equal(anchoAjustado(['', null, undefined], medir), null, 'vacíos no cuentan');
assert.equal(anchoAjustado(['corta\nuna línea bastante larga\nmedia'], medir), 'una línea bastante larga'.length * 7 + 14, 'varias líneas: la más larga');
assert.equal(anchoAjustado([123456.5, true], medir), 8 * 7 + 14, 'también acepta lo que no es texto');
assert.equal(anchoAjustado(['abc'], medir, { relleno: 0, min: 0 }), 21);
console.log('anchos de columna: ok');
