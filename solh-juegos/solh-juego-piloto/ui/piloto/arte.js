// LH Piloto: arte del modo gráfico mejorado, generado por código a la resolución que se pida (escala 1 = 240×320, escala 2 = 480×640).
// Un mismo generador rasteriza aviones vistos desde arriba: fuselaje, alas con flecha y estrechamiento, cola, motores y cabina; después agrega luz
// (desde arriba a la izquierda), sombra, borde de ataque, remaches, puntas de ala, insignias y un contorno oscuro. Así todos los aviones comparten estilo.

const CONTORNO = [22, 22, 28];
const hex = h => [parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16)];
const mezcla = (a, b, t) => a.map((v, i) => Math.round(v + (b[i] - v) * t));
const aclarar = (c, t) => mezcla(c, [255, 255, 255], t);
const oscurecer = (c, t) => mezcla(c, [0, 0, 0], t);

function lienzo(w, h) {
  const c = document.createElement('canvas');
  c.width = w; c.height = h;
  return c;
}

/**
 * Rasteriza un avión con la nariz hacia arriba. Medidas en unidades lógicas (1 = un píxel del modo clásico); `s` es la escala de salida.
 * `inclinacion` (−1…1): el ala del lado al que se inclina se acorta y se oscurece, la otra se aclara (alabeo visto desde arriba).
 */
