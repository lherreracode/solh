import test from 'node:test';
import assert from 'node:assert/strict';
import { iniciarPedidos } from '../../profiles/kiosk/shell/pedidos.js';
import * as visor from '../../profiles/kiosk/shell/archivos-visor.js';

test('Archivos y Apariencia abren el visor mediante el gestor de ventanas', async () => {
  globalThis.document = new EventTarget();
  document.documentElement = { dataset: {} };
  const app = { id: 'imagen' };
  const abiertas = [];
  const pedidos = [];
  let activa;
  iniciarPedidos({
    buscar: id => id === app.id ? app : null,
    activa: () => activa,
    boton: () => null,
    conCarga: (_, tarea) => tarea(),
    lanzar: m => { activa = m.id; abiertas.push(m.id); },
    montar: () => ({ api: { abrir: d => pedidos.push(d) } }),
    complementos: () => [],
  });
  const imagenes = [{ nombre: 'a.png' }, { nombre: 'b.png' }];
  const fondos = [{ nombre: 'Fondo', url: 'https://example.org/fondo.jpg' }];
  // Evita que el fallback del diálogo anterior enmascare la falta del pedido.
  document.createElement = () => assert.fail('el visor no debe montar un diálogo desde el lanzador');
  visor.mostrarImagen('/fotos', imagenes, 1);
  await new Promise(resolve => setImmediate(resolve));
  visor.mostrarGaleria(fondos);
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(abiertas, ['imagen']);
  assert.deepEqual(pedidos.map(({ imagenes, indice }) => [imagenes, indice]), [[imagenes, 1], [fondos, 0]]);
  assert.equal(pedidos[1].obtenerUrl(fondos[0]), fondos[0].url);
});
