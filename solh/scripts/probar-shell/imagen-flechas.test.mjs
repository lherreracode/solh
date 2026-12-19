import test from 'node:test';
import assert from 'node:assert/strict';
import { puntoImagen, dibujarFlecha } from '../../profiles/kiosk/shell/imagen-flechas.js';

test('las coordenadas respetan las bandas del ajuste y el zoom', () => {
  const caja = { left: 10, top: 20, width: 400, height: 400 };
  assert.deepEqual(puntoImagen(210, 220, caja, 800, 400), { x: 400, y: 200 });
  assert.equal(puntoImagen(210, 40, caja, 800, 400), null);
  assert.deepEqual(puntoImagen(410, 320, caja, 800, 400), { x: 800, y: 400 });
  assert.deepEqual(puntoImagen(210, 120, { ...caja, width: 1600, height: 800 }, 800, 400), { x: 100, y: 50 });
});

test('la flecha tiene un trazo y dos lados en la punta, también al dibujar hacia atrás', () => {
  for (const [desde, hasta] of [[{ x: 10, y: 20 }, { x: 100, y: 20 }], [{ x: 100, y: 20 }, { x: 10, y: 20 }]]) {
    const operaciones = [];
    const ctx = Object.fromEntries(['save', 'restore', 'beginPath', 'stroke', 'moveTo', 'lineTo'].map(k => [k, (...args) => operaciones.push([k, ...args])]));
    dibujarFlecha(ctx, { desde, hasta }, 3);
    assert.deepEqual(operaciones.find(o => o[0] === 'moveTo'), ['moveTo', desde.x, desde.y]);
    assert.deepEqual(operaciones.find(o => o[0] === 'lineTo'), ['lineTo', hasta.x, hasta.y]);
    assert.equal(operaciones.filter(o => o[0] === 'lineTo').length, 6);
    assert.equal(operaciones.filter(o => o[0] === 'stroke').length, 2);
  }
});
