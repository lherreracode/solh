// LH Mundo: reglas del juego sin DOM ni canvas (portado de simulador-lh; constantes por paso de 1/60 s).
import { STEP_MS } from "./juegos/loop.js";
export const WORLD = { WIDTH: 1000, HEIGHT: 500, LEVEL_WIDTH: 4000, GROUND_Y: 420, GRAVITY: 1.7, JUMP_VELOCITY: -27, MOVE_SPEED: 6.2, RUN_FRAME_MS: 90, SPRITE: 96, HITBOX_INSET: 18, CROUCH_HEIGHT: 56, START_X: 40, GOAL_X: 3920 };
/** Dos pozos que hay que saltar; el resto del piso es sólido. */
export const GROUND_SEGMENTS = [{ x1: 0, x2: 620 }, { x1: 800, x2: 1700 }, { x1: 1880, x2: WORLD.LEVEL_WIDTH }];
export const PLATFORMS = [
    { x: 300, y: 330, width: 140, height: 22 }, { x: 960, y: 300, width: 160, height: 22 }, { x: 1320, y: 350, width: 140, height: 22 },
    { x: 2020, y: 310, width: 180, height: 22 }, { x: 2420, y: 250, width: 160, height: 22 }, { x: 2820, y: 330, width: 160, height: 22 },
    { x: 3320, y: 290, width: 200, height: 22 },
    // Túnel bajo: entre su base (350) y el piso (420) hay 70 px: no se pasa de pie (96) pero sí agachado (56).
    { x: 1180, y: 210, width: 120, height: 140 },
];
const SOLIDS = [...GROUND_SEGMENTS.map((g) => ({ x: g.x1, y: WORLD.GROUND_Y, width: g.x2 - g.x1, height: 2000 })), ...PLATFORMS];
export const COINS = [
    { x: 200, y: 260 }, { x: 370, y: 280 }, { x: 1000, y: 250 }, { x: 1030, y: 250 }, { x: 1360, y: 300 }, { x: 1390, y: 300 }, { x: 1950, y: 380 },
    { x: 2060, y: 260 }, { x: 2090, y: 260 }, { x: 2460, y: 200 }, { x: 2490, y: 200 }, { x: 2860, y: 280 }, { x: 2890, y: 280 },
    { x: 3360, y: 240 }, { x: 3390, y: 240 }, { x: 3420, y: 240 },
];
export function createWorld() {
    return { phase: "ready", player: { x: WORLD.START_X, y: WORLD.GROUND_Y - WORLD.SPRITE, vy: 0, onGround: true, facing: 1, crouching: false }, camera: 0, coins: COINS.map((c) => ({ ...c, collected: false })), coinsCollected: 0, runFrame: 0, runFrameElapsed: 0 };
}
/** Espacio, flecha arriba, W o clic: empieza, salta o reinicia. */
export function worldAction(s) {
    if (s.phase !== "running") {
        const fresh = createWorld();
        fresh.phase = "running";
        return fresh;
    }
    if (s.player.onGround) {
        s.player.vy = WORLD.JUMP_VELOCITY;
        s.player.onGround = false;
    }
    return s;
}
function sideCollision(s, vx, hitboxHeight) {
    if (vx === 0)
        return;
    const { SPRITE, HITBOX_INSET } = WORLD;
    const top = s.player.y + (SPRITE - hitboxHeight), feet = s.player.y + SPRITE;
    const x1 = s.player.x + HITBOX_INSET, x2 = s.player.x + SPRITE - HITBOX_INSET;
    for (const p of PLATFORMS) {
        if (x2 <= p.x || x1 >= p.x + p.width)
            continue;
        if (feet <= p.y || top >= p.y + p.height)
            continue;
        s.player.x = vx > 0 ? p.x - (SPRITE - HITBOX_INSET) : p.x + p.width - HITBOX_INSET;
    }
}
function headCollision(s, hitboxHeight) {
    if (s.player.vy >= 0)
        return;
    const { SPRITE, HITBOX_INSET } = WORLD;
    const top = s.player.y + (SPRITE - hitboxHeight);
    const x1 = s.player.x + HITBOX_INSET, x2 = s.player.x + SPRITE - HITBOX_INSET;
    const tolerance = Math.max(16, Math.abs(s.player.vy) + 4);
    for (const p of PLATFORMS) {
        if (x2 <= p.x || x1 >= p.x + p.width)
            continue;
        const bottom = p.y + p.height;
        if (top <= bottom && top >= bottom - tolerance) {
            s.player.y = bottom - (SPRITE - hitboxHeight);
            s.player.vy = 0;
        }
    }
}
/** Un paso de 1/60 s con las teclas mantenidas. */
export function stepWorld(s, input) {
    if (s.phase !== "running")
        return;
    const { SPRITE, HITBOX_INSET, CROUCH_HEIGHT, MOVE_SPEED, GRAVITY, LEVEL_WIDTH, WIDTH, HEIGHT, GOAL_X, RUN_FRAME_MS } = WORLD;
    // Agacharse solo en el piso: en el aire no achica la colisión.
    s.player.crouching = input.down && s.player.onGround;
    const hitboxHeight = s.player.crouching ? CROUCH_HEIGHT : SPRITE;
    const vx = ((input.left ? -1 : 0) + (input.right ? 1 : 0)) * MOVE_SPEED;
    if (vx !== 0)
        s.player.facing = vx > 0 ? 1 : -1;
    s.player.x = Math.max(0, Math.min(LEVEL_WIDTH - SPRITE, s.player.x + vx));
    sideCollision(s, vx, hitboxHeight);
    s.player.vy += GRAVITY;
    s.player.y += s.player.vy;
    s.player.onGround = false;
    for (const solid of SOLIDS) {
        const x1 = s.player.x + HITBOX_INSET, x2 = s.player.x + SPRITE - HITBOX_INSET;
        if (x2 <= solid.x || x1 >= solid.x + solid.width)
            continue;
        const feet = s.player.y + SPRITE;
        const tolerance = Math.max(16, Math.abs(s.player.vy) + 4);
        if (s.player.vy >= 0 && feet >= solid.y && feet <= solid.y + tolerance) {
            s.player.y = solid.y - SPRITE;
            s.player.vy = 0;
            s.player.onGround = true;
        }
    }
    headCollision(s, hitboxHeight);
    if (vx !== 0 && s.player.onGround) {
        s.runFrameElapsed += STEP_MS;
        if (s.runFrameElapsed >= RUN_FRAME_MS) {
            s.runFrameElapsed = 0;
            s.runFrame = (s.runFrame + 1) % 4;
        }
    }
    const centroX = s.player.x + SPRITE / 2;
    const centroY = s.player.y + SPRITE / 2;
    for (const coin of s.coins) {
        if (coin.collected)
            continue;
        const dx = centroX - coin.x, dy = centroY - coin.y;
        if (dx * dx + dy * dy < 48 * 48) {
            coin.collected = true;
            s.coinsCollected++;
        }
    }
    s.camera = Math.max(0, Math.min(LEVEL_WIDTH - WIDTH, s.player.x - WIDTH / 3));
    if (s.player.y > HEIGHT + 120)
        s.phase = "over";
    else if (s.player.x + SPRITE >= GOAL_X)
        s.phase = "won";
}
