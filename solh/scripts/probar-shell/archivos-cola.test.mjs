import test from 'node:test';
import assert from 'node:assert/strict';
import { crearCola, crearPendientes } from '../../profiles/kiosk/shell/archivos-tipos.js';

test('las subidas se ejecutan de a una, en orden, y un fallo no frena la cola', async () => {
  const encolar = crearCola();
  const pasos = [];
  let soltar;
  const primera = encolar(async () => { pasos.push('a'); await new Promise(r => { soltar = r; }); pasos.push('fin a'); throw new Error('falló'); });
  const segunda = encolar(async () => { pasos.push('b'); return 2; });
  await new Promise(r => setImmediate(r));
  assert.deepEqual(pasos, ['a']);
  soltar();
  await assert.rejects(primera, /falló/);
  assert.equal(await segunda, 2);
  assert.deepEqual(pasos, ['a', 'fin a', 'b']);
});

test('lo que está en curso o en cola cuenta como existente en el mismo servidor y carpeta', () => {
  const pendientes = crearPendientes();
  const servidor = {}, otro = {};
  const soltar = pendientes.anotar(servidor, '/www', [{ nombre: 'a.iso', carpeta: false }, { nombre: 'img', carpeta: true }]);
  assert.deepEqual([...pendientes.en(servidor, '/www')], [['a.iso', false], ['img', true]]);
  assert.equal(pendientes.en(servidor, '/otra').size, 0);
  assert.equal(pendientes.en(otro, '/www').size, 0);
  soltar();
  assert.equal(pendientes.en(servidor, '/www').size, 0);
});
