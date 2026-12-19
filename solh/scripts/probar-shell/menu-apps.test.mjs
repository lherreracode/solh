import test from 'node:test';
import assert from 'node:assert/strict';
import { crearMenuApps } from '../../profiles/kiosk/shell/menu-apps.js';

/** Un DOM mínimo: solo lo que usa el menú. */
const h = (tipo, attrs = {}, ...hijos) => ({
  tipo, attrs, children: hijos.flat().filter(x => x && typeof x === 'object'), value: '', scrollTop: 0,
  classList: { toggle() {}, add() {}, remove() {} },
  setAttribute(k, v) { this.attrs[k] = v; },
  replaceChildren(...n) { this.children = n.flat(); },
  append(...n) { this.children.push(...n); },
});

function montar() {
  const apps = new Map([['archivos', 'Archivos'], ['terminal', 'Terminal'], ['ajustes', 'Ajustes']].map(([id, nombre]) => [id, { id, nombre }]));
  let alCambiar, abierto = true, veces = 0, ocultado = 0;
  const abiertas = [], datos = {};
  const nodo = Object.assign(h('div'), { addEventListener: (_, f) => { alCambiar = f; }, matches: () => abierto, hidePopover: () => { ocultado++; } });
  const menu = crearMenuApps({
    nodo, h, ico: () => null, almacen: { leer: (k, d) => datos[k] ?? d, guardar: (k, v) => { datos[k] = v; } },
    dock: { orden: ['archivos', 'terminal'], fijada: () => false, alternarFijo() {} },
    buscarApp: id => apps.get(id), fijable: id => id !== 'ajustes', extras: ['ajustes'], juegos: [],
    abrir: a => abiertas.push(a.id), menuContextual() {}, alAbrirMenu: () => veces++,
  });
  const abrirMenu = () => alCambiar({ newState: 'open' });
  const parte = i => nodo.children[i];
  const nombres = () => parte(1).children.filter(x => x.tipo === 'button').map(x => x.attrs['data-id']);
  const buscar = () => parte(0).children.find(x => x.tipo === 'input');
  return { menu, abrirMenu, parte, nombres, buscar, abiertas, cerrar: () => { abierto = false; }, veces: () => veces, ocultado: () => ocultado };
}

test('al abrirse lista las aplicaciones en el orden del dock, más las que no se fijan', () => {
  const m = montar();
  m.abrirMenu();
  assert.deepEqual(m.nombres(), ['archivos', 'terminal', 'ajustes']);
  assert.equal(m.veces(), 1);
});

test('la búsqueda filtra y un clic cierra el menú y abre la aplicación', () => {
  const m = montar();
  m.abrirMenu();
  const campo = m.buscar();
  campo.value = 'TERMI';
  campo.attrs.oninput();
  assert.deepEqual(m.nombres(), ['terminal']);
  m.parte(1).children[0].attrs.onclick();
  assert.deepEqual(m.abiertas, ['terminal']);
  assert.equal(m.ocultado(), 1);
});

test('repintar no hace nada con el menú cerrado', () => {
  const m = montar();
  m.cerrar();
  assert.doesNotThrow(() => m.menu.repintar());
});
