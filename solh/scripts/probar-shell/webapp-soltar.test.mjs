// Files dropped on a web app view (Teams, WhatsApp) from another window that overlaps it.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const fuente = (await readFile(new URL('../../profiles/kiosk/shell/webapp.js', import.meta.url), 'utf8'))
  .replace(/^import .*$/gm, '').replace(/^export /gm, '');

function montar() {
  const mensajes = [];
  const caja = { left: 100, top: 100, right: 700, bottom: 500, width: 600, height: 400 };
  let tapada = false;
  const clases = new Set(['activa']);
  const otra = { classList: { contains: c => c === 'activa' }, style: { zIndex: '5' }, getBoundingClientRect: () => caja };
  const nodo = new EventTarget();
  Object.assign(nodo, { isConnected: true, style: { zIndex: '1' }, classList: { contains: c => clases.has(c) } });
  nodo.addEventListener('pointerdown', () => { nodo.style.zIndex = '9'; }); // what the window manager does
  const hueco = new EventTarget();
  Object.assign(hueco, { closest: () => nodo, getBoundingClientRect: () => caja });
  const document = {
    body: {}, getElementById: () => null,
    querySelectorAll: sel => (sel === 'section.app.activa' && tapada ? [nodo, otra] : []),
  };
  class Observador { observe() {} disconnect() {} }
  const cuadros = [];
  const vigilar = new Function('puente', 'document', 'MutationObserver', 'ResizeObserver', 'requestAnimationFrame', 'cancelAnimationFrame',
    'setInterval', 'clearInterval', 'addEventListener', 'innerWidth', 'innerHeight', 'PointerEvent', 'Element',
    'SOLTAR_RUTAS', 'ARRASTRE_SOBRE', 'ARRASTRE_FIN', `${fuente}\nreturn vigilar;`)(
    { enviar: (_, m) => mensajes.push(m), escuchar() {} }, document, Observador, Observador, f => cuadros.push(f), () => {},
    () => 0, () => {}, () => {}, 1920, 1080, Event, class {}, 'soltar', 'sobre', 'fin');
  let activa = true;
  vigilar(hueco, 'teams', { activa: () => activa });
  const pintar = () => cuadros.splice(0).forEach(f => f());
  const soltar = () => hueco.dispatchEvent(Object.assign(new Event('soltar'), { detail: { rutas: ['/a.png'], x: 150, y: 160 } }));
  return { mensajes, pintar, soltar, tapar: () => { tapada = true; }, desactivar: () => { activa = false; } };
}

test('a drop reaches a view hidden behind an overlapping window, and its window comes to the front', () => {
  const m = montar();
  m.pintar();
  m.tapar();
  m.pintar();
  m.mensajes.length = 0;
  m.soltar();
  assert.deepEqual(m.mensajes.map(x => x.orden), ['mostrar', 'soltar']);
  assert.deepEqual({ x: m.mensajes[1].x, y: m.mensajes[1].y, rutas: m.mensajes[1].rutas }, { x: 50, y: 60, rutas: ['/a.png'] });
});

test('a view that is not the active tab ignores the drop', () => {
  const m = montar();
  m.pintar();
  m.desactivar();
  m.mensajes.length = 0;
  m.soltar();
  assert.deepEqual(m.mensajes, []);
});
