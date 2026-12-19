import test from 'node:test';
import assert from 'node:assert/strict';
import { medidasSugerencias } from '../../profiles/kiosk/shell/navegador-sugerencias.js';

test('las sugerencias se anclan al campo sin modificar la página', () => {
  const campo = Object.freeze({ left: 125, bottom: 142 });
  const ventana = Object.freeze({ left: 0, right: 1800, bottom: 900 });
  assert.deepEqual(medidasSugerencias(campo, ventana, 3), { x: 125, y: 148, ancho: 680, alto: 150 });
});

test('el desplegable cabe en ventanas estrechas y monitores desplazados', () => {
  const r = medidasSugerencias({ left: 1930, bottom: 200 }, { left: 1920, right: 2200, bottom: 700 }, 5);
  assert.equal(r.x, 1932);
  assert.ok(r.x + r.ancho <= 2188);
  assert.equal(r.alto, 236);
});

test('sin entradas o espacio suficiente no se muestra la lista', () => {
  assert.equal(medidasSugerencias({ left: 100, bottom: 200 }, { left: 0, right: 600, bottom: 220 }, 3), null);
  assert.equal(medidasSugerencias({ left: 100, bottom: 100 }, { left: 0, right: 600, bottom: 700 }, 0), null);
});
