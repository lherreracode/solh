import test from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';

globalThis.window = {};
globalThis.pedidos = [];
globalThis.apiDePrueba = async (ruta, datos) => {
  if (ruta === '/api/archivos/lugares') return [];
  if (ruta === '/api/bd/conexiones') return { conexiones: [
    { id: 'con', nombre: 'ConBase', motor: 'postgres', base: 'alimentar' },
    { id: 'sin', nombre: 'SinBase', motor: 'postgres', base: '' },
    { id: 'my', nombre: 'MiConBase', motor: 'mysql', base: 'tienda' },
  ] };
  assert.equal(ruta, '/api/bd/ejecutar');
  globalThis.pedidos.push(datos);
  const sql = JSON.parse(datos.texto).sql;
  const filas = /pg_database/.test(sql) ? [['otra_base']] : /schemata/.test(sql) ? [['public']] : [['clientes', 'tabla', 0, 0]];
  return { resultados: [{ columnas: (filas[0] ?? []).map((_, i) => 'c' + i), filas }] };
};

class Nodo {
  constructor(tipo, attrs = {}, ...hijos) {
    Object.assign(this, { tipo, attrs, hijos, style: {}, eventos: {} });
    this.dataset = Object.fromEntries(Object.entries(attrs).filter(([k]) => k.startsWith('data-')).map(([k, v]) => [k.slice(5), v]));
  }
  get classList() { return { toggle() {}, add() {}, remove() {} }; }
  remove() {}
  append(...hijos) { this.hijos.push(...hijos); }
  replaceChildren(...hijos) { this.hijos = hijos; }
  addEventListener(tipo, fn) { this.eventos[tipo] = fn; }
  setAttribute(k, v) { this.attrs[k] = v; }
  getAttribute(k) { return this.attrs[k]; }
  focus() { globalThis.focoDePrueba = this; }
  matches(s) { return s.startsWith('.') ? s.slice(1).split('.').every(c => this.attrs.class?.split(' ').includes(c)) : this.tipo === s; }
  closest(s) { return this.matches(s) ? this : null; }
  querySelectorAll(s) {
    return this.hijos.filter(h => h instanceof Nodo).flatMap(h => [
      ...(s.split(', ').some(sel => h.matches(sel)) ? [h] : []), ...h.querySelectorAll(s),
    ]);
  }
  querySelector(s) { return this.querySelectorAll(s)[0]; }
}

globalThis.hDePrueba = (tipo, attrs, ...hijos) => new Nodo(tipo, attrs, ...hijos);
const stubs = new Map([
  ['../../api.js', 'export const api = globalThis.apiDePrueba;'],
  ['../../dom.js', 'export const h = globalThis.hDePrueba, ico = () => null, almacen = {}, bytes = String;'],
  ['../../dialogos.js', 'export const crearDialogos = () => ({});'],
  ['../../dialogo-archivos.js', 'export const elegirRutas = null;'],
  ['../editor/editor-cm.js', 'export const CM = {}, extensiones = null, cargarLenguaje = null;'],
]);
const hooks = registerHooks({ resolve(s, c, resolver) {
  return stubs.has(s) ? { url: 'data:text/javascript,' + encodeURIComponent(stubs.get(s)), shortCircuit: true } : resolver(s, c);
} });
const { montar } = await import('../ui/bd.js');
hooks.deregister();


async function abrir(nombre) {
  globalThis.pedidos.length = 0;
  const contenedor = new Nodo('div');
  await montar(contenedor);
  const arbol = contenedor.querySelector('.bd-arbol');
  const fila = n => arbol.querySelectorAll('.ed-nodo').find(x => x.hijos.some(h => h?.attrs?.class === 'ed-nodo-nombre' && h.attrs.texto === n));
  arbol.eventos.click({ target: fila(nombre) });
  await new Promise(setImmediate);
  return { arbol, fila, sqls: globalThis.pedidos.map(p => JSON.stringify(p)) };
}

