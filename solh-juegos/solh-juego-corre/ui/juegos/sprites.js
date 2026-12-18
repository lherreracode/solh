// Sprites del personaje LH (copiados a solh). Se cargan una vez por sesión, al abrir un juego.
const idle = new URL("./sprites/lh-reposo.png", import.meta.url).href;
const run1 = new URL("./sprites/lh-carrera-1.png", import.meta.url).href;
const run2 = new URL("./sprites/lh-carrera-2.png", import.meta.url).href;
const run3 = new URL("./sprites/lh-carrera-3.png", import.meta.url).href;
const run4 = new URL("./sprites/lh-carrera-4.png", import.meta.url).href;
const jump = new URL("./sprites/lh-salto.png", import.meta.url).href;
const fall = new URL("./sprites/lh-caida.png", import.meta.url).href;
const crouchIdle = new URL("./sprites/lh-agachado-reposo.png", import.meta.url).href;
const crouch1 = new URL("./sprites/lh-agachado-1.png", import.meta.url).href;
const crouch2 = new URL("./sprites/lh-agachado-2.png", import.meta.url).href;
const crouch3 = new URL("./sprites/lh-agachado-3.png", import.meta.url).href;
const crouch4 = new URL("./sprites/lh-agachado-4.png", import.meta.url).href;
let cache = null;
function load(src) {
    return new Promise((resolve, reject) => { const img = new Image(); img.onload = () => resolve(img); img.onerror = () => reject(new Error(`No se pudo cargar ${src}`)); img.src = src; });
}
/** Todas las imágenes listas antes de empezar; si alguna falla, se puede reintentar. */
export function loadSprites() {
    cache ??= (async () => {
        const [i, r1, r2, r3, r4, j, f, ci, c1, c2, c3, c4] = await Promise.all([idle, run1, run2, run3, run4, jump, fall, crouchIdle, crouch1, crouch2, crouch3, crouch4].map(load));
        return { idle: i, run: [r1, r2, r3, r4], jump: j, fall: f, crouchIdle: ci, crouchRun: [c1, c2, c3, c4] };
    })();
    cache.catch(() => { cache = null; });
    return cache;
}