export function avion(d, s = 2, inclinacion = 0) {
  const { largo, env, cuerdaRaiz, cuerdaPunta, alaY, flecha = 0.25, fus, colaEnv, colaY, colaCuerda = 3, motores = [], cabina = null } = d;
  const margen = 2;
  const W = Math.ceil((env * 2 + margen * 2) * s), H = Math.ceil((largo + margen * 2) * s);
  const cx = W / 2 / s, oy = margen;
  const mat = new Uint8Array(W * H); // 0 vacío, 1 fuselaje, 2 ala, 3 motor, 4 vidrio, 5 cola, 6 punta de ala, 7 borde de ataque
  const lado = u => (u < 0 ? -1 : 1);
  const factor = u => 1 - 0.42 * Math.max(0, lado(u) * inclinacion);
  for (let Y = 0; Y < H; Y++) {
    for (let X = 0; X < W; X++) {
      const u = (X + 0.5) / s - cx, v = (Y + 0.5) / s - oy;
      let m = 0;
      // Ala (y cola): borde de ataque con flecha y cuerda que se achica hacia la punta.
      const ala = (envY, raiz, punta, y0, fl) => {
        const sp = envY * factor(u), a = Math.abs(u);
        if (a > sp) return 0;
        const k = a / sp, ataque = y0 + fl * a, fuga = ataque + raiz + (punta - raiz) * k;
        if (v < ataque || v > fuga) return 0;
        if (k > 0.86) return 6;
        return v - ataque < 0.9 ? 7 : 2;
      };
      m = ala(env, cuerdaRaiz, cuerdaPunta, alaY, flecha) || ala(colaEnv, colaCuerda, colaCuerda * 0.6, colaY, 0.3) && 5;
      // Fuselaje: nariz redondeada y cola que se afina.
      if (v >= 0 && v <= largo) {
        const ancho = v < fus ? Math.sqrt(Math.max(0, 1 - ((fus - v) / fus) ** 2)) * fus : v > largo * 0.62 ? fus * (1 - 0.55 * (v - largo * 0.62) / (largo * 0.38)) : fus;
        if (Math.abs(u) <= ancho) m = 1;
      }
      for (const mo of motores) {
        const du = u - mo.dx, dv = v - (alaY + mo.dy);
        if (du * du / (mo.r * mo.r) + (dv < 0 ? dv * dv / (mo.r * mo.r * 2.2) : dv * dv / (mo.r * mo.r * 0.9)) <= 1) m = 3;
      }
      if (cabina && ((u / cabina.ancho) ** 2 + ((v - cabina.y) / cabina.alto) ** 2) <= 1) m = 4;
      // Capó del motor en la nariz (oscuro), donde va la hélice.
      if (m === 1 && d.capo && v < d.capo) m = 8;
      mat[Y * W + X] = m;
    }
  }
  const c = lienzo(W, H), ctx = c.getContext('2d'), img = ctx.createImageData(W, H), px = img.data;
  const lleno = (X, Y) => X >= 0 && Y >= 0 && X < W && Y < H && mat[Y * W + X] > 0;
  const colores = { 8: hex('#2c2f38'), 1: hex(d.colores.cuerpo), 2: hex(d.colores.ala ?? d.colores.cuerpo), 3: hex(d.colores.motor ?? '#3a3d46'), 4: hex(d.vidrio ?? '#8fd3ff'), 5: hex(d.colores.ala ?? d.colores.cuerpo), 6: hex(d.colores.punta ?? '#16161c'), 7: hex(d.colores.ataque ?? '#16161c') };
  for (let Y = 0; Y < H; Y++) {
    for (let X = 0; X < W; X++) {
      const i = (Y * W + X) * 4, m = mat[Y * W + X];
      if (!m) {
        if (lleno(X - 1, Y) || lleno(X + 1, Y) || lleno(X, Y - 1) || lleno(X, Y + 1)) { px.set([...CONTORNO, 255], i); }
        continue;
      }
      let col = colores[m];
      const u = (X + 0.5) / s - cx;
      // Luz: aclara los bordes de arriba a la izquierda, oscurece los de abajo a la derecha; el ala bajada (por la inclinación) va más oscura.
      if (!lleno(X - 1, Y) || !lleno(X, Y - 1)) col = aclarar(col, 0.35);
      else if (!lleno(X + 1, Y) || !lleno(X, Y + 1)) col = oscurecer(col, 0.3);
      if ((m === 2 || m === 6 || m === 7) && lado(u) * inclinacion > 0) col = oscurecer(col, 0.18 * Math.abs(inclinacion));
      if ((m === 2 || m === 6 || m === 7) && lado(u) * inclinacion < 0) col = aclarar(col, 0.12 * Math.abs(inclinacion));
      // Brillo metálico sobre el fuselaje (una franja vertical a la izquierda del centro).
      if (m === 1 && u < -d.fus * 0.15 && u > -d.fus * 0.6) col = aclarar(col, 0.22);
      if (m === 1 && u > d.fus * 0.45) col = oscurecer(col, 0.15);
      // Remaches en las alas y paneles en el fuselaje.
      if (m === 2 && s >= 2 && (X * 7 + Y * 3) % 23 === 0) col = oscurecer(col, 0.25);
      if (m === 1 && s >= 2 && Y % Math.round(5 * s) === 0) col = oscurecer(col, 0.12);
      if (m === 4) col = (X + Y) % 5 === 0 ? [235, 250, 255] : !lleno(X, Y - 1) ? [190, 235, 255] : col;
      px.set([...col, 255], i);
    }
  }
  ctx.putImageData(img, 0, 0);
  // Insignias sobre las alas (enemigos) y la mascota en la cabina (LH).
  if (d.insignia) {
    for (const lad of [-1, 1]) {
      const sp = env * (1 - 0.42 * Math.max(0, lad * inclinacion)), u = lad * sp * 0.62;
      circulo(ctx, (cx + u) * s, (alaY + flecha * Math.abs(u) + cuerdaRaiz * 0.5) * s, Math.max(1, s * 1.3), d.insignia);
    }
  }
  if (cabina?.mascota) mascotaEnCabina(ctx, cx * s, cabina.y * s, s);
  if (d.franja) for (const lad of [-1, 1]) {
    const sp = env * factor(lad), u = lad * sp * 0.4;
    ctx.fillStyle = d.franja;
    ctx.fillRect(Math.round((cx + u) * s - s / 2), Math.round((alaY + flecha * Math.abs(u) + 1) * s), Math.max(1, s), Math.round(cuerdaRaiz * 0.55 * s));
  }
  return c;
}

export function circulo(ctx, cx, cy, r, color) {
  ctx.fillStyle = color;
  for (let dy = -Math.floor(r); dy <= Math.floor(r); dy++) {
    const w = Math.floor(Math.sqrt(r * r - dy * dy));
    ctx.fillRect(Math.round(cx - w), Math.round(cy + dy), w * 2 + 1, 1);
  }
}

/** La cabeza de la mascota vista desde arriba: cara amarilla, gorra negra con visera y el «LH» en blanco (a escala 2 o más). */
function mascotaEnCabina(ctx, x, y, s) {
  circulo(ctx, x, y + 0.4 * s, 1.5 * s, '#f6c32a');
  ctx.fillStyle = '#16161c';
  ctx.fillRect(Math.round(x - 1.4 * s), Math.round(y - 1.2 * s), Math.round(2.8 * s), Math.round(1.3 * s));
  ctx.fillRect(Math.round(x - 0.9 * s), Math.round(y - 1.7 * s), Math.round(1.8 * s), Math.round(0.6 * s));
  if (s >= 2) { ctx.fillStyle = '#ffffff'; ctx.fillRect(Math.round(x - 0.5 * s), Math.round(y - 1 * s), Math.max(1, Math.round(s / 2)), Math.max(1, Math.round(s / 2))); ctx.fillRect(Math.round(x + 0.1 * s), Math.round(y - 1 * s), Math.max(1, Math.round(s / 2)), Math.max(1, Math.round(s / 2))); }
}