test('una conexión de Postgres con base muestra sus esquemas y no las demás bases del servidor', async () => {
  const { fila, sqls } = await abrir('ConBase');
  assert.ok(sqls.some(s => s.includes('schemata') && s.includes('alimentar')), sqls.join('\n'));
  assert.ok(!sqls.some(s => s.includes('pg_database')));
  assert.ok(fila('public'));
  assert.equal(fila('otra_base'), undefined);
});

test('una conexión de Postgres sin base sigue listando las bases del servidor', async () => {
  const { fila, sqls } = await abrir('SinBase');
  assert.ok(sqls.some(s => s.includes('pg_database')));
  assert.ok(fila('otra_base'));
});

test('una conexión de MySQL con base muestra directamente sus tablas', async () => {
  const { fila, sqls } = await abrir('MiConBase');
  assert.ok(sqls.some(s => s.includes('information_schema.tables') && s.includes('tienda')), sqls.join('\n'));
  assert.ok(fila('clientes'));
});

test('un esquema de Postgres se abre en carpetas y las tablas se leen al abrir «Tablas»', async () => {
  const { arbol, fila } = await abrir('ConBase');
  const pulsar = async n => { arbol.eventos.click({ target: fila(n) }); await new Promise(setImmediate); };
  await pulsar('public');
  for (const n of ['Tablas', 'Tablas foráneas', 'Vistas', 'Vistas materializadas', 'Índices', 'Funciones', 'Secuencias', 'Tipos de datos', 'Funciones de agregación']) assert.ok(fila(n), n);
  globalThis.pedidos.length = 0;
  await pulsar('Tablas');
  assert.ok(globalThis.pedidos.some(p => JSON.stringify(p).includes("relkind IN ('r','p')")), 'no leyó las tablas');
});

test('una tabla abre en Propiedades y sus solapas Datos y Diagrama se dibujan sin errores', async () => {
  globalThis.document = { createElementNS: (_, tipo) => new Nodo(tipo), querySelectorAll: () => [] };
  const todos = (nodo, f, r = []) => { if (nodo instanceof Nodo) { if (f(nodo)) r.push(nodo); nodo.hijos.forEach(x => todos(x, f, r)); } return r; };
  const pausa = async () => { for (let i = 0; i < 5; i++) await new Promise(setImmediate); };
  const contenedor = new Nodo('div');
  globalThis.pedidos.length = 0;
  await montar(contenedor);
  const arbol = contenedor.querySelector('.bd-arbol');
  const pulsar = async n => { arbol.eventos.click({ target: todos(arbol, x => x.matches('.ed-nodo')).find(x => x.hijos.some(h => h?.attrs?.texto === n)) }); await pausa(); };
  for (const n of ['ConBase', 'public', 'Tablas', 'clientes']) await pulsar(n);
  const boton = texto => todos(contenedor, x => x.tipo === 'button' && x.attrs.texto === texto).at(-1);
  const errores = () => todos(contenedor, x => x.attrs.class === 'bd-error').flatMap(x => x.hijos);
  for (const s of ['Propiedades', 'Datos', 'Diagrama']) assert.ok(boton(s), 'falta la solapa ' + s);
  assert.equal(boton('Propiedades').attrs['aria-selected'], 'true');
  for (const s of ['Columnas', 'Restricciones', 'Claves foráneas', 'Índices', 'Dependencias', 'Referencias', 'Particiones', 'Disparadores', 'Reglas', 'Políticas', 'Estadísticas', 'Permisos', 'DDL']) {
    assert.ok(boton(s), 'falta la sección ' + s);
    boton(s).attrs.onclick(); await pausa();
    assert.deepEqual(errores(), [], s);
  }
  for (const s of ['Datos', 'Diagrama']) { boton(s).attrs.onclick(); await pausa(); assert.deepEqual(errores(), [], s); }
});
