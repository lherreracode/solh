import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

for (const [app, ancho, alto] of [['calendario', 968, 820], ['archivos', 1206, 884], ['archivos-visor', 760, 675]]) {
  test(`${app}: tamaño inicial de la captura, limitado al espacio disponible`, () => {
    const fuente = readFileSync(new URL(`../../profiles/kiosk/shell/${app}.js`, import.meta.url), 'utf8');
    const metodo = fuente.match(/dimensionar\(nodo\)\s*\{([^}]*\}[^}]*?)\n    \},/);
    assert.ok(metodo, 'la aplicación debe ofrecer el ajuste inicial de tamaño');
    const dimensionar = Function('nodo', metodo[1]);
    for (const [width, height] of [[1800, 1000], [640, 480]]) {
      const nodo = { style: {}, getBoundingClientRect: () => ({ width, height }) };
      dimensionar(nodo);
      assert.equal(nodo.style.width, Math.min(width, ancho) + 'px');
      assert.equal(nodo.style.height, Math.min(height, alto) + 'px');
    }
  });
}
