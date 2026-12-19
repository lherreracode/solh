import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

const fuente = readFileSync(new URL('../../profiles/kiosk/shell/main.js', import.meta.url), 'utf8');
const inicio = fuente.indexOf('const ATAJOS_ESCRITORIO =');
const fin = fuente.indexOf('\ndockApps.iniciar()', inicio);
assert.ok(inicio >= 0 && fin > inicio);

function probar(destino) {
  let escuchar;
  let prevenido = false;
  const menus = [];
  const abiertas = [];
  const body = {};
  const html = {};
  const zona = {};
  const elementos = { body, html, zona };
  const target = elementos[destino] ?? {
    matches: selector => selector.split(',').some(s => s.trim() === '.' + destino),
  };
  runInNewContext(fuente.slice(inicio, fin), {
    zona,
    document: { body, documentElement: html, addEventListener: (evento, fn) => {
      assert.equal(evento, 'contextmenu'); escuchar = fn;
    } },
    menuContextual: (...args) => menus.push(args),
    buscarApp: id => ({ id }),
    alternar: app => abiertas.push(app.id),
  });
  escuchar({ target, clientX: 1450, clientY: 320, preventDefault() { prevenido = true; } });
  return { prevenido, menus, abiertas, body };
}

function comprobarMenu(destino) {
  const r = probar(destino);
  assert.equal(r.prevenido, true);
  assert.equal(r.menus.length, 1);
  const [x, y, opciones, padre] = r.menus[0];
  assert.equal(x, 1450);
  assert.equal(y, 320);
  assert.equal(padre, r.body);
  assert.deepEqual(Array.from(opciones, o => o[0]), ['Abrir la terminal', 'Ajustes', 'Procesos']);
  opciones.forEach(([, abrir]) => abrir());
  assert.deepEqual(r.abiertas, ['terminal', 'ajustes', 'procesos']);
}

test('el fondo multimonitor abre el menú del escritorio en el punto pulsado', () => {
  comprobarMenu('fondo-monitor');
});

test('los fondos ya admitidos conservan el menú y sus acciones', () => {
  for (const destino of ['escritorio', 'iconos', 'body', 'html', 'zona']) comprobarMenu(destino);
});

test('las ventanas, el dock y el panel no abren el menú del escritorio', () => {
  for (const destino of ['app', 'dock', 'panel']) {
    const r = probar(destino);
    assert.equal(r.prevenido, false);
    assert.equal(r.menus.length, 0);
  }
});
