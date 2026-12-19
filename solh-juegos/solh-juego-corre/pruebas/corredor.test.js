// Reglas de LH Corre y Salta (sin navegador): node --test pruebas/
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { RUNNER, createRunner, runnerAction, runnerScore, stepRunner, collides } from '../ui/runner.js';
import { CORREDOR } from '../ui/corredor.js';

test('empieza quieto; la acción arranca y después salta', () => {
  let s = createRunner();
  stepRunner(s);
  assert.equal(s.distance, 0, 'sin empezar no avanza');
  s = runnerAction(s);
  assert.equal(s.phase, 'running');
  runnerAction(s);
  assert.ok(!s.player.onGround && s.player.vy === RUNNER.JUMP_VELOCITY);
  for (let i = 0; i < 120; i++) stepRunner(s, () => 0.99);
  assert.ok(s.player.onGround, 'vuelve al piso');
});

test('un obstáculo encima termina la partida; los puntos salen de la distancia', () => {
  const s = runnerAction(createRunner());
  s.obstacles.push({ x: RUNNER.PLAYER_X + 30, width: 44, height: 60 });
  assert.ok(collides(s, s.obstacles[0]));
  stepRunner(s, () => 0);
  assert.equal(s.phase, 'over');
  assert.equal(runnerScore({ distance: 123 }), 12);
});

test('Corre no se mueve con flechas: solo salta', () => {
  assert.deepEqual(CORREDOR.teclas, {});
  assert.equal(CORREDOR.record.clave, 'solh.games.v1.runner.best', 'la clave de siempre: no se pierden los récords');
});
