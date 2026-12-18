// LH Piloto: motor central de efectos visuales (etapa 7). Explosiones, partículas, humo, fuego, chispas, fragmentos, agua, tierra, energía, ondas
// expansivas, luces y vibración de cámara. Es SOLO visual: no lee ni cambia la simulación, no choca con nada y usa su propio generador de números al
// azar (nunca Math.random ni el de la partida), así que el perfil gráfico no puede cambiar el resultado de una partida.
//
// Un solo motor para todo: cada efecto es una partícula del pool (procedural o sprite de la hoja de efectos) creada por un emisor del registro
// EMISORES; las explosiones son recetas que combinan emisores (y emisores diferidos para las compuestas). El pool tiene un tope por perfil; si se
// llena, un efecto nuevo reemplaza a uno de menor prioridad (o se descarta). Los proyectiles y las entidades de combate nunca pasan por acá.

/** Perfiles gráficos: tope de partículas, factor de cantidad, luces simultáneas y qué partes se dibujan. Ninguno cambia la simulación. */
export const PERFILES_GRAFICOS = {
  bajo: { max: 100, factor: 0.4, luces: 0, vibracion: false, ondas: false, secundarias: 0, humo: 0.5, sprites: true, ambiente: false },
  medio: { max: 250, factor: 0.7, luces: 4, vibracion: true, ondas: true, secundarias: 1, humo: 0.7, sprites: true, ambiente: false },
  alto: { max: 500, factor: 1, luces: 10, vibracion: true, ondas: true, secundarias: 2, humo: 1, sprites: true, ambiente: false },
  ultra: { max: 1000, factor: 1.5, luces: 24, vibracion: true, ondas: true, secundarias: 4, humo: 1.2, sprites: true, ambiente: true },
};
/** Compatibilidad con la etapa 1–6 (crearParticulas(perfil) con 'bajo' | 'medio' | 'alto'). */
export const PERFILES = Object.fromEntries(Object.entries(PERFILES_GRAFICOS).map(([k, v]) => [k, v.max]));

/** Tipos de partícula (cómo se mueve y se dibuja). SPRITE usa una animación de la hoja de efectos. */
export const T = { FUEGO: 0, HUMO: 1, CHISPA: 2, RESTO: 3, AGUA: 4, ANILLO: 5, DESTELLO: 6, ESPUMA: 7, SPRITE: 8, BURBUJA: 9, POLVO: 10, ELECTRICA: 11, MARCA: 12, ONDA: 13 };
/** Capas: suelo (bajo los aviones: espuma, marcas, polvo y fuego de superficie), humo y aire (sobre los aviones, bajo los proyectiles) y luz (aditiva). */
const CAPAS = ['suelo', 'humo', 'aire', 'luz'];

/**
 * Registro de emisores: plantillas de datos (el motor no tiene un sistema por efecto). Campos: tipo, cantidad, area (radio de salida), dir (rad) y
 * dispersion, vel [mín, máx], tam [mín, máx] (escala), vida [mín, máx] pasos, grav (gravedad visual), resistencia (0–1 por paso), vrot (giro),
 * alfa, colores (variación), mezcla ('source-over' | 'lighter'), capa, prioridad (0 decorativo … 3 importante), mundo (sigue al escenario), sprite,
 * forma (variante de fragmento), y para los continuos: frecuencia (pasos entre emisiones) y duracion.
 */