/** Da vuelta un lienzo verticalmente (los enemigos vuelan con la nariz hacia abajo). */
export function invertido(c) {
  const r = lienzo(c.width, c.height), ctx = r.getContext('2d');
  ctx.translate(0, c.height);
  ctx.scale(1, -1);
  ctx.drawImage(c, 0, 0);
  return r;
}

// ---------------------------------------------------------------- catálogo

/** El avión de LH: amarillo y negro, borde de ataque negro, puntas negras con una marca roja y la mascota en la cabina. */
export const AVION_LH = {
  largo: 18, env: 9.6, cuerdaRaiz: 3.7, cuerdaPunta: 2.1, alaY: 5.6, flecha: 0.1, fus: 1.8, colaEnv: 3.8, colaY: 14.6, colaCuerda: 2.2, capo: 2,
  cabina: { y: 8.2, ancho: 1.6, alto: 2.4, mascota: true }, franja: '#e5483b',
  colores: { cuerpo: '#f7c51e', ala: '#f2bd17', punta: '#16161c', ataque: '#16161c', motor: '#2c2f38' },
};
export const ESCOLTA_LH = { ...AVION_LH, largo: 11, env: 6, cuerdaRaiz: 2.5, cuerdaPunta: 1.5, alaY: 3.6, fus: 1.2, colaEnv: 2.4, colaY: 9, colaCuerda: 1.5, capo: 1.4, cabina: { y: 5, ancho: 0.9, alto: 1.4 }, franja: null };
export const CAZA = {
  largo: 13, env: 7, cuerdaRaiz: 2.9, cuerdaPunta: 1.6, alaY: 4.2, flecha: 0.16, fus: 1.3, colaEnv: 2.8, colaY: 10.6, colaCuerda: 1.7, capo: 1.5,
  cabina: { y: 5.8, ancho: 0.9, alto: 1.5 }, insignia: '#f08a24', colores: { cuerpo: '#5aa25e', ala: '#4f9a55', punta: '#2f6436', ataque: '#2c3a2e' },
};
export const CAZA_ROJO = { ...CAZA, insignia: '#ffd23d', colores: { cuerpo: '#df4a3f', ala: '#d8433a', punta: '#8f2620', ataque: '#4a1712' } };
/** Caza nocturno (provisorio: la lámina de la etapa 3 no lo trae): gris oscuro con borde claro y cabina iluminada de amarillo, para que se vea sobre el mar de noche. */
export const CAZA_NOCTURNO = {
  largo: 13, env: 7.4, cuerdaRaiz: 3, cuerdaPunta: 1.5, alaY: 4.4, flecha: 0.3, fus: 1.3, colaEnv: 3, colaY: 10.4, colaCuerda: 1.7, capo: 1.5,
  cabina: { y: 5.8, ancho: 1, alto: 1.7 }, vidrio: '#ffe27a', insignia: '#ffe27a',
  colores: { cuerpo: '#6b7280', ala: '#5b6270', punta: '#2c313b', ataque: '#c8d0dc' },
};
/** Bombardero Fortaleza (B-04) y Titán (B-06): provisorios, generados por código (la lámina de la etapa 4 solo trae 4 modelos). Seis motores. */
export const FORTALEZA = {
  largo: 40, env: 26, cuerdaRaiz: 10, cuerdaPunta: 5, alaY: 12, flecha: 0.06, fus: 4.6, colaEnv: 11, colaY: 32, colaCuerda: 5, capo: 3,
  motores: [-20, -13, -6, 6, 13, 20].map((dx, i) => ({ dx, dy: [2, 1, 0, 0, 1, 2][i], r: 2.5 })), cabina: { y: 7, ancho: 2.4, alto: 3.4 }, insignia: '#f08a24',
  colores: { cuerpo: '#c2a878', ala: '#b39868', punta: '#6b5230', ataque: '#4a3a22', motor: '#7a6848' },
};
export const TITAN = {
  largo: 44, env: 28, cuerdaRaiz: 10, cuerdaPunta: 5, alaY: 13, flecha: 0.05, fus: 5, colaEnv: 12, colaY: 35, colaCuerda: 5, capo: 3,
  motores: [-22, -14, -6, 6, 14, 22].map((dx, i) => ({ dx, dy: [2, 1, 0, 0, 1, 2][i], r: 2.7 })), cabina: { y: 8, ancho: 2.6, alto: 3.6 }, insignia: '#e5483b',
  colores: { cuerpo: '#e4e9f0', ala: '#d3dae4', punta: '#c33a2f', ataque: '#7a1f1a', motor: '#8a93a3' },
};
export const PESADO = {
  largo: 16, env: 9, cuerdaRaiz: 4.2, cuerdaPunta: 2.6, alaY: 5.6, flecha: 0.1, fus: 1.9, colaEnv: 4, colaY: 12.6, colaCuerda: 2.4,
  motores: [{ dx: -4.2, dy: 1, r: 1.5 }, { dx: 4.2, dy: 1, r: 1.5 }], cabina: { y: 3.8, ancho: 1.1, alto: 1.8 }, insignia: '#f08a24',
  colores: { cuerpo: '#7486aa', ala: '#6d7fa3', punta: '#46557a', ataque: '#2a3350' },
};
/** El minijefe del nivel 1: bombardero pesado de dos motores grandes (los motores son componentes destructibles). */
export const BOMBARDERO_PESADO = {
  largo: 36, env: 28, cuerdaRaiz: 9, cuerdaPunta: 4.5, alaY: 11, flecha: 0.08, fus: 4.2, colaEnv: 10, colaY: 29, colaCuerda: 4.5,
  motores: [{ dx: -19, dy: 2.5, r: 3.6 }, { dx: 19, dy: 2.5, r: 3.6 }], cabina: { y: 6, ancho: 2.2, alto: 3 }, insignia: '#f08a24',
  colores: { cuerpo: '#8f9470', ala: '#868b67', punta: '#5b5f44', ataque: '#3c3f2c', motor: '#6b6e64' },
};

