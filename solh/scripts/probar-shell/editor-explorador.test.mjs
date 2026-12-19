import test from 'node:test';
import assert from 'node:assert/strict';
import { crearProyecto } from '../../profiles/kiosk/shell/apps/editor/editor/proyecto.js';

test('la X oculta el explorador sin cerrar el proyecto y permite volver a mostrarlo', () => {
  const nodo = () => ({ replaceChildren(...hijos) { this.hijos = hijos; } });
  const lateral = nodo(), cabLateral = nodo();
  const abiertas = new Set(['/proyecto/src']);
  const pestanas = [{ ruta: '/proyecto/src/a.txt', sucio: true }];
  const E = { proyecto: '/proyecto', lateral: 'archivos', panelLateral: true, abiertas, pestanas, activa: pestanas[0] };
  const { pintarLateral, cambiarLateral } = crearProyecto({
    E, lateral, cabLateral, pestanasLat: nodo(), arbol: nodo(), buscarPanel: nodo(), gitPanel: nodo(), ftpPanel: nodo(),
    raiz: { classList: { toggle() {} } }, base: ruta => ruta.split('/').at(-1),
    h: (tipo, atributos, ...hijos) => ({ tipo, atributos, hijos }), ico: nombre => nombre,
    cerrarProyecto: () => { assert.fail('la X no debe cerrar el proyecto'); },
    medirVista: () => {},
  });
  pintarLateral();
  assert.equal(lateral.hidden, false);
  const x = cabLateral.hijos.find(b => b.hijos.includes('cerrar'));
  x.atributos.onclick();
  assert.equal(x.atributos['aria-label'], 'Ocultar panel lateral');
  assert.equal(lateral.hidden, true);
  assert.equal(E.proyecto, '/proyecto');
  assert.equal(E.abiertas, abiertas);
  assert.equal(E.pestanas, pestanas);
  assert.equal(E.activa, pestanas[0]);
  cambiarLateral('archivos');
  assert.equal(lateral.hidden, false);
});
