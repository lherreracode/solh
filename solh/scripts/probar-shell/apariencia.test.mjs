import { test } from 'node:test';
import assert from 'node:assert/strict';
import { iniciarApariencia } from '../../profiles/kiosk/shell/apariencia.js';

test('la transparencia inicial es 30 % y respeta los valores guardados', () => {
  let guardada = null;
  const estilos = new Map();
  const raiz = {
    dataset: {},
    style: {
      setProperty: (nombre, valor) => estilos.set(nombre, valor),
      removeProperty: nombre => estilos.delete(nombre),
    },
  };
  globalThis.document = { documentElement: raiz, dispatchEvent() {} };
  globalThis.window = new EventTarget();
  globalThis.localStorage = { getItem: clave => clave === 'solh.transparencias' ? guardada : null };

  for (const [valor, esperado] of [[null, 30], ['inválido', 30], ['42', 42], ['no', 0]]) {
    guardada = valor;
    iniciarApariencia();
    assert.equal(raiz.dataset.transparencias, String(esperado));
    assert.equal(estilos.get('--transparencia-escritorio'), `${esperado}%`);
  }
});
