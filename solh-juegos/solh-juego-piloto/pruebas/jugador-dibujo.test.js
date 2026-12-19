import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { crearJugadores } from '../ui/piloto/dibujo-secciones/jugadores.js';

const def = JSON.parse(readFileSync(new URL('../ui/piloto/sprites/player/lh-classic/animations.json', import.meta.url)));

test('el fogonazo no sustituye la pose del avión ni forma parte de su contorno', t => {
  const operaciones = [];
  const ctx = { save() {}, restore() {}, translate() {}, drawImage() { operaciones.push('avión'); } };
  const documentoAnterior = Object.getOwnPropertyDescriptor(globalThis, 'document');
  Object.defineProperty(globalThis, 'document', { configurable: true, value: {
    createElement: () => ({ getContext: () => ({ drawImage() {}, fillRect() {} }) }),
  } });
  t.after(() => {
    if (documentoAnterior) Object.defineProperty(globalThis, 'document', documentoAnterior);
    else delete globalThis.document;
  });

  const C = {
    ctx, E: 1, H: { def, lienzo(anim, cuadro) {
      operaciones.push([anim, cuadro]);
      return { width: 64, height: 64 };
    } },
    ix: p => p.x, iy: p => p.y, pixeles() {}, logico() {}, hojas: {},
    rastro: [], inclinacion: 0.8, fogonazo: 0,
    DP: { fogonazos() { if (C.fogonazo) operaciones.push('fogonazo'); } },
  };
  const { jugadorHoja } = crearJugadores(C);
  const j = { jugador: { x: 20, y: 30 }, t: 10, vidas: 3 };
  jugadorHoja(j);
  assert.deepEqual(operaciones.splice(0), [['derecha', 3], 'avión']);
  C.fogonazo = 3;
  jugadorHoja(j);
  assert.deepEqual(operaciones, [['derecha', 3], 'avión', 'fogonazo']);
});
