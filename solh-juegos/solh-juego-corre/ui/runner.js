// LH Corre y Salta: reglas del juego sin DOM ni canvas (portado de simulador-lh; constantes por paso de 1/60 s).
import { STEP_MS } from "./juegos/loop.js";
export const RUNNER = { WIDTH: 1120, HEIGHT: 400, GROUND_Y: 300, GRAVITY: 1.8, JUMP_VELOCITY: -30, SPRITE: 112, HITBOX_INSET: 28, PLAYER_X: 48, RUN_FRAME_MS: 90 };
export const OBSTACLE_KINDS = [
    { width: 44, height: 60, color: "#ec4899", glyph: "bug" },
    { width: 52, height: 44, color: "#f59e0b", glyph: "warn" },
    { width: 40, height: 72, color: "#3289ff", glyph: "block" },
];
export function createRunner() {
    return { phase: "ready", player: { y: RUNNER.GROUND_Y - RUNNER.SPRITE, vy: 0, onGround: true }, obstacles: [], speed: 12, distance: 0, spawnTimer: 0, runFrame: 0, runFrameElapsed: 0 };
}
export function runnerScore(s) { return Math.floor(s.distance / 10); }
/** Espacio, flecha arriba o clic: empieza, salta o reinicia. Devuelve el estado (nuevo si se reinicia). */
export function runnerAction(s) {
    if (s.phase !== "running") {
        const fresh = createRunner();
        fresh.phase = "running";
        return fresh;
    }
    if (s.player.onGround) {
        s.player.vy = RUNNER.JUMP_VELOCITY;
        s.player.onGround = false;
    }
    return s;
}
export function collides(s, o) {
    const { PLAYER_X, HITBOX_INSET, SPRITE, GROUND_Y } = RUNNER;
    const px = PLAYER_X + HITBOX_INSET, py = s.player.y + HITBOX_INSET, pw = SPRITE - HITBOX_INSET * 2, ph = SPRITE - HITBOX_INSET * 2;
    const oy = GROUND_Y - o.height;
    return px < o.x + o.width && px + pw > o.x && py < oy + o.height && py + ph > oy;
}
/** Un paso de 1/60 s. `random` se inyecta para poder probarlo. */
export function stepRunner(s, random = Math.random) {
    if (s.phase !== "running")
        return;
    s.distance += s.speed;
    s.speed = Math.min(28, 12 + s.distance / 900);
    s.spawnTimer -= STEP_MS;
    if (s.spawnTimer <= 0) {
        const kind = OBSTACLE_KINDS[Math.floor(random() * OBSTACLE_KINDS.length)];
        s.obstacles.push({ x: RUNNER.WIDTH + 20, ...kind });
        s.spawnTimer = 900 + random() * 700 - s.speed * 12;
    }
    s.player.vy += RUNNER.GRAVITY;
    s.player.y += s.player.vy;
    if (s.player.y >= RUNNER.GROUND_Y - RUNNER.SPRITE) {
        s.player.y = RUNNER.GROUND_Y - RUNNER.SPRITE;
        s.player.vy = 0;
        s.player.onGround = true;
    }
    s.runFrameElapsed += STEP_MS;
    if (s.runFrameElapsed >= RUNNER.RUN_FRAME_MS) {
        s.runFrameElapsed = 0;
        s.runFrame = (s.runFrame + 1) % 4;
    }
    let vivientes = 0;
    for (const o of s.obstacles) {
        o.x -= s.speed;
        if (o.x + o.width > -20)
            s.obstacles[vivientes++] = o;
    }
    s.obstacles.length = vivientes;
    if (s.obstacles.some((o) => collides(s, o)))
        s.phase = "over";
}
