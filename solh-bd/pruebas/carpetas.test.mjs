import test from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';

let consultas = 0;
globalThis.window = {};
globalThis.apiDePrueba = async ruta => {
  if (ruta === '/api/archivos/lugares') return [];
  if (ruta === '/api/bd/conexiones') return { conexiones: [
    { id: 'local', nombre: 'Local', carpeta: 'LOCALHOST', motor: 'sqlite' },
    { id: 'prod', nombre: 'Producción', carpeta: 'PROD', motor: 'sqlite' },
    { id: 'libre', nombre: 'Sin carpeta', motor: 'sqlite' },
  ] };
  assert.equal(ruta, '/api/bd/ejecutar');
  consultas++;
  return { resultados: [{ filas: [['clientes', 'tabla', 0, 0]] }] };
};

class Nodo {
  constructor(tipo, attrs = {}, ...hijos) {
    Object.assign(this, { tipo, attrs, hijos, style: {}, eventos: {} });
    this.dataset = Object.fromEntries(Object.entries(attrs).filter(([k]) => k.startsWith('data-')).map(([k, v]) => [k.slice(5), v]));
  }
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
  ['../../dialogo-archivos.js', 'export const elegirRutas = async () => [];'],
  ['../../dialogos.js', 'export const crearDialogos = () => ({});'],
  ['../editor/editor-cm.js', 'export const CM = {}, extensiones = null, cargarLenguaje = null;'],
]);
const hooks = registerHooks({ resolve(s, c, resolver) {
  return stubs.has(s) ? { url: 'data:text/javascript,' + encodeURIComponent(stubs.get(s)), shortCircuit: true } : resolver(s, c);
} });
const { montar } = await import('../ui/bd.js');
hooks.deregister();

test('las carpetas amarillas se pliegan por separado y conservan las conexiones abiertas', async () => {
  const contenedor = new Nodo('div');
  await montar(contenedor);
  const arbol = contenedor.querySelector('.bd-arbol');
  const fila = nombre => arbol.querySelectorAll('.ed-nodo').find(n => n.attrs.title === nombre);
  const clic = nombre => arbol.eventos.click({ target: fila(nombre) });
  const tecla = (nombre, key) => arbol.eventos.keydown({ target: fila(nombre), key, preventDefault() {} });
  // Las carpetas nuevas empiezan cerradas (ui/bd.js): se abre la primera antes de seguir.
  assert.equal(fila('LOCALHOST')?.getAttribute('aria-expanded'), 'false');
  clic('LOCALHOST');
  assert.equal(fila('LOCALHOST').getAttribute('aria-expanded'), 'true');
  clic('Local');
  await new Promise(setImmediate);
  assert.ok(fila('clientes'));
  assert.equal(consultas, 1);
  clic('LOCALHOST');
  assert.equal(fila('LOCALHOST').getAttribute('aria-expanded'), 'false');
  assert.equal(globalThis.focoDePrueba, fila('LOCALHOST'));
  assert.equal(fila('Local'), undefined);
  assert.equal(fila('clientes'), undefined);
  assert.equal(fila('PROD').getAttribute('aria-expanded'), 'false');
  assert.equal(fila('Producción'), undefined);
  assert.ok(fila('Sin carpeta'));
  tecla('LOCALHOST', 'ArrowRight');
  assert.equal(fila('LOCALHOST').getAttribute('aria-expanded'), 'true');
  assert.ok(fila('clientes'));
  assert.equal(consultas, 1);
  tecla('LOCALHOST', 'ArrowLeft');
  contenedor.querySelector('.bd-filtro-arbol').attrs.oninput({ target: { value: 'x' } });
  assert.equal(fila('LOCALHOST').getAttribute('aria-expanded'), 'false');
});
