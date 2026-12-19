// Geometría de las ventanas (profiles/kiosk/shell/ventanas-geometria.js): mover, redimensionar, maximizar, cascada y reubicación, con nodos de mentira.
import test from 'node:test';
import assert from 'node:assert/strict';
import { crearGeometriaVentanas, MIN_ANCHO, MIN_ALTO, CASCADA, BORDES } from '../../profiles/kiosk/shell/ventanas-geometria.js';

const AREA = { x: 0, y: 34, w: 1000, h: 600 };
const PADRE = { left: 0, top: 0, width: 1000, height: 700 };

function nodoFalso({ left = 100, top = 80, width = 400, height = 300, clases = [], estilo = {} } = {}) {
  const c = new Set(clases);
  const n = {
    style: { left: '', top: '', width: '', height: '', ...estilo }, // como en el DOM: sin posición fija, vacío
    classList: { contains: k => c.has(k), add: k => c.add(k), remove: k => c.delete(k), toggle: (k, f) => { (f ? c.add(k) : c.delete(k)); return f; } },
    parentElement: { getBoundingClientRect: () => PADRE },
    getBoundingClientRect() {
      const px = v => (v === undefined || v === '' || v === 'auto' ? null : parseFloat(v));
      const l = px(this.style.left) ?? left, t = px(this.style.top) ?? top, w = px(this.style.width) ?? width, h = px(this.style.height) ?? height;
      return { left: l, top: t, width: w, height: h, right: l + w, bottom: t + h };
    },
  };
  return n;
}

function montar({ monitores = [], area = AREA, monitor = {} } = {}) {
  const oyentes = {}, cuadros = [];
  const doc = { addEventListener: (ev, fn) => (oyentes[ev] ??= []).push(fn) };
  const ventana = { innerWidth: 1000, innerHeight: 700, requestAnimationFrame: fn => { cuadros.push(fn); return cuadros.length; } };
  const g = crearGeometriaVentanas({
    zona: { clientWidth: 1000, clientHeight: 700 }, monitores: () => monitores, monitorDe: () => monitor.m ?? null, areaDe: () => area, areaPrincipal: () => area, doc, ventana,
  });
  const emitir = (ev, datos) => (oyentes[ev] ?? []).forEach(fn => fn(datos));
  const pintar = () => cuadros.splice(0).forEach(f => f());
  return { g, emitir, pintar };
}

const barra = { closest: s => (s === '.ventana-barra' ? {} : null) };
const eventoBarra = (extra = {}) => ({ button: 0, clientX: 300, clientY: 200, target: barra, preventDefault() { this.prevenido = true; }, ...extra });

test('mover: arrastrar la barra de título lleva la ventana, un cuadro a la vez, y al soltar queda sin la clase de movimiento', () => {
  const { g, emitir, pintar } = montar();
  const n = nodoFalso();
  const ev = eventoBarra();
  g.iniciarArrastre(n, ev);
  assert.equal(ev.prevenido, true);
  assert.ok(n.classList.contains('en-movimiento-ventana'));
  emitir('pointermove', { clientX: 310, clientY: 205 });
  emitir('pointermove', { clientX: 350, clientY: 260 }); // el último gana; un solo cuadro pendiente
  pintar();
  assert.equal(n.style.left, '150px'); // 100 + (350 - 300)
  assert.equal(n.style.top, '140px');  // 80 + (260 - 200)
  emitir('pointerup', {});
  assert.ok(!n.classList.contains('en-movimiento-ventana'));
  emitir('pointermove', { clientX: 900, clientY: 900 }); // ya no se mueve
  pintar();
  assert.equal(n.style.left, '150px');
});

test('mover: al soltar se aplica la última posición aunque no haya llegado el cuadro', () => {
  const { g, emitir } = montar();
  const n = nodoFalso();
  g.iniciarArrastre(n, eventoBarra());
  emitir('pointermove', { clientX: 320, clientY: 230 });
  emitir('pointerup', {});
  assert.equal(n.style.left, '120px');
  assert.equal(n.style.top, '110px');
});

test('mover: no arrastra desde el contenido, desde un botón, con otro botón del mouse ni maximizada', () => {
  const { g } = montar();
  const casos = [
    [nodoFalso(), eventoBarra({ target: { closest: () => null } })],                      // fuera de la barra
    [nodoFalso(), eventoBarra({ target: { closest: s => (s === '.ventana-barra' ? {} : {}) } })], // la barra, pero sobre un botón
    [nodoFalso(), eventoBarra({ button: 2 })],
    [nodoFalso({ clases: ['maximizada'] }), eventoBarra()],
  ];
  for (const [n, ev] of casos) {
    g.iniciarArrastre(n, ev);
    assert.ok(!n.classList.contains('en-movimiento-ventana'));
    assert.equal(ev.prevenido, undefined);
  }
});

