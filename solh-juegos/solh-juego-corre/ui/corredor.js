// LH Corre y Salta: la definición del juego que monta el motor común (juegos/montar.js). La lógica está en runner.js; aquí, el dibujo y
// lo que el motor necesita saber (tamaño, ayuda, récord). Dibujo portado de simulador-lh: recibe el estado y no lo modifica.
import { RUNNER, createRunner, runnerAction, runnerScore, stepRunner } from './runner.js';

function obstacle(ctx, o) {
    const y = RUNNER.GROUND_Y - o.height;
    ctx.fillStyle = o.color;
    ctx.beginPath();
    ctx.roundRect(o.x, y, o.width, o.height, 12);
    ctx.fill();
    ctx.strokeStyle = "#ffffffcc";
    ctx.lineWidth = 2.5;
    if (o.glyph === "bug") {
        ctx.beginPath();
        ctx.moveTo(o.x + 10, y + 16);
        ctx.lineTo(o.x + o.width - 10, y + o.height - 16);
        ctx.moveTo(o.x + o.width - 10, y + 16);
        ctx.lineTo(o.x + 10, y + o.height - 16);
        ctx.stroke();
    }
    else if (o.glyph === "warn") {
        ctx.beginPath();
        ctx.moveTo(o.x + o.width / 2, y + 10);
        ctx.lineTo(o.x + o.width / 2, y + o.height - 20);
        ctx.stroke();
        ctx.beginPath();
        ctx.arc(o.x + o.width / 2, y + o.height - 10, 3, 0, Math.PI * 2);
        ctx.fillStyle = "#ffffffcc";
        ctx.fill();
    }
    else
        ctx.strokeRect(o.x + 10, y + 12, o.width - 20, o.height - 24);
}
function dibujar(ctx, s, sprites) {
    ctx.clearRect(0, 0, RUNNER.WIDTH, RUNNER.HEIGHT);
    ctx.strokeStyle = "#d6e1e9";
    ctx.lineWidth = 3;
    ctx.beginPath();
    ctx.moveTo(0, RUNNER.GROUND_Y + 1);
    ctx.lineTo(RUNNER.WIDTH, RUNNER.GROUND_Y + 1);
    ctx.stroke();
    for (const o of s.obstacles)
        obstacle(ctx, o);
    const sprite = !s.player.onGround ? sprites.jump : s.phase !== "running" ? sprites.idle : sprites.run[s.runFrame];
    ctx.drawImage(sprite, RUNNER.PLAYER_X, s.player.y, RUNNER.SPRITE, RUNNER.SPRITE);
}

export const CORREDOR = {
  ancho: RUNNER.WIDTH,
  alto: RUNNER.HEIGHT,
  ayuda: 'Presiona espacio o toca la pista para saltar los obstáculos.',
  etiquetaPuntos: 'Puntos',
  // La misma clave de siempre: los récords guardados se conservan.
  record: { clave: 'solh.games.v1.runner.best', limite: 10_000_000 },
  teclas: {},
  crear: createRunner,
  avanzar: estado => stepRunner(estado),
  accion: runnerAction,
  puntos: runnerScore,
  dibujar,
};
