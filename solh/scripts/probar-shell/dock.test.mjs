import test from 'node:test';
import assert from 'node:assert/strict';
import { crearDock } from '../../profiles/kiosk/shell/dock.js';

/** Un DOM mínimo: solo lo que usa el dock. */
function nodo(attrs = {}) {
  const n = {
    attrs, children: [], tabIndex: -1, parent: null, escuchas: {},
    dataset: Object.fromEntries(Object.entries(attrs).filter(([k, v]) => k.startsWith('data-') && v != null).map(([k, v]) => [k.slice(5), v])),
    classList: { add() {}, remove() {} },
    addEventListener(t, f) { n.escuchas[t] = f; },
    setAttribute(k, v) { n.attrs[k] = v; }, removeAttribute(k) { delete n.attrs[k]; }, hasAttribute: k => n.attrs[k] != null,
    toggleAttribute(k, v) { if (v) n.attrs[k] = ''; else delete n.attrs[k]; },
    append(...hijos) { for (const x of hijos) if (x) n.insertBefore(x, null); },
    insertBefore(x, antes) { x.remove(); x.parent = n; const i = n.children.indexOf(antes); n.children.splice(i < 0 ? n.children.length : i, 0, x); },
    remove() { if (n.parent) n.parent.children.splice(n.parent.children.indexOf(n), 1); n.parent = null; },
    querySelector: () => n.children.find(x => x.attrs['data-nativa']) ?? null,
    get firstElementChild() { return n.children[0]; },
  };
  return n;
}

function montar(guardado = {}) {
  const datos = { ...guardado };
  const porId = new Map(['archivos', 'terminal', 'tienda'].map(id => [id, { id, nombre: id, listo: true }]));
  const dock = nodo(), raiz = nodo(), abiertas = new Set(), avisos = { vacio: 0, fijar: 0 };
  const api = crearDock({
    nodo: dock, porId, ico: () => null, h: (_, attrs) => nodo(attrs),
    almacen: { leer: (k, d) => datos[k] ?? d, guardar: (k, v) => { datos[k] = v; } },
    menuContextual: () => {}, estaAbierta: id => abiertas.has(id), pulsar: () => {}, abrir: () => {},
    alCambiarVacio: () => avisos.vacio++, alFijar: () => avisos.fijar++,
    pagina: { documentElement: raiz, addEventListener() {} }, ventana: { addEventListener() {} },
  });
  api.iniciar();
  const ids = () => dock.children.map(b => b.dataset.id ?? 'nativa');
  return { api, dock, datos, porId, abiertas, avisos, ids, raiz };
}

test('dibuja los fijados en el orden guardado y marca los que tienen ventana', () => {
  const { api, abiertas, ids } = montar({ 'dock.orden': 'terminal,archivos' });
  assert.deepEqual(ids(), ['terminal', 'archivos']);
  abiertas.add('terminal');
  api.marcarAbiertas();
  assert.equal(api.boton('terminal').attrs['aria-pressed'], 'true');
  assert.equal(api.boton('archivos').attrs['aria-pressed'], 'false');
});

test('fijar y liberar se guardan, y un fijado queda antes de las ventanas nativas', () => {
  const { api, dock, datos, ids, avisos } = montar();
  dock.append(nodo({ 'data-nativa': '7' }));
  api.alternarFijo('tienda', true);
  assert.deepEqual(ids(), ['archivos', 'terminal', 'tienda', 'nativa']);
  assert.equal(datos['dock.fijos'], 'archivos,terminal,tienda');
  assert.equal(avisos.fijar, 1);
  api.alternarFijo('archivos', false);
  assert.equal(api.boton('archivos'), null);
  assert.equal(api.fijada('archivos'), false);
});

test('al quedar vacío se esconde y avisa; al volver a tener algo, también', () => {
  const { api, dock, raiz, avisos } = montar({ 'dock.fijos': '' });
  assert.equal(dock.hidden, true);
  assert.ok(raiz.hasAttribute('data-dock-vacio'));
  api.alternarFijo('archivos', true);
  assert.equal(dock.hidden, false);
  assert.equal(avisos.vacio, 2);
});

test('una aplicación recién instalada se fija sola solo si viene por omisión y el dock no se tocó', () => {
  const { api, porId, ids } = montar();
  porId.set('editor', { id: 'editor', nombre: 'Editor', listo: true });
  api.agregar('editor');
  assert.ok(ids().includes('editor'));
  api.quitar('editor');
  assert.ok(!ids().includes('editor') && !api.orden.includes('editor'));
});