export const EMISORES = {
  // Humo
  humoBlanco: { tipo: T.HUMO, cantidad: 3, area: 3, dir: -Math.PI / 2, dispersion: 1.2, vel: [0.05, 0.3], tam: [1.8, 3], vida: [40, 70], resistencia: 0.04, colores: ['#c8c8c8', '#e2e2e2'], capa: 'humo', prioridad: 0, mundo: false },
  humoGris: { tipo: T.HUMO, cantidad: 3, area: 3, dir: -Math.PI / 2, dispersion: 1.4, vel: [0.05, 0.3], tam: [2, 3.5], vida: [45, 80], resistencia: 0.04, colores: ['#7d7a78', '#918e8c'], capa: 'humo', prioridad: 0 },
  humoNegro: { tipo: T.HUMO, cantidad: 4, area: 4, dir: -Math.PI / 2, dispersion: 1.4, vel: [0.08, 0.35], tam: [2.5, 4.5], vida: [55, 95], resistencia: 0.035, colores: ['#2e2a28', '#45403c'], capa: 'humo', prioridad: 0 },
  humoMotor: { tipo: T.HUMO, cantidad: 1, area: 1, dir: Math.PI / 2, dispersion: 0.4, vel: [0.3, 0.5], tam: [1.2, 2], vida: [25, 40], resistencia: 0.04, colores: ['#6e655c', '#857c74'], capa: 'humo', prioridad: 0 },
  humoCritico: { tipo: T.HUMO, cantidad: 2, area: 2, dir: Math.PI / 2, dispersion: 0.6, vel: [0.3, 0.6], tam: [1.6, 2.8], vida: [30, 50], resistencia: 0.04, colores: ['#2e2a28', '#5a5048'], capa: 'humo', prioridad: 1 },
  humoPosterior: { tipo: T.SPRITE, sprite: 'humoGris', cantidad: 1, area: 4, vel: [0, 0.1], dir: -Math.PI / 2, dispersion: 0.6, tam: [0.5, 0.7], alfa: 0.55, capa: 'humo', prioridad: 0, mundo: true },
  humoSuelo: { tipo: T.HUMO, cantidad: 2, area: 3, dir: -Math.PI / 2, dispersion: 0.8, vel: [0.05, 0.2], tam: [1.5, 2.5], vida: [50, 80], resistencia: 0.03, colores: ['#5a5048', '#6e655c'], capa: 'humo', prioridad: 0, mundo: true },
  // Fuego
  fuego: { tipo: T.FUEGO, cantidad: 3, area: 2, dir: -Math.PI / 2, dispersion: 0.8, vel: [0.1, 0.4], tam: [1.5, 2.5], vida: [10, 18], resistencia: 0.1, capa: 'aire', prioridad: 1 },
  fuegoLocal: { tipo: T.FUEGO, cantidad: 1, area: 1, dir: -Math.PI / 2, dispersion: 0.6, vel: [0.15, 0.35], tam: [1, 1.8], vida: [8, 14], resistencia: 0.1, capa: 'aire', prioridad: 1 },
  fuegoMotor: { tipo: T.FUEGO, cantidad: 1, area: 1, dir: Math.PI / 2, dispersion: 0.3, vel: [0.3, 0.5], tam: [1, 1.6], vida: [6, 10], resistencia: 0.1, capa: 'aire', prioridad: 1 },
  fuegoSuelo: { tipo: T.SPRITE, sprite: 'llama', cantidad: 1, area: 2, tam: [0.28, 0.4], ciclos: 2, capa: 'suelo', prioridad: 1, mundo: true },
  // Chispas y fragmentos (decorativos: no chocan)
  chispasAmarillas: { tipo: T.CHISPA, cantidad: 8, area: 1, dispersion: Math.PI * 2, vel: [1, 2.6], tam: [1, 1], vida: [8, 18], resistencia: 0.07, colores: ['#fffbe0', '#ffe14a'], capa: 'aire', prioridad: 1 },
  chispasNaranjas: { tipo: T.CHISPA, cantidad: 8, area: 1, dispersion: Math.PI * 2, vel: [0.8, 2.2], tam: [1, 1], vida: [10, 20], resistencia: 0.07, colores: ['#ffb030', '#ff7a1e'], capa: 'aire', prioridad: 1 },
  chispasElectricas: { tipo: T.ELECTRICA, cantidad: 3, area: 2, dispersion: Math.PI * 2, vel: [0.2, 0.6], tam: [3, 6], vida: [5, 9], colores: ['#bff6ff', '#5ad8ff'], mezcla: 'lighter', capa: 'aire', prioridad: 1 },
  fragmentosMetal: { tipo: T.RESTO, forma: 'panel', cantidad: 6, area: 2, dispersion: Math.PI * 2, vel: [0.6, 1.8], tam: [1, 2], vida: [30, 60], grav: 0.02, resistencia: 0.03, vrot: 0.3, colores: ['#2a2a30', '#5b5f66', '#8a8f98'], capa: 'aire', prioridad: 0 },
  tornillos: { tipo: T.RESTO, forma: 'tornillo', cantidad: 4, area: 2, dispersion: Math.PI * 2, vel: [0.8, 2], tam: [0.8, 1], vida: [25, 45], grav: 0.03, resistencia: 0.03, vrot: 0.5, colores: ['#c8ccd4', '#8a8f98'], capa: 'aire', prioridad: 0 },
  alas: { tipo: T.RESTO, forma: 'ala', cantidad: 2, area: 3, dispersion: Math.PI * 2, vel: [0.4, 1.1], tam: [2.5, 3.5], vida: [40, 70], grav: 0.015, resistencia: 0.02, vrot: 0.12, colores: ['#5b5f66', '#7a6a3a'], capa: 'aire', prioridad: 0 },
  restosVehiculo: { tipo: T.RESTO, forma: 'panel', cantidad: 5, area: 3, dispersion: Math.PI * 2, vel: [0.4, 1.4], tam: [1.2, 2.4], vida: [25, 45], grav: 0.04, resistencia: 0.06, vrot: 0.25, colores: ['#3a3a30', '#4f5a3a', '#2a2a30'], capa: 'suelo', prioridad: 0, mundo: true },
  restosSprite: { tipo: T.SPRITE, sprite: 'restos', cantidad: 1, area: 0, tam: [0.45, 0.6], capa: 'aire', prioridad: 0 },
  // Agua
  salpicaduraChica: { tipo: T.AGUA, cantidad: 6, area: 2, dispersion: Math.PI * 2, vel: [0.3, 1], tam: [1, 1.6], vida: [16, 28], grav: 0.03, resistencia: 0.06, capa: 'suelo', prioridad: 1, mundo: true },
  salpicaduraGrande: { tipo: T.AGUA, cantidad: 16, area: 4, dir: -Math.PI / 2, dispersion: 2.2, vel: [0.6, 2], tam: [1.2, 2.2], vida: [22, 40], grav: 0.05, resistencia: 0.04, capa: 'suelo', prioridad: 1, mundo: true },
  espuma: { tipo: T.ESPUMA, cantidad: 1, area: 0, tam: [5, 8], vida: [80, 110], capa: 'suelo', prioridad: 1, mundo: true },
  ondasAgua: { tipo: T.ONDA, cantidad: 2, area: 0, tam: [6, 12], vida: [40, 60], colores: ['#e8f6ff'], alfa: 0.5, capa: 'suelo', prioridad: 1, mundo: true },
  burbujas: { tipo: T.BURBUJA, cantidad: 6, area: 5, dir: -Math.PI / 2, dispersion: 0.6, vel: [0.05, 0.2], tam: [0.6, 1.4], vida: [30, 60], capa: 'suelo', prioridad: 0, mundo: true },
  // Tierra
  polvo: { tipo: T.POLVO, cantidad: 6, area: 3, dispersion: Math.PI * 2, vel: [0.2, 0.7], tam: [1.5, 3], vida: [30, 50], resistencia: 0.06, colores: ['#8a7a5a', '#a08e68'], capa: 'suelo', prioridad: 0, mundo: true },
  arena: { tipo: T.POLVO, cantidad: 8, area: 3, dispersion: Math.PI * 2, vel: [0.3, 1], tam: [1, 2.2], vida: [25, 45], resistencia: 0.06, colores: ['#e0c27a', '#c9a55c'], capa: 'suelo', prioridad: 0, mundo: true },
  piedras: { tipo: T.RESTO, forma: 'piedra', cantidad: 5, area: 2, dispersion: Math.PI * 2, vel: [0.5, 1.4], tam: [0.8, 1.6], vida: [20, 35], grav: 0.05, resistencia: 0.05, vrot: 0.2, colores: ['#5a5048', '#3a342e'], capa: 'suelo', prioridad: 0, mundo: true },
  tierraSprite: { tipo: T.SPRITE, sprite: 'tierra', cantidad: 1, area: 0, tam: [0.4, 0.55], capa: 'suelo', prioridad: 1, mundo: true },
  marca: { tipo: T.MARCA, cantidad: 1, area: 0, tam: [4, 6], vida: [240, 300], capa: 'suelo', prioridad: 0, mundo: true },
  // Energía
  destelloPlasma: { tipo: T.SPRITE, sprite: 'plasmaAzul', cantidad: 1, area: 0, tam: [0.35, 0.45], mezcla: 'lighter', capa: 'aire', prioridad: 1 },
  destelloVioleta: { tipo: T.SPRITE, sprite: 'plasmaVioleta', cantidad: 1, area: 0, tam: [0.35, 0.45], mezcla: 'lighter', capa: 'aire', prioridad: 1 },
  chispasEnergia: { tipo: T.CHISPA, cantidad: 6, area: 1, dispersion: Math.PI * 2, vel: [0.8, 2], tam: [1, 1], vida: [8, 14], resistencia: 0.08, colores: ['#f0fcff', '#5ad8ff'], mezcla: 'lighter', capa: 'aire', prioridad: 1 },
  anillo: { tipo: T.ONDA, cantidad: 1, area: 0, tam: [10, 14], vida: [16, 20], colores: ['#fff0b0'], alfa: 0.7, capa: 'aire', prioridad: 1 },
  ondaExpansiva: { tipo: T.SPRITE, sprite: 'ondaNaranja', cantidad: 1, area: 0, tam: [0.6, 0.6], alfa: 0.8, capa: 'aire', prioridad: 2 },
  ondaAzul: { tipo: T.SPRITE, sprite: 'ondaAzul', cantidad: 1, area: 0, tam: [0.6, 0.6], alfa: 0.8, mezcla: 'lighter', capa: 'aire', prioridad: 2 },
  estrellas: { tipo: T.SPRITE, sprite: 'estrellas', cantidad: 1, area: 0, tam: [0.5, 0.6], mezcla: 'lighter', capa: 'aire', prioridad: 1 },
  brillos: { tipo: T.SPRITE, sprite: 'brillos', cantidad: 1, area: 3, tam: [0.35, 0.5], mezcla: 'lighter', capa: 'aire', prioridad: 0 },
  // Premios (etapa 8): partículas doradas, chispas del color del premio y estela (decorativas).
  doradas: { tipo: T.CHISPA, cantidad: 10, area: 2, dispersion: Math.PI * 2, vel: [0.4, 1.4], tam: [1, 1], vida: [16, 30], grav: 0.01, resistencia: 0.06, colores: ['#fff6c0', '#ffc93a', '#ffe14a'], mezcla: 'lighter', capa: 'aire', prioridad: 1 },
  chispasPremio: { tipo: T.CHISPA, cantidad: 6, area: 2, dispersion: Math.PI * 2, vel: [0.6, 1.6], tam: [1, 1], vida: [10, 18], resistencia: 0.08, colores: ['#ffffff'], mezcla: 'lighter', capa: 'aire', prioridad: 0 },
  estelaPremio: { tipo: T.CHISPA, cantidad: 1, area: 1, dispersion: 0.3, dir: Math.PI / 2, vel: [0.05, 0.2], tam: [1, 1], vida: [8, 14], colores: ['#ffffff'], mezcla: 'lighter', capa: 'aire', prioridad: 0 },
};
/** Ruido rápido y repetible, propio de cada motor (independiente de la simulación). */
function crearAzar(semilla = 1) {
  let s = semilla | 0 || 1;
  return () => { s = (s * 1103515245 + 12345) & 0x7fffffff; return s / 0x7fffffff; };
}
/** Círculo en píxeles de bordes nítidos (humo y fuego redondos sin suavizado). */
function bola(ctx, cx, cy, r, color) {
  ctx.fillStyle = color;
  for (let dy = -r; dy <= r; dy++) { const w = Math.floor(Math.sqrt(r * r - dy * dy)); ctx.fillRect(cx - w, cy + dy, w * 2 + 1, 1); }
}
const FUEGO = ['#fff6c8', '#ffd84a', '#ff9a2a', '#e5483b', '#7a2a1a'];

