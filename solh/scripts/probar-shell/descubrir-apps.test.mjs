// Descubrimiento inicial de aplicaciones (profiles/kiosk/shell/descubrir-apps.js): consultas concurrentes, fallos aislados y orden estable.
import test from 'node:test';
import assert from 'node:assert/strict';
import { descubrirApps } from '../../profiles/kiosk/shell/descubrir-apps.js';

const COMP = [{ id: 'bd' }, { id: 'correo' }];
const LINUX = [{ id: 'vpn' }];
const respuestas = { '/api/apps': { apps: COMP }, '/api/apps-linux': { apps: LINUX }, '/api/instalador/estado': { vivo: true } };
const falla = () => Promise.reject(new Error('sin servicio'));

test('devuelve las tres categorías', async () => {
  const r = await descubrirApps(async ruta => respuestas[ruta]);
  assert.deepEqual(r, { complementos: COMP, appsLinux: LINUX, vivo: true });
});

test('las tres consultas salen juntas, sin esperar a que termine la anterior', async () => {
  const pedidas = [];
  const pendientes = [];
  const api = ruta => { pedidas.push(ruta); return new Promise(res => pendientes.push(() => res(respuestas[ruta]))); };
  const p = descubrirApps(api);
  assert.deepEqual(pedidas, ['/api/apps', '/api/apps-linux', '/api/instalador/estado']); // las tres ya están en vuelo
  pendientes.forEach(f => f());
  assert.equal((await p).complementos, COMP);
});

test('si una consulta falla, solo esa categoría queda vacía', async () => {
  for (const [rota, esperado] of [
    ['/api/apps', { complementos: [], appsLinux: LINUX, vivo: true }],
    ['/api/apps-linux', { complementos: COMP, appsLinux: [], vivo: true }],
    ['/api/instalador/estado', { complementos: COMP, appsLinux: LINUX, vivo: false }],
  ]) {
    const r = await descubrirApps(ruta => (ruta === rota ? falla() : Promise.resolve(respuestas[ruta])));
    assert.deepEqual(r, esperado, rota);
  }
});

test('respuestas vacías o sin el campo esperado no rompen', async () => {
  const r = await descubrirApps(async () => ({}));
  assert.deepEqual(r, { complementos: [], appsLinux: [], vivo: false });
  assert.deepEqual(await descubrirApps(falla), { complementos: [], appsLinux: [], vivo: false });
});

test('el orden del resultado no depende de qué respuesta llega primero', async () => {
  const esperar = (ms, v) => new Promise(res => setTimeout(() => res(v), ms));
  const demoras = { '/api/apps': 30, '/api/apps-linux': 10, '/api/instalador/estado': 0 }; // responden al revés del pedido
  const r = await descubrirApps(ruta => esperar(demoras[ruta], respuestas[ruta]));
  assert.deepEqual(r, { complementos: COMP, appsLinux: LINUX, vivo: true });
  assert.deepEqual(r.complementos.map(c => c.id), ['bd', 'correo']);
});
