// Pruebas del motor común de los juegos de LH (sin navegador): node --test pruebas/
// Este archivo es igual en solh-juego-corre y solh-juego-mundo; solo cambia la definición que prueba (DEFINICION, abajo).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { stepsFor, createAccumulator, resetAccumulator, STEP_MS, MAX_STEPS_PER_FRAME } from '../ui/juegos/loop.js';
import { leerRecord, guardarRecord, valido } from '../ui/juegos/records.js';
import { DEFINICION } from './definicion.js';

const almacen = () => { const m = new Map(); return { getItem: k => m.get(k) ?? null, setItem: (k, v) => m.set(k, v), m }; };
/** Un contexto de canvas que acepta cualquier llamada (para comprobar que el dibujo no falla). */
const lienzo = () => new Proxy({}, { get: (o, k) => k in o ? o[k] : (k === 'createLinearGradient' ? () => ({ addColorStop() {} }) : () => {}), set: (o, k, v) => { o[k] = v; return true; } });
const sprites = () => { const s = {}; return { idle: s, run: [s, s, s, s], jump: s, fall: s, crouchIdle: s, crouchRun: [s, s, s, s] }; };

test('el bucle avanza en pasos fijos y no recupera una pausa larga', () => {
  const a = createAccumulator();
  assert.equal(stepsFor(a, 1000), 0, 'el primer cuadro solo fija el reloj');
  assert.equal(stepsFor(a, 1000 + STEP_MS * 3 + 1), 3);
  assert.equal(stepsFor(a, 1000 + 60_000), MAX_STEPS_PER_FRAME, 'tras una pausa no se disparan cientos de pasos');
  resetAccumulator(a);
  assert.equal(stepsFor(a, 99_999), 0);
});

test('el récord solo se guarda si mejora, dentro del límite del juego, y sobrevive a un almacenamiento roto', () => {
  const r = { clave: 'prueba', limite: 100 };
  const s = almacen();
  assert.equal(leerRecord(r, s), 0);
  assert.deepEqual(guardarRecord(r, 40, s), { best: 40, saved: true });
  assert.deepEqual(guardarRecord(r, 10, s), { best: 40, saved: true }, 'no baja');
  assert.deepEqual(guardarRecord(r, 101, s), { best: 40, saved: true }, 'fuera del límite no cuenta');
  s.setItem('prueba', 'basura');
  assert.equal(leerRecord(r, s), 0);
  assert.ok(!valido(r, 1.5) && !valido(r, -1) && valido(r, 0));
  const roto = { getItem: () => { throw new Error('x'); }, setItem: () => { throw new Error('x'); } };
  assert.equal(leerRecord(r, roto), 0);
  assert.deepEqual(guardarRecord(r, 5, roto), { best: 5, saved: false });
});

test('la definición del juego trae todo lo que el motor usa', () => {
  const d = DEFINICION;
  for (const k of ['ancho', 'alto']) assert.ok(Number.isInteger(d[k]) && d[k] > 0, k);
  for (const k of ['ayuda', 'etiquetaPuntos']) assert.ok(typeof d[k] === 'string' && d[k], k);
  assert.ok(d.record.clave.startsWith('solh.games.v1.') && d.record.limite > 0);
  assert.equal(typeof d.teclas, 'object');
  for (const k of ['crear', 'avanzar', 'accion', 'puntos', 'dibujar']) assert.equal(typeof d[k], 'function', k);
  // Una partida corta de punta a punta, como la juega el motor: empezar, avanzar, dibujar.
  let e = d.crear();
  assert.equal(e.phase, 'ready');
  e = d.accion(e);
  assert.equal(e.phase, 'running');
  const entrada = { left: false, right: true, down: false };
  for (let i = 0; i < 30; i++) d.avanzar(e, entrada);
  assert.ok(Number.isInteger(d.puntos(e)) && d.puntos(e) >= 0);
  d.dibujar(lienzo(), e, sprites(), entrada);
});
