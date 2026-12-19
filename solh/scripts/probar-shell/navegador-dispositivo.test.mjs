import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

function preparar() {
  const h = (tag, attrs = {}, ...hijos) => ({ tag, ...attrs, hijos, style: {}, hidden: false,
    offsetWidth: 48, offsetHeight: 128,
    append(...nodos) { for (const n of nodos) { n.parent?.hijos.splice(n.parent.hijos.indexOf(n), 1); this.hijos.push(n); n.parent = this; } },
    insertBefore(n, antes) { n.parent?.hijos.splice(n.parent.hijos.indexOf(n), 1); this.hijos.splice(this.hijos.indexOf(antes), 0, n); n.parent = this; },
    getBoundingClientRect() { return { left: 10, top: 20, width: 800, height: 600 }; },
  });
  const clases = new Set();
  const escena = h('div');
  escena.classList = { toggle: (c, valor) => valor ? clases.add(c) : clases.delete(c), contains: c => clases.has(c) };
  let marco = { left: 200, right: 500, top: 50, bottom: 550 };
  const area = { querySelector: () => ({ getBoundingClientRect: () => marco }) };
  const barra = h('nav');
  const [rotar, foto, grabar, medios, descargas] = ['rotar', 'foto', 'grabar', 'medios', 'descargas'].map(n => h('button', { nombre: n }));
  barra.append(medios, descargas);
  const fuente = readFileSync(new URL('../../profiles/kiosk/shell/navegador-dispositivo.js', import.meta.url), 'utf8')
    .replace(/^import .*;$/gm, '').replace('export function', 'function');
  const crear = Function('h', fuente + '\nreturn crearBarraDispositivo;')(h);
  const controles = crear({ escena, area, barra, rotar, foto, grabar, medios, descargas });
  return { controles, escena, barra, rotar, foto, grabar, clases, marco: v => { marco = v; } };
}

test('con dispositivo, Rotar, Foto y Grabar se mueven juntos a la barra lateral', () => {
  const p = preparar();
  p.controles.actualizar(true);
  const lateral = p.escena.hijos[0];
  assert.deepEqual(lateral.hijos, [p.rotar, p.foto, p.grabar]);
  assert.equal(lateral.role, 'toolbar');
  assert.equal(lateral['aria-orientation'], 'vertical');
  assert.equal(lateral.hidden, false);
  assert.equal(p.barra.hijos.some(n => n === p.foto || n === p.grabar || n === p.rotar), false);
  assert.equal(lateral.style.left, '502px');
  assert.equal(lateral.style.top, '46px');
  assert.ok(p.clases.has('nv-con-dispositivo'));
});

test('sin dispositivo se restauran los mismos controles y su orden en la barra superior', () => {
  const p = preparar();
  p.controles.actualizar(true);
  p.grabar.grabando = true;
  p.controles.actualizar(false);
  assert.equal(p.escena.hijos[0].hidden, true);
  assert.deepEqual(p.barra.hijos.map(n => n.nombre), ['rotar', 'medios', 'foto', 'grabar', 'descargas']);
  assert.equal(p.grabar.grabando, true);
  assert.equal(p.clases.has('nv-con-dispositivo'), false);
});

test('al rotar o reducir el área la barra se mantiene dentro de la escena', () => {
  const p = preparar();
  p.controles.actualizar(true);
  p.marco({ right: 900, top: 800 });
  p.controles.ajustar();
  assert.equal(p.escena.hijos[0].style.left, '744px');
  assert.equal(p.escena.hijos[0].style.top, '464px');
});
