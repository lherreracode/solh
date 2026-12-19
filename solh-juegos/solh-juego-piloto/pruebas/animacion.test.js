// Pruebas de la elección de estados gráficos del avión de LH (etapa 1), con la definición real de la hoja.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { estadoAvion, cuadroDe } from '../ui/piloto/animacion.js';
import { RESPAWN, DURACION_RIZO } from '../ui/piloto/mundo.js';

const def = JSON.parse(readFileSync(new URL('../ui/piloto/sprites/player/lh-classic/animations.json', import.meta.url)));
const K = { respawn: RESPAWN, duracionRizo: DURACION_RIZO };
const base = { muerto: 0, rizo: 0, inclinacion: 0, vy: 0, t: 0 };
const estado = cambios => estadoAvion(def, { ...base, ...cambios }, K);

test('la definición tiene las animaciones de la etapa 1 y celdas de 64', () => {
  assert.equal(def.celda, 64);
  for (const a of ['normal', 'izquierda', 'derecha', 'ascenso', 'descenso', 'rizo', 'dano', 'destruccion']) assert.ok(def.animaciones[a], a);
  assert.equal(def.animaciones.rizo.usar.length, 8);
  assert.equal(def.animaciones.destruccion.cuadros, 8);
});

test('vuelo normal: cicla los cuadros buenos y nunca el 4.º (defectuoso)', () => {
  const vistos = new Set();
  for (let t = 0; t < 200; t++) { const e = estado({ t }); assert.equal(e.anim, 'normal'); vistos.add(e.cuadro); }
  assert.deepEqual([...vistos].sort(), [0, 1, 2]);
});

test('la hélice (cuadro) no avanza si la simulación no avanza: depende solo de t', () => {
  assert.equal(estado({ t: 37 }).cuadro, estado({ t: 37 }).cuadro);
});

test('inclinación: leve rota el cuadro de vuelo (máx. 14°), pronunciada usa los cuadros girados', () => {
  assert.equal(estado({ inclinacion: 0 }).rotacion, 0);
  const leveIzq = estado({ inclinacion: -0.4 }), leveDer = estado({ inclinacion: 0.4 });
  assert.equal(leveIzq.anim, 'normal');
  assert.ok(leveIzq.rotacion < 0 && leveDer.rotacion > 0 && Math.abs(leveDer.rotacion) <= 0.245 + 1e-9);
  assert.equal(estado({ inclinacion: -0.9 }).anim, 'izquierda');
  assert.equal(estado({ inclinacion: 0.9 }).anim, 'derecha');
});

test('ascenso al subir; al bajar NO se usa el descenso (sus cuadros están dados vuelta)', () => {
  assert.equal(estado({ vy: -1.7 }).anim, 'ascenso');
  assert.equal(estado({ vy: 1.7 }).anim, 'normal');
  for (let t = 0; t < 100; t++) assert.notEqual(estado({ vy: 1.7, t }).anim, 'descenso');
});

test('el rizo recorre sus 8 cuadros en orden a lo largo de la maniobra', () => {
  const cuadros = [];
  for (let r = DURACION_RIZO; r >= 1; r--) cuadros.push(estado({ rizo: r }).cuadro);
  assert.equal(cuadros[0], 0);
  assert.equal(cuadros.at(-1), 7);
  assert.deepEqual([...new Set(cuadros)], [0, 1, 2, 3, 4, 5, 6, 7]);
});

test('derribo: daño, luego destrucción completa, y después no se dibuja hasta reaparecer', () => {
  const secuencia = [];
  for (let m = RESPAWN; m >= 1; m--) { const e = estado({ muerto: m }); secuencia.push(e.oculto ? '-' : e.anim); }
  assert.equal(secuencia[0], 'dano');
  assert.ok(secuencia.includes('destruccion'));
  assert.equal(secuencia.at(-1), '-', 'al final del tiempo de reaparición ya no se ve');
  assert.ok(secuencia.indexOf('destruccion') > secuencia.lastIndexOf('dano'));
});

test('cuadroDe: animaciones de una vez se quedan en el último; vacías devuelven null', () => {
  assert.equal(cuadroDe({ usar: [4, 5, 6], pasosPorCuadro: 2, ciclo: false }, 100), 6);
  assert.equal(cuadroDe({ usar: [], pasosPorCuadro: 2 }, 3), null);
});
