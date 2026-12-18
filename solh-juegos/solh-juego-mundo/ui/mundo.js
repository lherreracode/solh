// LH Mundo: la definición del juego que monta el motor común (juegos/montar.js). La lógica está en world.js; aquí, el dibujo y lo que el
// motor necesita saber (tamaño, ayuda, teclas, récord). Dibujo portado de simulador-lh: recibe el estado y no lo modifica.
import { GROUND_SEGMENTS, PLATFORMS, WORLD, createWorld, worldAction, stepWorld } from './world.js';

const fondos = new WeakMap();

function fondoDelMundo(ctx, alto) {
    let fondo = fondos.get(ctx);
    if (!fondo) {
        fondo = ctx.createLinearGradient(0, 0, 0, alto);
        fondo.addColorStop(0, "#bfe3f7");
        fondo.addColorStop(1, "#eaf6fb");
        fondos.set(ctx, fondo);
    }
    return fondo;
}

function dibujar(ctx, s, sprites, input) {
    const { WIDTH, HEIGHT, GROUND_Y, SPRITE, GOAL_X } = WORLD;
    ctx.fillStyle = fondoDelMundo(ctx, HEIGHT);
    ctx.fillRect(0, 0, WIDTH, HEIGHT);
    ctx.fillStyle = "#7cb86a";
    ctx.strokeStyle = "#4f8a43";
    ctx.lineWidth = 3;
    for (const seg of GROUND_SEGMENTS) {
        const x = seg.x1 - s.camera, w = seg.x2 - seg.x1;
        if (x + w < 0 || x > WIDTH)
            continue;
        ctx.fillRect(x, GROUND_Y, w, HEIGHT - GROUND_Y);
        ctx.beginPath();
        ctx.moveTo(x, GROUND_Y);
        ctx.lineTo(x + w, GROUND_Y);
        ctx.stroke();
    }
    ctx.fillStyle = "#c98a4b";
    ctx.strokeStyle = "#8f5c2c";
    ctx.lineWidth = 2;
    for (const p of PLATFORMS) {
        const x = p.x - s.camera;
        if (x + p.width < 0 || x > WIDTH)
            continue;
        ctx.beginPath();
        ctx.roundRect(x, p.y, p.width, p.height, 6);
        ctx.fill();
        ctx.stroke();
    }
    ctx.lineWidth = 2;
    for (const c of s.coins) {
        if (c.collected)
            continue;
        const x = c.x - s.camera;
        if (x < -20 || x > WIDTH + 20)
            continue;
        ctx.beginPath();
        ctx.fillStyle = "#ffd34d";
        ctx.strokeStyle = "#e0a518";
        ctx.arc(x, c.y, 11, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();
        ctx.beginPath();
        ctx.fillStyle = "#fff7da";
        ctx.arc(x - 3, c.y - 3, 3.5, 0, Math.PI * 2);
        ctx.fill();
    }
    const gx = GOAL_X - s.camera;
    if (gx > -60 && gx < WIDTH + 60) {
        ctx.strokeStyle = "#6b7280";
        ctx.lineWidth = 5;
        ctx.beginPath();
        ctx.moveTo(gx, GROUND_Y);
        ctx.lineTo(gx, GROUND_Y - 260);
        ctx.stroke();
        ctx.fillStyle = "#ec4899";
        ctx.beginPath();
        ctx.moveTo(gx, GROUND_Y - 260);
        ctx.lineTo(gx + 60, GROUND_Y - 236);
        ctx.lineTo(gx, GROUND_Y - 212);
        ctx.closePath();
        ctx.fill();
    }
    const moving = (input.left ? -1 : 0) + (input.right ? 1 : 0) !== 0;
    const sprite = !s.player.onGround ? (s.player.vy < 0 ? sprites.jump : sprites.fall)
        : s.player.crouching ? (moving ? sprites.crouchRun[s.runFrame] : sprites.crouchIdle) : moving ? sprites.run[s.runFrame] : sprites.idle;
    const x = s.player.x - s.camera;
    ctx.save();
    if (s.player.facing < 0) {
        ctx.translate(x + SPRITE, s.player.y);
        ctx.scale(-1, 1);
        ctx.drawImage(sprite, 0, 0, SPRITE, SPRITE);
    }
    else
        ctx.drawImage(sprite, x, s.player.y, SPRITE, SPRITE);
    ctx.restore();
}

export const MUNDO = {
  ancho: WORLD.WIDTH,
  alto: WORLD.HEIGHT,
  ayuda: '← → para moverte, ↓ para agacharte y espacio para saltar.',
  etiquetaPuntos: 'Monedas',
  ganado: '¡Llegaste a la meta!',
  // La misma clave de siempre: los récords guardados se conservan.
  record: { clave: 'solh.games.v1.world.bestCoins', limite: 1000 },
  teclas: { ArrowLeft: 'left', ArrowRight: 'right', ArrowDown: 'down' },
  crear: createWorld,
  avanzar: stepWorld,
  accion: worldAction,
  puntos: estado => estado.coinsCollected,
  dibujar,
};
