import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const ruta = new URL('../../profiles/kiosk/shell/calendario-trabajos.js', import.meta.url);
const h = (tag, attrs = {}, ...hijos) => ({ tag, attrs, hijos: hijos.flat().filter(Boolean), value: attrs.value ?? '',
  setAttribute(k, v) { this.attrs[k] = v; }, append(...nuevos) { this.hijos.push(...nuevos); }, replaceChildren(...nuevos) { this.hijos = nuevos; } });
function nodos(nodo) { return [nodo, ...(nodo.hijos ?? []).flatMap(hijo => typeof hijo === 'object' ? nodos(hijo) : [])]; }
const clase = (raiz, valor) => nodos(raiz).filter(n => n.attrs?.class?.split(' ').includes(valor));

async function montar() {
  const fuente = readFileSync(ruta, 'utf8').replace(/^import .*;$/gm, '').replace('export function crearTrabajos', 'function crearTrabajos');
  const servidor = [{ id: 't1', titulo: 'Primera tarea', descripcion: 'Detalle', estado: 'por-hacer' }];
  const pedidos = [];
  let fallar = false;
  const api = async (ruta, opciones) => {
    pedidos.push([ruta, opciones]);
    if (fallar) throw new Error('Sin conexión');
    if (ruta.endsWith('/trabajos')) return { trabajos: structuredClone(servidor) };
    if (ruta.endsWith('/mover')) {
      const tarea = servidor.find(t => t.id === opciones.json.id);
      tarea.estado = opciones.json.estado;
      return structuredClone(tarea);
    }
    const tarea = { id: 't2', ...opciones.json, estado: 'por-hacer' };
    servidor.push(tarea);
    return structuredClone(tarea);
  };
  const dialogos = () => ({ modal: async ({ cuerpoNodo }) => {
    const entradas = nodos(cuerpoNodo);
    entradas.find(n => n.tag === 'input').value = 'Nueva tarea';
    entradas.find(n => n.tag === 'textarea').value = 'Descripción';
    return 'ok';
  } });
  const contenedor = h('main');
  const crear = Function('api', 'h', 'ico', 'crearDialogos', `${fuente}\nreturn crearTrabajos;`)(api, h, nombre => nombre, dialogos);
  const app = crear(contenedor);
  await app.mostrar();
  return { app, contenedor, servidor, pedidos, fallar: () => { fallar = true; } };
}

test('el tablero tiene cuatro columnas y permite crear tarjetas guardadas', async () => {
  const { contenedor, servidor, pedidos } = await montar();
  assert.deepEqual(clase(contenedor, 'tr-columna').map(c => c.attrs['aria-label']), ['Por hacer', 'Haciendo', 'En pruebas', 'Terminadas']);
  assert.equal(clase(contenedor, 'tr-tarjeta').length, 1);
  await clase(contenedor, 'tr-nueva')[0].attrs.onclick();
  assert.equal(servidor.length, 2);
  assert.equal(servidor[1].titulo, 'Nueva tarea');
  assert.equal(servidor[1].descripcion, 'Descripción');
  assert.equal(clase(contenedor, 'tr-tarjeta').length, 2);
  assert.equal(pedidos.at(-1)[0], '/api/calendario/trabajo');
});

test('el selector guarda el cambio de columna y el arrastre usa la misma operación', async () => {
  const { contenedor, servidor, pedidos } = await montar();
  const selector = clase(contenedor, 'tr-estado')[0];
  selector.value = 'haciendo';
  await selector.attrs.onchange();
  assert.equal(servidor[0].estado, 'haciendo');
  assert.equal(clase(clase(contenedor, 'tr-columna')[1], 'tr-tarjeta').length, 1);
  const datos = new Map();
  const dataTransfer = { setData: (k, v) => datos.set(k, v), getData: k => datos.get(k) ?? '' };
  clase(contenedor, 'tr-tarjeta')[0].attrs.ondragstart({ dataTransfer });
  await clase(contenedor, 'tr-columna')[2].attrs.ondrop({ preventDefault() {}, dataTransfer });
  assert.equal(servidor[0].estado, 'en-pruebas');
  assert.deepEqual(pedidos.at(-1)[1].json, { id: 't1', estado: 'en-pruebas' });
  await clase(contenedor, 'tr-columna')[3].attrs.ondrop({ preventDefault() {}, dataTransfer });
  assert.equal(servidor[0].estado, 'terminadas');
  await clase(contenedor, 'tr-columna')[0].attrs.ondrop({ preventDefault() {}, dataTransfer });
  assert.equal(servidor[0].estado, 'por-hacer');
});

