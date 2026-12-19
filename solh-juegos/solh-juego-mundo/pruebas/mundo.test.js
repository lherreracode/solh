// Reglas de LH Mundo (sin navegador): node --test pruebas/
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { WORLD, COINS, createWorld, worldAction, stepWorld } from '../ui/world.js';
import { MUNDO } from '../ui/mundo.js';

const QUIETO = { left: false, right: false, down: false };

test('caminar a la derecha mueve y mira hacia ese lado; agacharse solo en el piso', () => {
  const s = worldAction(createWorld());
  for (let i = 0; i < 20; i++) stepWorld(s, QUIETO); // que asiente en el piso
  const x0 = s.player.x;
  for (let i = 0; i < 10; i++) stepWorld(s, { ...QUIETO, right: true });
  assert.ok(s.player.x > x0 && s.player.facing === 1);
  stepWorld(s, { ...QUIETO, left: true, down: true });
  assert.ok(s.player.crouching && s.player.facing === -1);
});

test('juntar una moneda suma; caerse termina; llegar a la meta gana', () => {
  const s = worldAction(createWorld());
  s.player.x = COINS[0].x - WORLD.SPRITE / 2;
  s.player.y = COINS[0].y - WORLD.SPRITE / 2;
  stepWorld(s, QUIETO);
  assert.equal(s.coinsCollected, 1);
  s.player.x = 700; s.player.y = WORLD.HEIGHT + 200; // en el hueco entre dos tramos de piso
  stepWorld(s, QUIETO);
  assert.equal(s.phase, 'over');
  const g = worldAction(createWorld());
  g.player.x = WORLD.GOAL_X;
  stepWorld(g, QUIETO);
  assert.equal(g.phase, 'won');
});

test('Mundo se mueve con las flechas y guarda las monedas como récord', () => {
  assert.deepEqual(MUNDO.teclas, { ArrowLeft: 'left', ArrowRight: 'right', ArrowDown: 'down' });
  assert.equal(MUNDO.record.clave, 'solh.games.v1.world.bestCoins', 'la clave de siempre: no se pierden los récords');
  assert.equal(MUNDO.puntos({ coinsCollected: 7 }), 7);
});