/**
 * Motor de efectos. Opciones:
 * - perfil: 'bajo' | 'medio' | 'alto' | 'ultra'.   - max: tope de partículas (por omisión, el del perfil; las pruebas de estrés lo cambian).
 * - hoja: hoja de efectos (sprites.js) o null (todo procedural).   - crearLienzo(w, h): para las luces (en el navegador); sin él, sin luces.
 * - vibracion: true/false (la vibración de cámara se puede apagar).   - reducidos: efectos reducidos (sin vibración ni destellos fuertes).
 * - semilla: semilla del azar visual.
 */
export function crearEfectos(perfil = 'medio', { max = null, hoja = null, crearLienzo = null, vibracion = true, reducidos = false, semilla = 1 } = {}) {
  const PF = PERFILES_GRAFICOS[perfil] ?? PERFILES_GRAFICOS.medio;
  const MAX = max ?? PF.max;
  const rnd = crearAzar(semilla);
  const entre = ([a, b]) => a + rnd() * (b - a);
  // Pool de tamaño fijo con lista de libres: crear una partícula no reserva memoria.
  const pool = Array.from({ length: MAX }, (_, i) => ({ i, viva: false, tipo: 0, x: 0, y: 0, px: 0, py: 0, vx: 0, vy: 0, ax: 0, ay: 0, rot: 0, vrot: 0, tam: 1, tam0: 1, tam1: 1, alfa: 1, alfa0: 1, alfa1: 0, color: null, vida: 1, edad: 0, sprite: null, cuadros: 0, ppc: 1, ciclos: 1, cuadro: 0, mezcla: 'source-over', capa: 'aire', prioridad: 0, semilla: 0, alFinal: null, resistencia: 0, grav: 0, mundo: false, forma: null, nombre: '' }));
  const libres = pool.map((_, i) => MAX - 1 - i);
  let vivas = 0, descartadas = 0, reemplazadas = 0;
  /** Emisores continuos y explosiones diferidas (compuestas). */
  const continuos = [], diferidos = [];
  const luces = [];
  let sacudida = 0, sx = 0, sy = 0;
  /** Ajustes en vivo (el laboratorio los cambia): escala, duración y cantidad; `bloqueado`: no nacen efectos (pausa o cuadro sin paso nuevo). */
  const config = { vibracion, reducidos, escala: 1, duracion: 1, cantidad: 1, mezcla: null, bloqueado: false };
  const A = hoja?.def?.animaciones ?? {};
  // Todos los cuadros de la hoja se preparan ahora (no se crean lienzos durante una explosión).
  if (hoja) for (const [n, a] of Object.entries(A)) for (let k = 0; k < a.cuadros; k++) hoja.lienzo(n, k);
  // Luces: brillos radiales pregenerados por color (composición aditiva).
  const LUZ = {};
  // Etapa 15: 'verde' y 'roja' acompañan a las habilidades de Viper y Phoenix/Omega; el resto de la paleta no cambia.
  if (crearLienzo) for (const [n, c] of Object.entries({ fuego: '255,170,60', blanca: '255,250,230', azul: '90,200,255', violeta: '190,120,255', dorada: '255,210,80', verde: '90,240,150', roja: '255,90,80' })) {
    const R = 64, cv = crearLienzo(R * 2, R * 2), g = cv.getContext('2d'), gr = g.createRadialGradient(R, R, 0, R, R, R);
    gr.addColorStop(0, `rgba(${c},0.9)`); gr.addColorStop(0.35, `rgba(${c},0.35)`); gr.addColorStop(1, `rgba(${c},0)`);
    g.fillStyle = gr; g.fillRect(0, 0, R * 2, R * 2); LUZ[n] = cv;
  }

  // Discos (humo, fuego, polvo, marcas) pregenerados por color y radio: dibujar uno es copiar un lienzo, no decenas de rectángulos.
  const DISCOS = new Map(), RMAX = 28;
  if (crearLienzo) {
    const colores = new Set([...FUEGO, '#fffbe8', '#5a5048', '#7d7a78', '#a09a94', '#8a7a5a', '#1a1410']);
    for (const D of Object.values(EMISORES)) for (const c of D.colores ?? []) colores.add(c);
    for (const c of colores) {
      const fila = [null];
      for (let r = 1; r <= RMAX; r++) { const cv = crearLienzo(r * 2 + 1, r * 2 + 1); bola(cv.getContext('2d'), r, r, r, c); fila.push(cv); }
      DISCOS.set(c, fila);
    }
  }
  function disco(ctx, x, y, r, color) {
    const f = DISCOS.get(color);
    if (f && r >= 1 && r <= RMAX) ctx.drawImage(f[r], x - r, y - r); else if (r >= 0) bola(ctx, x, y, r, color);
  }

  /** Una partícula del pool. Si está lleno, reemplaza a la de menor prioridad (la más vieja) si es menos importante; si no, se descarta. */
  function tomar(prioridad) {
    if (libres.length) { vivas++; return pool[libres.pop()]; }
    let v = null;
    for (const p of pool) if (p.prioridad < prioridad && (!v || p.prioridad < v.prioridad || p.edad / p.vida > v.edad / v.vida)) v = p;
    if (!v) { descartadas++; return null; }
    reemplazadas++;
    return v;
  }
  function soltar(p) { p.viva = false; vivas--; libres.push(p.i); }

  /** Crea una partícula con los campos de la plantilla `D` (y los de `o`, que pisan). Devuelve la partícula o null si no hubo lugar. */
  function particula(D, x, y, o = {}) {
    // Un sprite que no está en la hoja (o sin hoja) no se crea: quien lo pidió usa su alternativa procedural.
    if (config.bloqueado || ((o.sprite ?? D.sprite) && !A[o.sprite ?? D.sprite])) return null;
    const pr = o.prioridad ?? D.prioridad ?? 0, p = tomar(pr);
    if (!p) return null;
    const a = (o.dir ?? D.dir ?? 0) + (rnd() - 0.5) * (o.dispersion ?? D.dispersion ?? 0), v = entre(o.vel ?? D.vel ?? [0, 0]), r = rnd() * (o.area ?? D.area ?? 0), ar = rnd() * Math.PI * 2;
    const sprite = o.sprite ?? D.sprite ?? null, an = sprite ? A[sprite] : null;
    p.viva = true; p.nombre = o.nombre ?? ''; p.tipo = D.tipo; p.sprite = an ? sprite : null;
    p.x = p.px = x + Math.cos(ar) * r; p.y = p.py = y + Math.sin(ar) * r; p.vx = Math.cos(a) * v; p.vy = Math.sin(a) * v; p.ax = 0; p.ay = D.grav ?? 0;
    p.rot = rnd() * 6; p.vrot = (rnd() - 0.5) * 2 * (D.vrot ?? 0);
    const t = entre(o.tam ?? D.tam ?? [1, 1]) * (o.escala ?? 1) * config.escala;
    p.tam = p.tam0 = t; p.tam1 = t * (o.crece ?? D.crece ?? 1);
    p.alfa = p.alfa0 = o.alfa ?? D.alfa ?? 1; p.alfa1 = o.alfaFinal ?? 0;
    const cs = o.colores ?? D.colores; p.color = cs ? cs[Math.floor(rnd() * cs.length)] : null;
    p.cuadros = an ? an.cuadros : 0; p.ppc = an ? Math.max(1, Math.round((an.pasosPorCuadro ?? 4) * (o.lento ?? 1) * config.duracion)) : 1; p.ciclos = o.ciclos ?? D.ciclos ?? 1;
    p.vida = an ? p.cuadros * p.ppc * p.ciclos : Math.max(1, Math.round(entre(o.vida ?? D.vida ?? [20, 30]) * config.duracion));
    p.edad = 0; p.cuadro = 0; p.mezcla = config.mezcla ?? o.mezcla ?? D.mezcla ?? 'source-over'; p.capa = o.capa ?? D.capa ?? 'aire'; p.prioridad = pr;
    p.semilla = Math.floor(rnd() * 1e6); p.alFinal = o.alFinal ?? null; p.resistencia = D.resistencia ?? 0; p.grav = D.grav ?? 0; p.mundo = o.mundo ?? D.mundo ?? false; p.forma = D.forma ?? null;
    return p;
  }
  /** Emisión instantánea del emisor `nombre` en (x, y): `cantidad` × factor del perfil (al menos 1). */
  function emitir(nombre, x, y, o = {}) {
    const D = EMISORES[nombre];
    if (!D) return 0;
    const n = Math.max(1, Math.round((o.cantidad ?? D.cantidad) * PF.factor * config.cantidad));
    let k = 0;
    for (let i = 0; i < n; i++) if (particula(D, x, y, o)) k++;
    return k;
  }
  /** Emisor continuo: emite `cantidad` cada `frecuencia` pasos durante `duracion` pasos (fuego y humo sobre algo que arde). */
  function emisor(nombre, x, y, { frecuencia = 4, duracion = 60, cantidad = 1, mundo = true, ...o } = {}) {
    if (config.bloqueado || continuos.length > 64) return;
    continuos.push({ nombre, x, y, frecuencia, duracion, cantidad, mundo, o, t: 0 });
  }
  /** Luz temporal (aditiva) en (x, y): radio en px lógicos, color, vida. Se limita por perfil; con efectos reducidos, más tenue. */
  function luz(x, y, radio = 20, color = 'fuego', vida = 12, intensidad = 1) {
    if (config.bloqueado || !PF.luces || !LUZ[color]) return;
    if (luces.length >= PF.luces) { let k = 0; for (let i = 1; i < luces.length; i++) if (luces[i].intensidad * (1 - luces[i].edad / luces[i].vida) < luces[k].intensidad * (1 - luces[k].edad / luces[k].vida)) k = i; luces.splice(k, 1); }
    luces.push({ x, y, radio, color, vida, edad: 0, intensidad: config.reducidos ? Math.min(0.35, intensidad * 0.4) : intensidad });
  }
  /** Vibración de cámara (solo el dibujo): intensidad en px lógicos. Apagada en el perfil bajo, con la opción desactivada o con efectos reducidos. */
  function sacudir(intensidad) {
    if (!PF.vibracion || !config.vibracion || config.reducidos) return;
    sacudida = Math.max(sacudida, intensidad);
  }
  function diferir(t, fn) { diferidos.push({ t, fn }); }

  // ---------------------------------------------------------------- recetas de explosiones

  const sobreAgua = o => o.terreno === 'agua', sobreTierra = o => o.terreno === 'tierra' || o.terreno === 'arena';
  /** Efectos de suelo de una explosión baja (sobre agua o tierra), coherentes con el terreno. */
  function suelo(x, y, o, fuerza) {
    if (sobreAgua(o)) {
      particula({ tipo: T.SPRITE, sprite: 'salpicaduraAgua', prioridad: 1, capa: 'suelo', mundo: true }, x, y, { escala: fuerza });
      emitir(fuerza > 1 ? 'salpicaduraGrande' : 'salpicaduraChica', x, y);
      emitir('espuma', x, y, { escala: fuerza });
      if (PF.ondas) emitir('ondasAgua', x, y);
    } else if (sobreTierra(o)) {
      if (o.terreno === 'arena') {
        particula({ tipo: T.SPRITE, sprite: 'nubeArena', prioridad: 1, capa: 'suelo', mundo: true }, x, y, { escala: fuerza });
      }
      emitir(o.terreno === 'arena' ? 'arena' : 'polvo', x, y);
      if (fuerza > 1) {
        emitir('piedras', x, y);
        emitir('marca', x, y, { escala: fuerza * 0.7 });
      }
    }
  }
  const RECETAS = {
    /** Chica: destello, núcleo blanco y amarillo, expansión naranja, fragmentos chicos, humo residual (≈ 0,37 s). */
    chica(x, y, o) {
      emitir('anillo', x, y, { escala: 0.6, cantidad: 1 });
      if (!particula({ tipo: T.SPRITE, sprite: 'chica', prioridad: 2 }, x, y, { tam: [0.75, 0.85], escala: o.escala })) fallback(x, y, 1, o);
      emitir('chispasAmarillas', x, y, { cantidad: 5 });
      emitir('fragmentosMetal', x, y, { cantidad: 3 });
      if (PF.humo >= 0.7) diferir(12, () => emitir('humoGris', x, y, { cantidad: 2, tam: [1.2, 2] }));
      luz(x, y, 18, 'fuego', 10, 0.7);
      suelo(x, y, o, 0.6);
    },
    /** Mediana: destello, bola de fuego, fragmentos metálicos, chispas, humo gris y onda discreta (≈ 0,6 s). */
    mediana(x, y, o) {
      if (!particula({ tipo: T.SPRITE, sprite: 'mediana', prioridad: 2 }, x, y, { tam: [0.8, 0.9], escala: o.escala })) fallback(x, y, 2, o);
      emitir('chispasNaranjas', x, y, { cantidad: 8 });
      emitir('fragmentosMetal', x, y, { cantidad: 5 });
      emitir('tornillos', x, y, { cantidad: 3 });
      if (PF.ondas) emitir('anillo', x, y, { escala: 1.2 });
      diferir(14, () => emitir('humoGris', x, y, { cantidad: 4 }));
      luz(x, y, 28, 'fuego', 16, 0.85);
      sacudir(1);
      suelo(x, y, o, 1);
      if (sobreTierra(o) && o.vehiculo) emisor('fuegoLocal', x, y, { frecuencia: 5, duracion: 90 });
    },
    /** Grande (compuesta): destello, explosión central, secundarias, fragmentos, fuego, humo negro, onda expansiva y restos (≈ 1–1,5 s). */
    grande(x, y, o) {
      particula({ tipo: T.DESTELLO, prioridad: 3 }, x, y, { tam: [7, 8], vida: [5, 6], escala: o.escala });
      if (!particula({ tipo: T.SPRITE, sprite: o.sprite ?? 'grande', prioridad: 3 }, x, y, { tam: [0.85, 0.95], escala: o.escala })) fallback(x, y, 3, o);
      emitir('chispasNaranjas', x, y, { cantidad: 12 });
      emitir('fragmentosMetal', x, y, { cantidad: 9 });
      emitir('alas', x, y);
      if (PF.ondas) emitir('ondaExpansiva', x, y, { escala: o.escala ?? 1 });
      const n = PF.secundarias + (o.extra ?? 0), R = 8 * (o.escala ?? 1);
      for (let i = 0; i < n; i++) {
        const dx = (rnd() - 0.5) * 2 * R, dy = (rnd() - 0.5) * 2 * R;
        diferir(6 + i * 7 + Math.floor(rnd() * 5), () => { particula({ tipo: T.SPRITE, sprite: 'chica', prioridad: 2 }, x + dx, y + dy, { tam: [0.6, 0.75] }); emitir('fuego', x + dx, y + dy, { cantidad: 2 }); luz(x + dx, y + dy, 16, 'fuego', 8, 0.6); });
      }
      diferir(20, () => { emitir('humoNegro', x, y, { cantidad: 5 }); emitir('fuego', x, y, { cantidad: 3 }); });
      if (PF.humo >= 1) diferir(34, () => emitir('humoNegro', x, y, { cantidad: 3 }));
      luz(x, y, 44, 'fuego', 26, 1);
      sacudir(2);
      suelo(x, y, o, 2);
      if (sobreTierra(o)) emisor('fuegoSuelo', x, y, { frecuencia: 20, duracion: 100 });
    },
    /** Bombardero: la grande con la animación propia de la lámina y una secundaria más. */
    bombardero(x, y, o) { RECETAS.grande(x, y, { ...o, sprite: 'bombardero', extra: 1, escala: (o.escala ?? 1) * 1.1 }); },
    /** Submarina: columna de agua, burbujas, ondas y espuma (sin bola de fuego). */
    submarina(x, y, o) {
      particula({ tipo: T.SPRITE, sprite: 'explosionSubmarina', prioridad: 2 }, x, y);
      emitir('salpicaduraGrande', x, y, { cantidad: 22 });
      emitir('burbujas', x, y, { cantidad: 10 });
      particula({ tipo: T.SPRITE, sprite: 'burbujas', prioridad: 1 }, x, y, { tam: [0.75, 0.9] });
      emitir('espuma', x, y, { escala: 1.6 });
      emitir('ondasAgua', x, y, { cantidad: 3 });
      if (PF.ondas) emitir('ondaAzul', x, y, { escala: 0.8, mezcla: 'source-over', alfa: 0.6 });
      diferir(10, () => emitir('burbujas', x, y, { cantidad: 8 }));
      diferir(24, () => emitir('salpicaduraChica', x, y, { cantidad: 8 }));
      luz(x, y, 22, 'azul', 14, 0.5);
      sacudir(1.4);
    },
    /** Especial (energía): explosión azul o violeta de la lámina, chispas de energía y anillo. */
    especial(x, y, o) {
      particula({ tipo: T.SPRITE, sprite: o.violeta ? 'especialVioleta' : 'especialAzul', prioridad: 2 }, x, y, { tam: [0.55, 0.65], escala: o.escala, mezcla: 'lighter' });
      emitir('chispasEnergia', x, y);
      if (PF.ondas) emitir(o.violeta ? 'ondaAzul' : 'ondaAzul', x, y, { escala: 0.7 });
      luz(x, y, 26, o.violeta ? 'violeta' : 'azul', 14, 0.8);
      sacudir(0.8);
    },
    /** Destrucción de un jefe (cinemática), al final de su secuencia: explosión central enorme, dos ondas, fragmentos y humo residual. */
    jefeFinal(x, y, o) {
      particula({ tipo: T.DESTELLO, prioridad: 3 }, x, y, { tam: [12, 14], vida: [6, 8] });
      RECETAS.grande(x, y, { ...o, sprite: A.explosionJefe ? 'explosionJefe' : 'grande', escala: A.explosionJefe ? 1.65 : 2, extra: 3 });
      particula({ tipo: T.SPRITE, sprite: 'bombardero', prioridad: 3 }, x, y, { tam: [1.5, 1.6] });
      emitir('ondaExpansiva', x, y, { escala: 2.2 });
      diferir(8, () => emitir('ondaExpansiva', x, y, { escala: 3 }));
      emitir('fragmentosMetal', x, y, { cantidad: 16, vel: [1, 2.6] });
      emitir('alas', x, y, { cantidad: 4 });
      for (let k = 0; k < 4; k++) diferir(24 + k * 10, () => emitir('humoNegro', x + (rnd() - 0.5) * 20, y + (rnd() - 0.5) * 12, { cantidad: 3, vida: [40, 60] }));
      luz(x, y, 90, 'blanca', 30, 1);
      sacudir(3.5);
    },
  };
  /** Sin la hoja de efectos: la explosión procedural de las etapas anteriores. */
  function fallback(x, y, tam, o) {
    particula({ tipo: T.DESTELLO, prioridad: 2 }, x, y, { tam: [4 + tam * 3, 4 + tam * 3], vida: [5, 5] });
    particula({ tipo: T.ANILLO, prioridad: 1 }, x, y, { tam: [3 + tam * 5, 3 + tam * 5], vida: [14 + tam * 4, 14 + tam * 4] });
    for (let i = 0; i < 4 + tam * 4; i++) particula(EMISORES.fuego, x, y, { dispersion: Math.PI * 2, vel: [0.2, 0.4 + tam * 0.25], tam: [2, 2 + 1.5 + tam], vida: [14 + tam * 3, 24 + tam * 3] });
    for (let i = 0; i < 3 + tam * 3; i++) particula(EMISORES.humoGris, x, y, { dispersion: Math.PI * 2, vida: [40 + tam * 10, 80 + tam * 10] });
  }
  /** Explosión de la clase `clase` ('chica', 'mediana', 'grande', 'bombardero', 'submarina', 'especial', 'jefeFinal'). `o.terreno`: agua, tierra, arena. */
  function explotar(clase, x, y, o = {}) { (RECETAS[clase] ?? RECETAS.chica)(x, y, o); }

  // ---------------------------------------------------------------- API de las etapas anteriores (la usan dibujo.js, dibujoSuperficie.js y dibujoProyectiles.js)

  /** `tam`: 1 chica, 2 mediana, 3 grande, 4 jefe. */
  function explosion(x, y, { tam = 1, agua = false, tierra = false } = {}) {
    explotar(tam >= 3 ? 'grande' : tam === 2 ? 'mediana' : 'chica', x, y, { terreno: agua ? 'agua' : tierra ? 'tierra' : null });
  }
  function fragmentos(x, y, cantidad = 10) { emitir('fragmentosMetal', x, y, { cantidad: cantidad * 0.6 }); emitir('chispasAmarillas', x, y, { cantidad: cantidad * 0.6 }); }
  function humo(x, y, cantidad = 1) { emitir('humoMotor', x, y, { cantidad }); if (rnd() < 0.3) emitir('fuegoMotor', x, y); }
  function fuego(x, y, cantidad = 1, mundo = false) { emitir('fuegoLocal', x, y, { cantidad, mundo }); }
  const COLOR_IMPACTO = { metalico: ['#fffbe0', '#ffb030'], energetico: ['#f0fcff', '#5ad8ff'], pesado: ['#fff6c8', '#ff8a1e'], misil: ['#fff6c8', '#ff9a2a'], laser: ['#f0fff0', '#6dff7a'] };
  /** Impacto de un proyectil (etapa 6): ahora con sprites de la lámina según el arma, y detalles según el blanco. */
  function impacto(x, y, tipo = 'metalico', blanco = 'aeronave') {
    const cs = COLOR_IMPACTO[tipo] ?? COLOR_IMPACTO.metalico;
    if (tipo === 'energetico') particula({ tipo: T.SPRITE, sprite: A.descargaElectrica ? 'descargaElectrica' : 'impactoEnergia', prioridad: 1 }, x, y, { tam: [0.35, 0.4], mezcla: 'lighter' });
    else if (tipo === 'laser') { emitir('chispasElectricas', x, y, { cantidad: 2, colores: ['#f0fff0', '#6dff7a'] }); particula({ tipo: T.SPRITE, sprite: 'destellos', prioridad: 0 }, x, y, { tam: [0.3, 0.35], mezcla: 'lighter' }); }
    else if (tipo === 'pesado' || tipo === 'misil') { particula({ tipo: T.SPRITE, sprite: 'impactoChico', prioridad: 1 }, x, y, { tam: [0.45, 0.55] }); luz(x, y, 14, 'fuego', 8, 0.6); }
    else particula({ tipo: T.SPRITE, sprite: 'impactoMetal', prioridad: 1 }, x, y, { tam: [0.28, 0.34] });
    emitir('chispasAmarillas', x, y, { cantidad: tipo === 'pesado' || tipo === 'misil' ? 5 : 2, colores: cs, dir: -Math.PI / 2, dispersion: 2.4 });
    if (blanco === 'embarcacion') emitir('salpicaduraChica', x, y, { cantidad: 3 });
    else if (blanco === 'vehiculo' || blanco === 'estructura') { emitir('polvo', x, y, { cantidad: 2 }); if (blanco === 'estructura') emitir('piedras', x, y, { cantidad: 1 }); }
  }
  function estela(x, y, clase = 'humo') {
    if (clase === 'humo') emitir('humoMotor', x, y, { cantidad: 1, dir: Math.PI / 2, vel: [0, 0.1], tam: [1, 1.6], vida: [18, 28] });
    else emitir('chispasNaranjas', x, y, { cantidad: 1, dir: Math.PI / 2, dispersion: 0.6, vel: [0.6, 1.1] });
  }

  // ---------------------------------------------------------------- avance (solo con pasos de simulación: en pausa todo queda quieto)

  /** Avanza `pasos` pasos. `deriva`: lo que bajó el escenario (los efectos de suelo y los que siguen al mundo bajan con él). */
  function avanzar(pasos, deriva = 0) {
    const bloq = config.bloqueado;
    config.bloqueado = false; // los emisores continuos y las explosiones diferidas siguen su propio reloj (pasos de simulación)
    for (let k = 0; k < pasos; k++) {
      for (let i = diferidos.length - 1; i >= 0; i--) if (--diferidos[i].t <= 0) { const d = diferidos[i]; diferidos.splice(i, 1); d.fn(); }
      for (let i = continuos.length - 1; i >= 0; i--) {
        const c = continuos[i];
        if (c.mundo) c.y += deriva;
        if (c.t++ % c.frecuencia === 0) emitir(c.nombre, c.x, c.y, { cantidad: c.cantidad, ...c.o });
        if (c.t >= c.duracion || c.y > 340) continuos.splice(i, 1);
      }
      for (const p of pool) {
        if (!p.viva) continue;
        if (++p.edad >= p.vida) { soltar(p); continue; }
        p.px = p.x; p.py = p.y;
        if (p.resistencia) { p.vx *= 1 - p.resistencia; p.vy *= 1 - p.resistencia; }
        p.vx += p.ax; p.vy += p.ay;
        p.x += p.vx; p.y += p.vy;
        if (p.tipo === T.HUMO) p.vy -= 0.004;
        if (p.mundo || p.tipo === T.HUMO && p.capa === 'humo' && p.y > 0) p.y += p.mundo ? deriva : deriva * 0.5;
        p.rot += p.vrot;
        const f = p.edad / p.vida;
        p.tam = p.tam0 + (p.tam1 - p.tam0) * f;
        if (p.sprite) p.cuadro = Math.min(p.cuadros - 1, Math.floor(p.edad / p.ppc) % p.cuadros);
        // Fuera de la pantalla (con margen): se quita (nada se acumula donde no se ve).
        if (p.y > 350 || p.y < -60 || p.x < -60 || p.x > 300) soltar(p);
      }
      for (let i = luces.length - 1; i >= 0; i--) { const l = luces[i]; l.y += deriva * 0.5; if (++l.edad >= l.vida) luces.splice(i, 1); }
      sacudida *= 0.82;
      if (sacudida < 0.15) sacudida = 0;
      sx = sacudida ? Math.round((rnd() - 0.5) * 2 * sacudida) : 0; sy = sacudida ? Math.round((rnd() - 0.5) * 2 * sacudida) : 0;
    }
    config.bloqueado = bloq;
  }

  // ---------------------------------------------------------------- dibujo

  /** Dibuja una capa (`suelo`, `humo`, `aire` o `luz`) en píxeles del lienzo (`E`: escala lógica). Deja el contexto como estaba. */
  function dibujar(ctx, E, capa = 'aire') {
    if (capa === 'aire') dibujarCapa(ctx, E, 'humo');
    if (capa === 'aire' && PF.luces) dibujarCapa(ctx, E, 'luz');
    dibujarCapa(ctx, E, capa);
    ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'source-over';
  }
  function dibujarCapa(ctx, E, capa) {
    if (capa === 'luz') {
      ctx.globalCompositeOperation = 'lighter';
      for (const l of luces) {
        const c = LUZ[l.color], k = 1 - l.edad / l.vida, r = l.radio * E * (0.7 + 0.3 * k);
        ctx.globalAlpha = Math.max(0, Math.min(1, l.intensidad * k * 0.8));
        ctx.drawImage(c, Math.round(l.x * E - r), Math.round(l.y * E - r), Math.round(r * 2), Math.round(r * 2));
      }
      ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'source-over';
      return;
    }
    let modo = 'source-over';
    for (const p of pool) {
      if (!p.viva || p.capa !== capa) continue;
      if (p.mezcla !== modo) { modo = p.mezcla; ctx.globalCompositeOperation = modo; }
      const k = p.edad / p.vida, x = Math.round(p.x * E), y = Math.round(p.y * E);
      const alfa = p.alfa0 + (p.alfa1 - p.alfa0) * Math.max(0, (k - 0.6) / 0.4) * (p.sprite ? 0 : 1);
      if (p.sprite) {
        const lz = hoja.lienzo(p.sprite, p.cuadro), s = p.tam * (E / 2), w = Math.round(lz.width * s), h = Math.round(lz.height * s);
        ctx.globalAlpha = Math.min(1, p.alfa0 * (k > 0.85 ? (1 - k) / 0.15 : 1));
        ctx.drawImage(lz, x - (w >> 1), y - (h >> 1), w, h);
        continue;
      }
      switch (p.tipo) {
        case T.FUEGO: {
          const r = Math.max(1, Math.round(p.tam * (0.6 + k * 0.8) * E));
          ctx.globalAlpha = 1;
          disco(ctx, x, y, r, FUEGO[Math.min(4, Math.floor(k * 5))]);
          if (k < 0.4) disco(ctx, x - (r >> 2), y - (r >> 2), r >> 1, '#fffbe8');
          break;
        }
        case T.HUMO: {
          const r = Math.max(1, Math.round(p.tam * (0.7 + k * 1.6) * E));
          // Tope de opacidad: el humo nunca tapa del todo lo que hay detrás (y los proyectiles se dibujan encima).
          ctx.globalAlpha = 0.5 * (1 - k) * alfa;
          disco(ctx, x, y, r, p.color ?? (k < 0.25 ? '#5a5048' : '#7d7a78'));
          disco(ctx, x - (r >> 2), y - (r >> 2), r >> 1, '#a09a94');
          break;
        }
        case T.CHISPA:
          ctx.globalAlpha = 1 - k;
          ctx.fillStyle = p.color ?? (k < 0.5 ? '#fffbe0' : '#ffb030');
          ctx.fillRect(x, y, Math.max(1, E), Math.max(1, E));
          ctx.fillRect(Math.round((p.x - p.vx) * E), Math.round((p.y - p.vy) * E), Math.max(1, E >> 1), Math.max(1, E >> 1));
          break;
        case T.RESTO: {
          ctx.globalAlpha = 1 - k * 0.6;
          const s = Math.sin(p.rot), w = Math.max(1, Math.round(p.tam * E * (0.4 + Math.abs(s) * 0.6))), h = Math.max(1, Math.round(p.tam * E * (p.forma === 'ala' ? 0.45 : 1)));
          ctx.fillStyle = p.color ?? (s > 0 ? '#2a2a30' : '#5b5f66');
          if (p.forma === 'tornillo') { ctx.fillRect(x, y, Math.max(1, E >> 1) + 1, Math.max(1, E >> 1) + 1); break; }
          ctx.fillRect(x - (w >> 1), y - (h >> 1), w, h);
          if (p.forma === 'ala' || p.forma === 'panel') { ctx.fillStyle = 'rgba(255,255,255,0.25)'; ctx.fillRect(x - (w >> 1), y - (h >> 1), w, Math.max(1, E >> 1)); }
          break;
        }
        case T.AGUA:
          ctx.globalAlpha = 1 - k;
          ctx.fillStyle = '#e8f6ff';
          ctx.fillRect(x, y, Math.max(1, Math.round(p.tam * E)), Math.max(1, Math.round(p.tam * E)));
          break;
        case T.BURBUJA:
          ctx.globalAlpha = 0.8 * (1 - k);
          ctx.strokeStyle = '#e8f6ff'; ctx.lineWidth = Math.max(1, E >> 1);
          ctx.beginPath(); ctx.arc(x, y, Math.max(1, p.tam * E), 0, Math.PI * 2); ctx.stroke();
          break;
        case T.POLVO: {
          const r = Math.max(1, Math.round(p.tam * (0.8 + k) * E));
          ctx.globalAlpha = 0.45 * (1 - k);
          disco(ctx, x, y, r, p.color ?? '#8a7a5a');
          break;
        }
        case T.ELECTRICA: {
          ctx.globalAlpha = 1 - k;
          ctx.strokeStyle = p.color ?? '#bff6ff'; ctx.lineWidth = Math.max(1, E >> 1);
          ctx.beginPath(); ctx.moveTo(x, y);
          let ax = x, ay = y;
          for (let s = 0; s < 3; s++) { ax += Math.cos(p.rot + s) * p.tam * E * 0.5; ay += Math.sin(p.rot * 1.7 + s * 2) * p.tam * E * 0.5; ctx.lineTo(Math.round(ax), Math.round(ay)); }
          ctx.stroke();
          break;
        }
        case T.MARCA: // marca temporal de impacto en el suelo (se va con el escenario; no cambia el terreno)
          ctx.globalAlpha = 0.35 * (1 - k);
          disco(ctx, x, y, Math.round(p.tam * E), '#1a1410');
          break;
        case T.ANILLO:
          ctx.globalAlpha = 0.6 * (1 - k) * (config.reducidos ? 0.6 : 1);
          ctx.strokeStyle = p.color ?? '#fff0b0'; ctx.lineWidth = Math.max(1, E);
          ctx.beginPath(); ctx.arc(x, y, (2 + k * p.tam) * E, 0, Math.PI * 2); ctx.stroke();
          break;
        case T.ONDA: { // onda expansiva procedural: borde luminoso y transparencia decreciente
          const r = (2 + k * p.tam) * E;
          ctx.globalAlpha = p.alfa0 * (1 - k) * (config.reducidos ? 0.6 : 1);
          ctx.strokeStyle = p.color ?? '#fff0b0'; ctx.lineWidth = Math.max(1, E * (1.5 - k));
          if (p.capa === 'suelo') { ctx.beginPath(); ctx.ellipse(x, y, r, r * 0.6, 0, 0, Math.PI * 2); ctx.stroke(); }
          else { ctx.beginPath(); ctx.arc(x, y, r, 0, Math.PI * 2); ctx.stroke(); }
          break;
        }
        case T.ESPUMA:
          ctx.globalAlpha = 0.5 * (1 - k);
          ctx.strokeStyle = '#e8f6ff'; ctx.lineWidth = Math.max(1, E);
          ctx.beginPath(); ctx.ellipse(x, y, (p.tam + k * 8) * E, (p.tam + k * 8) * E * 0.6, 0, 0, Math.PI * 2); ctx.stroke();
          break;
        case T.DESTELLO: {
          // Con efectos reducidos, los destellos grandes se achican y atenúan (usuarios sensibles a destellos).
          ctx.globalAlpha = (1 - k) * (config.reducidos ? 0.35 : 1);
          ctx.fillStyle = p.color ?? '#ffffff';
          ctx.beginPath(); ctx.arc(x, y, p.tam * E * (1 - k * 0.5) * (config.reducidos ? 0.6 : 1), 0, Math.PI * 2); ctx.fill();
          break;
        }
      }
    }
    ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'source-over';
  }

  return {
    explotar, emitir, emisor, luz, sacudir, explosion, fragmentos, humo, fuego, impacto, estela, avanzar, dibujar, config,
    /** Desplazamiento de cámara de este cuadro (px lógicos; solo para el dibujo). */
    get sacudida() { return { x: sx, y: sy }; },
    get vivas() { return vivas; }, max: MAX, perfil, PF,
    get luces() { return luces.length; }, get continuos() { return continuos.length; }, get diferidos() { return diferidos.length; },
    get estadisticas() { return { vivas, max: MAX, descartadas, reemplazadas, luces: luces.length, continuos: continuos.length, diferidos: diferidos.length }; },
    /** Todas las partículas vivas (herramientas y pruebas). */
    *vivasLista() { for (const p of pool) if (p.viva) yield p; },
    reiniciar() { for (const p of pool) if (p.viva) soltar(p); continuos.length = 0; diferidos.length = 0; luces.length = 0; sacudida = 0; sx = sy = 0; },
  };
}