test('un fallo al mover conserva la tarjeta original y muestra el error', async () => {
  const { contenedor, servidor, fallar } = await montar();
  fallar();
  const selector = clase(contenedor, 'tr-estado')[0];
  selector.value = 'haciendo';
  await selector.attrs.onchange();
  assert.equal(servidor[0].estado, 'por-hacer');
  assert.equal(clase(clase(contenedor, 'tr-columna')[0], 'tr-tarjeta').length, 1);
  assert.match(clase(contenedor, 'tr-mensaje')[0].textContent, /Sin conexión/);
});

test('arrastrar resalta el destino y limpia la señal al soltar o cancelar', async () => {
  const { app, contenedor, servidor, fallar } = await montar();
  const datos = new Map();
  const dataTransfer = { types: ['application/x-solh-trabajo'], setData: (k, v) => datos.set(k, v), getData: k => datos.get(k) ?? '' };
  const tarjeta = clase(contenedor, 'tr-tarjeta')[0];
  tarjeta.classList = { add() {}, remove() {} };
  tarjeta.attrs.ondragstart({ dataTransfer, currentTarget: tarjeta });
  const destino = clase(contenedor, 'tr-columna')[1];
  const marcas = new Set();
  destino.classList = { add: c => marcas.add(c), remove: c => marcas.delete(c) };
  let permitido = false;
  destino.attrs.ondragover({ dataTransfer, currentTarget: destino, preventDefault() { permitido = true; } });
  assert.equal(permitido, true);
  assert.equal(dataTransfer.dropEffect, 'move');
  assert.ok(marcas.has('tr-destino'));
  await destino.attrs.ondrop({ dataTransfer, currentTarget: destino, preventDefault() {} });
  assert.equal(servidor[0].estado, 'haciendo');
  assert.equal(marcas.has('tr-destino'), false);
  await app.mostrar();
  assert.equal(clase(clase(contenedor, 'tr-columna')[1], 'tr-tarjeta').length, 1);
  fallar();
  await clase(contenedor, 'tr-columna')[2].attrs.ondrop({ dataTransfer, preventDefault() {} });
  assert.equal(clase(clase(contenedor, 'tr-columna')[1], 'tr-tarjeta').length, 1);
  assert.match(clase(contenedor, 'tr-mensaje')[0].textContent, /Sin conexión/);
  tarjeta.attrs.ondragend({ currentTarget: tarjeta });
});

test('las tarjetas se pueden arrastrar', async () => {
  const { contenedor } = await montar();
  assert.equal(clase(contenedor, 'tr-tarjeta')[0].attrs.draggable, 'true');
});

test('volver a mostrar el tablero no lo repinta ni deshabilita nada si no hubo cambios', async () => {
  const { app, contenedor, servidor } = await montar();
  const tarjeta = clase(contenedor, 'tr-tarjeta')[0];
  const recarga = app.mostrar();
  assert.equal(clase(contenedor, 'tr-nueva')[0].disabled, false);
  assert.equal(clase(contenedor, 'tr-tarjeta')[0], tarjeta);
  await recarga;
  assert.equal(clase(contenedor, 'tr-tarjeta')[0], tarjeta);
  servidor[0].estado = 'terminadas';
  await app.mostrar();
  assert.equal(clase(clase(contenedor, 'tr-columna')[3], 'tr-tarjeta').length, 1);
});
