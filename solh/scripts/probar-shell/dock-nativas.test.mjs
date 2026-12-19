import test from 'node:test';
import assert from 'node:assert/strict';
import { appDeVentana, iniciarDockNativas } from '../../profiles/kiosk/shell/dock-nativas.js';

test('reconoce la aplicación de Linux de una ventana por su clase', () => {
  const apps = [{ id: 'dbeaver-ce', nombre: 'DBeaver Community' }];
  assert.equal(appDeVentana('DBeaver', apps), apps[0]);
  assert.equal(appDeVentana('Dbeaver', apps), apps[0]);
  assert.equal(appDeVentana('otra', apps), null);
  assert.equal(appDeVentana('', apps), null);
});

test('las ventanas nativas aparecen en el dock, se activan con un clic y se quitan al cerrarse', async () => {
  const dock = [];
  const h = (_, attrs) => ({ attrs, setAttribute(k, v) { this.attrs[k] = v; }, remove() { dock.splice(dock.indexOf(this), 1); } });
  let ventanas = [{ id: 4, titulo: 'DBeaver', clase: 'DBeaver' }];
  const pedidos = [];
  const api = async (ruta, op) => { pedidos.push([ruta, op]); return { ventanas }; };
  const { actualizar } = iniciarDockNativas({ dock: { append: b => dock.push(b) }, api, h, ico: () => null, apps: [], alCambiar: () => {}, pagina: { hidden: true }, esperar: () => {} });
  await actualizar(); await actualizar();
  assert.equal(dock.length, 1);
  assert.equal(dock[0].attrs['aria-label'], 'DBeaver');
  await dock[0].attrs.onclick();
  assert.deepEqual(pedidos.at(-1), ['/api/ventanas/activar', { metodo: 'POST', params: { id: '4' } }]);
  ventanas = [];
  await actualizar();
  assert.equal(dock.length, 0);
});
