// Pruebas de profiles/kiosk/shell/puente.js: node --test scripts/probar-shell/
import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const SHELL = fileURLToPath(new URL('../../profiles/kiosk/shell/', import.meta.url));
const { CANALES, disponible, enviar, escuchar } = await import(join(SHELL, 'puente.js'));

// Un `window` falso con los manejadores de WebKit que registra el visor.
let enviados;
beforeEach(() => {
  enviados = [];
  const manejador = canal => ({ postMessage: texto => enviados.push([canal, texto]) });
  globalThis.window = new EventTarget();
  globalThis.window.webkit = { messageHandlers: { solh: manejador('solh'), navegador: manejador('navegador') } };
});

test('enviar manda el mensaje como JSON por el canal pedido', () => {
  assert.equal(enviar('navegador', { tipo: 'abrir', url: 'https://ejemplo.org/' }), true);
  assert.equal(enviar('solh', { hueco: [1, 2, 3, 4] }), true);
  assert.deepEqual(enviados, [
    ['navegador', '{"tipo":"abrir","url":"https://ejemplo.org/"}'],
    ['solh', '{"hueco":[1,2,3,4]}'],
  ]);
});

test('un canal que el visor no atiende no se usa, aunque exista en window.webkit', () => {
  window.webkit.messageHandlers.otro = { postMessage: () => assert.fail('no debía mandarse') };
  assert.deepEqual(CANALES, ['solh', 'navegador', 'archivos', 'imprimir', 'salir', 'clave']);
  assert.equal(disponible('otro'), false);
  assert.equal(enviar('otro', {}), false);
});

test('fuera del visor no hay puente y enviar no falla', () => {
  globalThis.window = new EventTarget();
  assert.equal(disponible(), false);
  assert.equal(disponible('navegador'), false);
  assert.equal(enviar('solh', { a: 1 }), false);
  delete globalThis.window;
  assert.equal(disponible(), false);
  assert.equal(enviar('solh', { a: 1 }), false);
});

test('si el visor rechaza el mensaje, enviar devuelve false sin lanzar', () => {
  window.webkit.messageHandlers.solh = { postMessage: () => { throw new Error('cerrado'); } };
  assert.equal(enviar('solh', {}), false);
});

test('escuchar entrega el detail de los eventos solh:<nombre> hasta que se aborta', () => {
  const recibidos = [];
  const fin = new AbortController();
  escuchar('navegador', d => recibidos.push(d), { signal: fin.signal });
  window.dispatchEvent(new CustomEvent('solh:navegador', { detail: { tipo: 'estado' } }));
  window.dispatchEvent(new CustomEvent('solh:otro', { detail: 'no' }));
  fin.abort();
  window.dispatchEvent(new CustomEvent('solh:navegador', { detail: { tipo: 'tarde' } }));
  assert.deepEqual(recibidos, [{ tipo: 'estado' }]);
});

test('ningún archivo del shell fuera de puente.js usa el puente de WebKit', () => {
  const malos = [];
  const recorrer = carpeta => {
    for (const n of readdirSync(carpeta)) {
      const p = join(carpeta, n);
      if (statSync(p).isDirectory()) recorrer(p);
      else if (n.endsWith('.js') && n !== 'puente.js' && /messageHandlers|window\.webkit|cefQuery/.test(readFileSync(p, 'utf8'))) malos.push(relative(SHELL, p));
    }
  };
  recorrer(SHELL);
  assert.deepEqual(malos, []);
});

test('con CEF, enviar usa la función que inyecta el visor, con canal y JSON en texto', () => {
  const llamadas = [];
  globalThis.window = new EventTarget();
  globalThis.window.__solhVisor = (canal, datos) => llamadas.push([canal, datos]);
  assert.equal(disponible('navegador'), true);
  assert.equal(enviar('navegador', { tipo: 'cerrar', id: 3 }), true);
  assert.equal(enviar('otro', {}), false);
  assert.deepEqual(llamadas, [['navegador', '{"tipo":"cerrar","id":3}']]);
});

test('con CEF, si la función del visor lanza, enviar devuelve false', () => {
  globalThis.window = new EventTarget();
  globalThis.window.__solhVisor = () => { throw new Error('cerrado'); };
  assert.equal(enviar('solh', {}), false);
});

test('si están los dos motores, manda WebKit (nunca por los dos)', () => {
  window.__solhVisor = () => assert.fail('no debía usarse');
  assert.equal(enviar('solh', { a: 1 }), true);
  assert.deepEqual(enviados, [['solh', '{"a":1}']]);
});
