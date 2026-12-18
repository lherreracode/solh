// Compara la geometría de alturas de fila de Hojas (alturas-hoja.js) con un cálculo fila por fila, con alturas y filas ocultas al azar.
import assert from 'node:assert/strict';
import { geometria } from '../solh-hojas/ui/oficina/alturas-hoja.js';

const ALTO = 24, N = 400;
let semilla = 777;
const azar = n => { semilla = (semilla * 1103515245 + 12345) & 0x7fffffff; return semilla % n; };

for (let vuelta = 0; vuelta < 300; vuelta++) {
  const alturas = new Map();
  for (let k = azar(40); k > 0; k--) alturas.set(azar(N), 12 + azar(150));
  const ocultas = [...new Set(Array.from({ length: azar(30) }, () => azar(N)))].sort((a, b) => a - b);
  const g = geometria(alturas, ocultas, ALTO);
  // Modelo lento: la altura de cada fila visible, en orden.
  const visibles = Array.from({ length: N }, (_, f) => f).filter(f => !ocultas.includes(f));
  const hs = visibles.map(f => alturas.get(f) ?? ALTO);
  let y = 0;
  hs.forEach((h, i) => {
    assert.equal(g.yDe(i), y, `yDe(${i})`);
    assert.equal(g.altoDe(i), h, `altoDe(${i})`);
    for (const dy of [0, Math.floor(h / 2), h - 1]) assert.equal(g.iEnY(y + dy), i, `iEnY(${y + dy})`);
    y += h;
  });
  assert.equal(g.yDe(hs.length), y, 'total');
  assert.equal(g.iEnY(y + 5 * ALTO + 3), hs.length + 5, 'más allá del final');
  assert.equal(g.iEnY(-10), 0);
}
console.log('alturas de fila: ok');