function redimensionar(borde, dx, dy, nodo = nodoFalso()) {
  const { g } = montar();
  const oyentes = {};
  const asa = { setPointerCapture() {}, addEventListener: (ev, fn) => (oyentes[ev] = fn), removeEventListener(ev) { delete oyentes[ev]; } };
  const ev = { button: 0, clientX: 500, clientY: 400, pointerId: 1, currentTarget: asa, preventDefault() {}, stopPropagation() {} };
  g.iniciarRedimension(nodo, borde, ev);
  oyentes.pointermove({ clientX: 500 + dx, clientY: 400 + dy });
  const medidas = () => ({ left: nodo.style.left, top: nodo.style.top, width: nodo.style.width, height: nodo.style.height });
  return { nodo, oyentes, medidas };
}

test('redimensionar: cada borde mueve solo lo suyo', () => {
  assert.deepEqual(redimensionar('e', 50, 0).medidas(), { left: '100px', top: '80px', width: '450px', height: '300px' });
  assert.deepEqual(redimensionar('s', 0, 40).medidas(), { left: '100px', top: '80px', width: '400px', height: '340px' });
  assert.deepEqual(redimensionar('w', -30, 0).medidas(), { left: '70px', top: '80px', width: '430px', height: '300px' });
  assert.deepEqual(redimensionar('n', 0, -20).medidas(), { left: '100px', top: '60px', width: '400px', height: '320px' });
  assert.deepEqual(redimensionar('se', 10, 10).medidas(), { left: '100px', top: '80px', width: '410px', height: '310px' });
});

test('redimensionar: no baja del mínimo y no sale por arriba ni por la izquierda', () => {
  const chico = redimensionar('e', -900, 0).medidas();
  assert.equal(chico.width, MIN_ANCHO + 'px');
  assert.equal(redimensionar('s', 0, -900).medidas().height, MIN_ALTO + 'px');
  const arriba = redimensionar('n', 0, -900).medidas(); // tirar hacia arriba más allá del borde: top 0
  assert.equal(arriba.top, '0px');
  assert.equal(arriba.height, 380 + 'px'); // 300 + los 80 que había hasta el borde
  const izq = redimensionar('w', -900, 0).medidas();
  assert.equal(izq.left, '0px');
  assert.equal(izq.width, '500px');
});

test('redimensionar: no pasa del borde derecho ni del inferior del área, y al soltar se quitan los oyentes', () => {
  const r = redimensionar('se', 5000, 5000);
  assert.equal(r.medidas().width, '900px');  // 1000 - izquierda 100
  assert.equal(r.medidas().height, '620px'); // 700 - arriba 80
  r.oyentes.pointerup();
  assert.deepEqual(Object.keys(r.oyentes), []);
  assert.ok(!r.nodo.classList.contains('en-movimiento-ventana'));
});

test('redimensionar: una ventana maximizada no se redimensiona', () => {
  const n = nodoFalso({ clases: ['maximizada'] });
  const { g } = montar();
  let llamado = false;
  g.iniciarRedimension(n, 'e', { button: 0, preventDefault() { llamado = true; } });
  assert.equal(llamado, false);
  assert.equal(BORDES.length, 8);
});

test('maximizar y restaurar devuelven la posición anterior; repetir el mismo estado no hace nada', () => {
  const { g } = montar();
  const n = nodoFalso({ estilo: { left: '120px', top: '90px', width: '500px', height: '350px' } });
  assert.equal(g.maximizar(n, true), true);
  assert.ok(n.classList.contains('maximizada'));
  assert.deepEqual([n.style.left, n.style.top, n.style.width, n.style.height], ['', '', '', '']); // manda `inset: 0`
  assert.equal(g.maximizar(n, true), false);
  assert.equal(g.maximizar(n, false), true);
  assert.ok(!n.classList.contains('maximizada'));
  assert.deepEqual([n.style.left, n.style.top, n.style.width, n.style.height], ['120px', '90px', '500px', '350px']);
  assert.equal(g.maximizar(n, false), false);
});

