// Borradores (ui/oficina/borradores.js): formato actual, migración de los borradores de versiones anteriores y rechazo de lo ilegible, de otra aplicación o de una versión más nueva.
import { readFileSync } from 'node:fs';
import { fuenteUi } from './fuente-ui.mjs';
import assert from 'node:assert/strict';
import { ESQUEMA, MAX_OPERACIONES, codificarDocumento, codificarHoja, leerBorrador } from '../ui/oficina/borradores.js';

const ops = [{ op: 'texto', i: 0, t: 'hola' }, { op: 'dividir', i: 0, en: 2 }];
const lotes = [[{ h: 0, f: 1, c: 2, t: '50' }], [{ op: 'copiar', h: 0, de: [0, 0, 0, 0], a: [1, 0] }]];

// formato actual: ida y vuelta, sin migración
const doc = leerBorrador(codificarDocumento('v1', ops), 'documento');
assert.deepEqual(doc, { ok: true, datos: { esquema: ESQUEMA, tipo: 'documento', version: 'v1', ops }, migrado: false });
const hoja = leerBorrador(codificarHoja(lotes), 'hoja');
assert.deepEqual(hoja, { ok: true, datos: { esquema: ESQUEMA, tipo: 'hoja', lotes }, migrado: false });

// borradores de versiones anteriores, tal como los escribían: se leen, se migran y se avisa para que se vuelvan a escribir
const documentosV0 = JSON.stringify({ version: 'abc123', ops });                      // Documentos antes de que hubiera esquema
const m0 = leerBorrador(documentosV0, 'documento');
assert.ok(m0.ok && m0.migrado, JSON.stringify(m0));
assert.deepEqual(m0.datos, { esquema: ESQUEMA, tipo: 'documento', version: 'abc123', ops });
const hojasV1 = JSON.stringify({ esquema: 1, lotes });                                 // Hojas con el esquema 1
const m1 = leerBorrador(hojasV1, 'hoja');
assert.ok(m1.ok && m1.migrado);
assert.deepEqual(m1.datos, { esquema: ESQUEMA, tipo: 'hoja', lotes });
// y lo migrado, al escribirse de nuevo, ya es del esquema actual y no vuelve a migrar
assert.equal(leerBorrador(codificarDocumento(m0.datos.version, m0.datos.ops), 'documento').migrado, false);
assert.equal(leerBorrador(codificarHoja(m1.datos.lotes), 'hoja').migrado, false);

// sin borrador
for (const t of [null, undefined, '']) assert.deepEqual(leerBorrador(t, 'hoja'), { ok: false, motivo: 'vacio', mensaje: '' });
// ilegible o con otra forma
assert.equal(leerBorrador('{no es json', 'hoja').motivo, 'ilegible');
for (const malo of ['null', '[]', '"texto"', '42']) assert.equal(leerBorrador(malo, 'hoja').motivo, 'invalido', malo);
assert.equal(leerBorrador(JSON.stringify({ esquema: -1, lotes }), 'hoja').motivo, 'invalido');
assert.equal(leerBorrador(JSON.stringify({ esquema: 1.5, lotes }), 'hoja').motivo, 'invalido');
assert.equal(leerBorrador(JSON.stringify({ esquema: '1', lotes }), 'hoja').motivo, 'invalido', 'el número de esquema debe ser un entero');
// una versión más nueva: no se interpreta (ni se borra, eso lo decide quien llama)
const futuro = leerBorrador(JSON.stringify({ esquema: ESQUEMA + 1, tipo: 'hoja', lotes, extra: true }), 'hoja');
assert.equal(futuro.ok, false); assert.equal(futuro.motivo, 'nuevo');
// de la otra aplicación
assert.equal(leerBorrador(codificarHoja(lotes), 'documento').motivo, 'otra-app');
assert.equal(leerBorrador(codificarDocumento('v', ops), 'hoja').motivo, 'otra-app');
// formas inválidas dentro del esquema actual
assert.equal(leerBorrador(JSON.stringify({ esquema: 2, tipo: 'documento', version: 'v', ops: 'no' }), 'documento').motivo, 'invalido');
assert.equal(leerBorrador(JSON.stringify({ esquema: 2, tipo: 'documento', version: 3, ops }), 'documento').motivo, 'invalido', 'la versión es texto');
assert.equal(leerBorrador(JSON.stringify({ esquema: 2, tipo: 'documento', version: 'v', ops: [1, 2] }), 'documento').motivo, 'invalido');
assert.equal(leerBorrador(JSON.stringify({ esquema: 2, tipo: 'hoja', lotes: [{}] }), 'hoja').motivo, 'invalido');
assert.equal(leerBorrador(JSON.stringify({ esquema: 2, tipo: 'hoja', lotes: [[1]] }), 'hoja').motivo, 'invalido');
assert.equal(leerBorrador(JSON.stringify({ esquema: 1, lotes: 'x' }), 'hoja').motivo, 'invalido', 'también tras migrar');
// tope de tamaño
const enorme = Array.from({ length: MAX_OPERACIONES + 1 }, () => ({}));
assert.equal(leerBorrador(codificarDocumento('v', enorme), 'documento').motivo, 'invalido');
assert.equal(leerBorrador(codificarHoja([enorme]), 'hoja').motivo, 'invalido');
assert.equal(leerBorrador(codificarDocumento('v', enorme.slice(1)), 'documento').ok, true, 'justo en el tope sí');

// Documentos y Hojas escriben y leen siempre con este módulo (no con su formato propio)
for (const f of ['documentos.js', 'hojas.js']) {
  const t = fuenteUi(f);
  assert.ok(t.includes("from './borradores.js'"), `${f}: debe usar borradores.js`);
  assert.ok(t.includes('leerBorrador('), `${f}: debe leer con leerBorrador`);
}
assert.ok(fuenteUi('documentos.js').includes('codificarDocumento('));
assert.ok(fuenteUi('hojas.js').includes('codificarHoja('));
assert.ok(!/esquema: 1/.test(fuenteUi('hojas.js')), 'hojas.js ya no escribe el esquema 1 a mano');
console.log('verificar-borradores: correcto');
