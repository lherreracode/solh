// Formato visual de las celdas de Hojas (formato-hoja.js): índice de estilos por fila, celdas combinadas y estilo en línea.
import assert from 'node:assert/strict';
import { estiloDe, fusionDe, indexar } from '../solh-hojas/ui/oficina/formato-hoja.js';

const fmt = indexar({
  estilos: [{ fondo: '003E52', b: 1, color: 'FFFFFF' }, { fondo: 'C0E2F0' }],
  filas: { 0: [[0, 0, 0], [1, 7, 1]], 3: [[2, 2, 1]] },
  combinadas: [[0, 0, 0, 7], [5, 1, 7, 2]],
  pestana: '006187',
});
assert.equal(estiloDe(fmt, 0, 0).fondo, '003E52');
assert.equal(estiloDe(fmt, 0, 4).fondo, 'C0E2F0');
assert.equal(estiloDe(fmt, 0, 8), null);
assert.equal(estiloDe(fmt, 1, 0), null);
assert.equal(estiloDe(fmt, 3, 2).fondo, 'C0E2F0');
assert.deepEqual(fusionDe(fmt, 0, 5), { f0: 0, c0: 0, f1: 0, c1: 7 });
assert.deepEqual(fusionDe(fmt, 6, 2), { f0: 5, c0: 1, f1: 7, c1: 2 });
assert.equal(fusionDe(fmt, 6, 3), null);
assert.equal(fmt.pestana, '006187');
// Datos ausentes o raros no rompen nada.
for (const malo of [null, undefined, 5, {}, { estilos: 3, filas: null, combinadas: null }]) {
  const v = indexar(malo);
  assert.equal(estiloDe(v, 0, 0), null);
  assert.equal(fusionDe(v, 0, 0), null);
}
console.log('formato-hoja: ok');