test('maximizar con varios monitores ocupa el área del monitor en que está', () => {
  const area = { x: 1000, y: 34, w: 1920, h: 1000 };
  const { g } = montar({ monitores: [{}, {}], area, monitor: { m: { id: 'segundo' } } });
  const n = nodoFalso({ estilo: { left: '1100px', top: '100px', width: '400px', height: '300px' } });
  g.maximizar(n, true);
  assert.deepEqual([n.style.left, n.style.top, n.style.width, n.style.height], ['1000px', '34px', '1920px', '1000px']);
  g.maximizar(n, false);
  assert.deepEqual([n.style.left, n.style.top, n.style.width, n.style.height], ['1100px', '100px', '400px', '300px']);
});

test('ajustarMaximizada sin monitor conocido deja la medida a la hoja de estilos', () => {
  const { g } = montar({ monitores: [{}, {}], monitor: { m: null } });
  const n = nodoFalso({ estilo: { left: '5px', top: '5px', width: '9px', height: '9px' } });
  g.ajustarMaximizada(n);
  assert.deepEqual([n.style.left, n.style.top, n.style.width, n.style.height], ['', '', '', '']);
});

test('cascada: cada ventana nueva baja un paso, dentro del área, y respeta el tamaño que pide la aplicación', () => {
  const { g } = montar();
  const dimensiones = [];
  const v = i => ({ nodo: nodoFalso({ width: 500, height: 400 }), api: { dimensionar: n => { dimensiones.push(n); n.style.width = '640px'; n.style.height = '420px'; } } });
  const a = v(), b = v();
  g.colocarEnCascada(a, 0);
  g.colocarEnCascada(b, 1);
  assert.equal(dimensiones.length, 2);
  assert.deepEqual([a.nodo.style.left, a.nodo.style.top, a.nodo.style.width, a.nodo.style.height], [AREA.x + CASCADA + 'px', AREA.y + CASCADA + 'px', '640px', '420px']);
  assert.equal(b.nodo.style.left, AREA.x + CASCADA * 2 + 'px');
  assert.equal(b.nodo.style.top, AREA.y + CASCADA * 2 + 'px');
});

test('cascada: no recoloca una que ya tiene posición, ni una maximizada, ni una ventana inexistente', () => {
  const { g } = montar();
  const fija = { nodo: nodoFalso({ estilo: { left: '30px' } }), api: null };
  g.colocarEnCascada(fija, 0);
  assert.deepEqual([fija.nodo.style.left, fija.nodo.style.top], ['30px', '']);
  const max = { nodo: nodoFalso({ clases: ['maximizada'] }), api: null };
  g.colocarEnCascada(max, 0);
  assert.deepEqual([max.nodo.style.left, max.nodo.style.width], ['', '']);
  assert.doesNotThrow(() => g.colocarEnCascada(undefined, 0));
});

test('cascada: la posición no deja la ventana fuera del área', () => {
  const { g } = montar();
  const v = { nodo: nodoFalso({ width: 980, height: 590 }), api: null };
  g.colocarEnCascada(v, 5); // 6 pasos de cascada se pasarían del área: la ventana se queda pegada al borde derecho e inferior
  // Primero se ajusta al área (margen 2,5 % de ancho y 2 % de alto, con mínimos): 950 × 578.
  assert.deepEqual([v.nodo.style.width, v.nodo.style.height], ['950px', '578px']);
  assert.equal(v.nodo.style.left, AREA.x + AREA.w - 950 + 'px');
  assert.equal(v.nodo.style.top, AREA.y + AREA.h - 578 + 'px');
});

test('reubicar: trae a la principal la ventana que quedó fuera de la vista, y deja en paz las demás', () => {
  const { g } = montar();
  const fuera = nodoFalso({ estilo: { left: '2500px', top: '100px', width: '400px', height: '300px' } });
  const dentro = nodoFalso({ estilo: { left: '200px', top: '100px', width: '400px', height: '300px' } });
  const sinPosicion = nodoFalso();
  g.reubicar([fuera, dentro, sinPosicion]);
  assert.equal(fuera.style.left, AREA.x + 16 + 'px');
  assert.equal(fuera.style.top, AREA.y + 16 + 'px');
  assert.equal(dentro.style.left, '200px');
  assert.equal(sinPosicion.style.left, '');
});

test('reubicar: una maximizada se ajusta al monitor en que está', () => {
  const area = { x: 1920, y: 34, w: 1280, h: 700 };
  const { g } = montar({ monitores: [{}, {}], area, monitor: { m: {} } });
  const max = nodoFalso({ clases: ['maximizada'], estilo: { left: '0px', top: '0px', width: '10px', height: '10px' } });
  g.reubicar([max]);
  assert.deepEqual([max.style.left, max.style.top, max.style.width, max.style.height], ['1920px', '34px', '1280px', '700px']);
});
