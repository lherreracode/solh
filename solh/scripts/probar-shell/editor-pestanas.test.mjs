import test from 'node:test';
import assert from 'node:assert/strict';
import { crearPestanas } from '../../profiles/kiosk/shell/apps/editor/editor/pestanas.js';

function montar(t, otras = []) {
  const acciones = [];
  let tabs;
  const h = (tag, attrs, ...children) => {
    const node = Object.assign(new EventTarget(), {
      tag, attrs, children, contains: () => false,
      dataset: { pestana: attrs?.['data-pestana'] },
      classList: { add() {}, remove() {}, toggle() {} },
      closest(selector) { return selector === '.ed-tab' && attrs?.role === 'tab' ? this : null; },
      getBoundingClientRect() {
        const i = tabs.nodes.indexOf(this);
        return { left: i * 100, right: (i + 1) * 100, width: 100 };
      },
    });
    return node;
  };
  tabs = Object.assign(new EventTarget(), {
    nodes: [], scrollLeft: 0,
    replaceChildren(...nodes) { this.nodes = nodes; this.primera = nodes[0]; },
    querySelector() { return null; },
    querySelectorAll() { return this.nodes.filter(n => n.attrs.role === 'tab'); },
    contains(node) { return this.nodes.includes(node); },
    getBoundingClientRect() { return { left: 0, right: 300 }; },
  });
  const E = { pestanas: [t, ...otras], activa: t };
  const rendering = crearPestanas({
    E, tabs, h, ico: nombre => nombre, categoria: () => 'archivo', ICONO: {},
    barraWeb: { contains: () => false },
    activar: tab => { E.activa = tab; acciones.push(['activar', tab]); },
    guardarSesion: () => acciones.push(['guardar']),
    pintarInicio: () => {},
    editarDireccionWeb: tab => { E.activa = tab; tab.editandoDireccion = true; acciones.push(['editar', tab]); },
  });
  rendering.pintarTabs();
  return { acciones, solapa: tabs.primera, E, tabs, pintarTabs: rendering.pintarTabs };
}

test('la solapa web solo activa; el icono edita la dirección', () => {
  globalThis.document = {};
  const t = { tipo: 'web', nombre: 'ejemplo.com', url: 'https://ejemplo.com/' };
  const { acciones, solapa, E } = montar(t);
  solapa.dispatchEvent(new Event('click'));
  assert.equal(E.activa, t);
  assert.equal(t.editandoDireccion, undefined);
  const intro = Object.assign(new Event('keydown'), { key: 'Enter' });
  solapa.dispatchEvent(intro);
  assert.deepEqual(acciones, [['activar', t], ['activar', t]]);
  const icono = solapa.children[0];
  assert.equal(icono.attrs['aria-label'], 'Editar dirección');
  icono.attrs.onclick(new Event('click'));
  assert.equal(t.editandoDireccion, true);
  assert.deepEqual(acciones.at(-1), ['editar', t]);
});

test('una solapa de archivo sigue activándose con un clic', () => {
  globalThis.document = {};
  const t = { tipo: 'texto', nombre: 'a.txt', ruta: '/a.txt' };
  const { acciones, solapa, E } = montar(t);
  solapa.dispatchEvent(new Event('click'));
  assert.equal(E.activa, t);
  assert.deepEqual(acciones, [['activar', t]]);
});


test('dragging Editor tabs preserves dirty documents and the active web view', () => {
  globalThis.document = {};
  const text = { tipo: 'texto', nombre: 'dirty.txt', ruta: '/dirty.txt', sucio: true, documento: { texto: 'unsaved' } };
  const image = { tipo: 'imagen', nombre: 'picture.png', ruta: '/picture.png' };
  const web = { tipo: 'web', nombre: 'Teams', ruta: 'vista-web-1', id: 1, vista: {} };
  const f = montar(text, [image, web]);
  f.E.activa = web;
  const source = f.tabs.nodes[0];
  const target = f.tabs.nodes[2];
  const fire = (type, node, clientX) => {
    const event = new Event(type, { cancelable: true });
    Object.defineProperties(event, {
      target: { value: node }, clientX: { value: clientX },
      dataTransfer: { value: { setData() {} } },
    });
    f.tabs.dispatchEvent(event);
  };
  fire('dragstart', source, 10);
  text.nombre = 'changed-during-drag.txt';
  f.pintarTabs();
  assert.equal(f.tabs.nodes[0], source, 'rendering must not remove the native drag source');
  fire('dragover', target, 290);
  fire('drop', target, 290);
  assert.deepEqual(f.E.pestanas, [image, web, text]);
  assert.equal(f.E.activa, web);
  assert.equal(text.documento.texto, 'unsaved');
  assert.equal(text.sucio, true);
  assert.equal(f.E.pestanas[2], text);
  assert.ok(f.acciones.some(([action]) => action === 'guardar'));
  assert.ok(!f.acciones.some(([action]) => action === 'activar'));
});