/** Juego de sprites del modo mejorado a escala `s`: el avión de LH en 5 inclinaciones (−2…2), escoltas, enemigos (−1…1) y el bombardero pesado. */
export function crearArte(s = 2) {
  const inclinaciones = (d, n, abajo = false) => Object.fromEntries(Array.from({ length: n * 2 + 1 }, (_, i) => {
    const k = i - n, c = avion(d, s, k / n);
    return [k, abajo ? invertido(c) : c];
  }));
  return {
    s,
    lh: inclinaciones(AVION_LH, 2),
    escolta: inclinaciones(ESCOLTA_LH, 1),
    caza: inclinaciones(CAZA, 1, true),
    rojo: inclinaciones(CAZA_ROJO, 1, true),
    pesado: inclinaciones(PESADO, 1, true),
    nocturno: inclinaciones(CAZA_NOCTURNO, 1, true),
    bfortaleza: inclinaciones(FORTALEZA, 1, true),
    btitan: inclinaciones(TITAN, 1, true),
    bombarderoPesado: invertido(avion(BOMBARDERO_PESADO, s, 0)),
  };
}

/** Sombra (silueta oscura translúcida) de un lienzo. */
export function silueta(c, alfa = 0.3) {
  const r = lienzo(c.width, c.height), ctx = r.getContext('2d');
  ctx.drawImage(c, 0, 0);
  ctx.globalCompositeOperation = 'source-in';
  ctx.fillStyle = `rgba(0, 10, 30, ${alfa})`;
  ctx.fillRect(0, 0, r.width, r.height);
  return r;
}
/** Borde oscuro cacheado por fotograma y grosor. El margen conserva el centro del sprite. */
const contornos = new WeakMap();
export function conContorno(sprite, grosor) {
  let porGrosor = contornos.get(sprite);
  if (!porGrosor) contornos.set(sprite, (porGrosor = new Map()));
  if (porGrosor.has(grosor)) return porGrosor.get(grosor);
  const c = lienzo(sprite.width + grosor * 2, sprite.height + grosor * 2);
  const g = c.getContext('2d');
  for (const [x, y] of [[0, 1], [2, 1], [1, 0], [1, 2]]) {
    g.drawImage(sprite, x * grosor, y * grosor);
  }
  g.globalCompositeOperation = 'source-in';
  g.fillStyle = '#08101b';
  g.fillRect(0, 0, c.width, c.height);
  g.globalCompositeOperation = 'source-over';
  g.drawImage(sprite, grosor, grosor);
  porGrosor.set(grosor, c);
  return c;
}

/** El mismo lienzo todo blanco: destello al recibir un disparo. */
export function destello(c) {
  const r = lienzo(c.width, c.height), ctx = r.getContext('2d');
  ctx.drawImage(c, 0, 0);
  ctx.globalCompositeOperation = 'source-in';
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, r.width, r.height);
  return r;
}
