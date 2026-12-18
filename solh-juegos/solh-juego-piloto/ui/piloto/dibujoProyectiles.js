// LH Piloto: dibujo de proyectiles y efectos de disparo (etapa 6). Solo lee la simulación.
// No hay lámina de armas todavía: los sprites son procedurales (pixel art dibujado por código) y se generan UNA vez al crear el pintor, en todas sus
// variantes (cuadros de animación y alto contraste); durante la partida solo se copian. Las formas cambian entre aliados (trazadoras, obuses y plasma
// hacia arriba) y enemigos (bolas, dardos, rombos, minas hacia abajo), además del color.
import { PROYECTILES, COLORES, ARMAS, gruposDe } from './armas.js';

const lienzo = (w, h) => { const c = document.createElement('canvas'); c.width = Math.max(1, Math.ceil(w)); c.height = Math.max(1, Math.ceil(h)); return c; };
/** Disco de bordes nítidos (sin suavizado). */
function disco(g, cx, cy, r, color) {
  g.fillStyle = color;
  const ri = Math.max(0.5, r);
  for (let dy = -Math.floor(ri); dy <= Math.floor(ri); dy++) { const w = Math.floor(Math.sqrt(ri * ri - dy * dy)); g.fillRect(Math.round(cx - w), Math.round(cy + dy), w * 2 + 1, 1); }
}
function elipse(g, cx, cy, rx, ry, color) {
  g.fillStyle = color;
  for (let dy = -Math.floor(ry); dy <= Math.floor(ry); dy++) { const w = Math.floor(rx * Math.sqrt(Math.max(0, 1 - (dy * dy) / (ry * ry)))); g.fillRect(Math.round(cx - w), Math.round(cy + dy), w * 2 + 1, 1); }
}
function poligono(g, pts, color) { g.fillStyle = color; g.beginPath(); g.moveTo(pts[0][0], pts[0][1]); for (const [x, y] of pts.slice(1)) g.lineTo(x, y); g.closePath(); g.fill(); }
/** Versión de alto contraste: el mismo sprite con un contorno blanco de 1 px alrededor (se distingue sobre cualquier escenario). */
function contorno(c) {
  const o = lienzo(c.width + 4, c.height + 4), g = o.getContext('2d'), s = lienzo(c.width, c.height), gs = s.getContext('2d');
  gs.drawImage(c, 0, 0); gs.globalCompositeOperation = 'source-in'; gs.fillStyle = '#ffffff'; gs.fillRect(0, 0, s.width, s.height);
  for (const [dx, dy] of [[-1, 0], [1, 0], [0, -1], [0, 1], [-1, -1], [1, 1], [-1, 1], [1, -1], [-2, 0], [2, 0], [0, -2], [0, 2]]) g.drawImage(s, 2 + dx, 2 + dy);
  g.drawImage(c, 2, 2);
  return o;
}

/**
 * Cuadros de un proyectil (apuntando hacia arriba; el dibujo los gira según su velocidad). `tam`: ancho de la caja de choque en px lógicos: el
 * cuerpo opaco del sprite tiene ese tamaño (la caja coincide con lo que se ve); el brillo exterior es aparte y no choca.
 */
function cuadros(forma, color, tam, E) {
  const C = COLORES[color], out = [];
  const hacer = (w, h, f) => { const c = lienzo(w * E, h * E), g = c.getContext('2d'); f(g, (w * E) / 2, (h * E) / 2); out.push(c); };
  switch (forma) {
    case 'bola': // la bala enemiga de la 1.0 (rosada con centro blanco y borde oscuro), en sus dos tonos
      for (const k of [0, 1]) hacer(tam + 3, tam + 3, (g, cx, cy) => { disco(g, cx, cy, (tam * 0.87) * E, C.borde); disco(g, cx, cy, (tam * 0.67) * E, k ? C.cuerpo : C.alterno ?? C.cuerpo); disco(g, cx - (E >> 1), cy - (E >> 1), 0.3 * tam * E, C.nucleo); });
      break;
    case 'bolaGrande':
      for (const k of [0, 1]) hacer(tam + 5, tam + 5, (g, cx, cy) => { disco(g, cx, cy, (tam / 2 + 1.2) * E, C.borde); disco(g, cx, cy, (tam / 2 + 0.3) * E, C.cuerpo); disco(g, cx - E / 2, cy - E / 2, (tam / 4 + (k ? 0.5 : 0)) * E, C.nucleo); if (k) { g.fillStyle = C.nucleo; g.fillRect(cx - E, cy + tam * E * 0.2, E, E); } });
      break;
    case 'dardo': // alargado y con punta: se ve rápido aunque esté quieto
      for (const k of [0, 1]) hacer(tam + 3, tam * 2 + 4, (g, cx, cy) => {
        const L = (tam + 1.5) * E, W = (tam / 2 + 1) * E;
        poligono(g, [[cx, cy - L], [cx + W, cy], [cx, cy + L * 0.8], [cx - W, cy]], C.borde);
        poligono(g, [[cx, cy - L + E], [cx + W - E, cy], [cx, cy + L * 0.8 - E], [cx - W + E, cy]], C.cuerpo);
        g.fillStyle = C.nucleo; g.fillRect(Math.round(cx - E / 2), Math.round(cy - L * 0.5), Math.max(1, E), Math.round(L * (k ? 0.9 : 0.6)));
      });
      break;
    case 'rombo': // energía: rombo que gira (4 cuadros)
      for (const k of [0, 1, 2, 3]) hacer(tam + 4, tam + 4, (g, cx, cy) => {
        const r = (tam / 2 + 1.5) * E, sx = [1, 0.6, 0.25, 0.6][k];
        poligono(g, [[cx, cy - r], [cx + r * sx + E, cy], [cx, cy + r], [cx - r * sx - E, cy]], C.borde);
        poligono(g, [[cx, cy - r + E], [cx + r * sx, cy], [cx, cy + r - E], [cx - r * sx, cy]], C.cuerpo);
        disco(g, cx, cy, Math.max(0.6, tam * 0.22) * E, C.nucleo);
      });
      break;
    case 'trazadora': // la trazadora de la 1.0
      hacer(4, 10, (g, cx, cy) => { g.fillStyle = C.brillo; g.fillRect(cx - 2, cy - 4 * E, 4, 9 * E); g.fillStyle = C.cuerpo; g.fillRect(cx - 1, cy - 3 * E, 3, 7 * E); g.fillStyle = C.nucleo; g.fillRect(cx - 1, cy - 3 * E, 3, 2 * E); });
      break;
    case 'obus':
      for (const k of [0, 1]) hacer(tam + 4, 12, (g, cx, cy) => {
        elipse(g, cx, cy, (tam / 2 + 1.5) * E, 5 * E, C.brillo); elipse(g, cx, cy, (tam / 2 + 0.5) * E, 4 * E, C.borde);
        elipse(g, cx, cy + E / 2, (tam / 2 - 0.3) * E, 3.2 * E, C.cuerpo); elipse(g, cx, cy - 1.8 * E, (tam / 4) * E, 1.4 * E, C.nucleo);
        if (k) { g.fillStyle = '#ffffff'; g.fillRect(cx - E / 2, cy + 2.5 * E, E, E); }
      });
      break;
    case 'plasma': // con su estela corta ya dibujada (dos copias tenues detrás): una sola copia por proyectil al pintar
      for (const k of [0, 1]) hacer(tam + 6, 32, (g, cx, cy) => {
        const bola = (y, a) => { g.globalAlpha = a; elipse(g, cx, y, (tam / 2 + 2 + k * 0.6) * E, (4.6 + k * 0.6) * E, C.brillo); elipse(g, cx, y, (tam / 2 + 0.4) * E, 3.4 * E, C.borde); elipse(g, cx, y, (tam / 2 - 0.2) * E, 2.9 * E, C.cuerpo); elipse(g, cx, y - E / 2, (tam / 4 + 0.2) * E, 1.8 * E, C.nucleo); };
        bola(cy + 9 * E, 0.18); bola(cy + 4.5 * E, 0.35); bola(cy, 1); g.globalAlpha = 1;
      });
      break;
    case 'misil':
    case 'cohete': {
      const cohete = forma === 'cohete';
      for (const k of [0, 1]) hacer(9, 34, (g, cx, cy) => {
        const w = (cohete ? 2 : 1.5) * E, L = 6 * E;
        // Estela (como la del misil de la 1.0), detrás de la llama: queda dentro del sprite.
        for (let i = 1; i < 5; i++) disco(g, cx, cy + L + (i * 2 + 1) * E, Math.max(0.6, (2 - i * 0.3) * E * 0.8), i % 2 ? 'rgba(255,190,90,0.6)' : 'rgba(200,200,200,0.5)');
        g.fillStyle = '#16161c'; g.fillRect(Math.round(cx - w - E / 2), Math.round(cy - L), Math.round(2 * w + E), Math.round(2 * L));
        g.fillStyle = C.cuerpo; g.fillRect(Math.round(cx - w + E / 2), Math.round(cy - L + E), Math.round(2 * w - E), Math.round(2 * L - 2 * E));
        g.fillStyle = cohete ? '#ffd23a' : '#e5483b'; g.fillRect(Math.round(cx - w + E / 2), Math.round(cy - L + E), Math.round(2 * w - E), Math.round(2 * E)); // punta
        g.fillStyle = '#16161c'; g.fillRect(Math.round(cx - w - 2 * E), Math.round(cy + L - 3 * E), Math.round(2 * w + 4 * E), Math.round(2 * E)); // aletas
        g.fillStyle = C.cuerpo; g.fillRect(Math.round(cx - w - 1.5 * E), Math.round(cy + L - 2.6 * E), Math.round(2 * w + 3 * E), Math.round(E));
        elipse(g, cx, cy + L + 1.6 * E, (1 + k * 0.4) * E, (1.6 + k) * E, '#ff9a2a'); elipse(g, cx, cy + L + 1.2 * E, 0.6 * E, (0.9 + k * 0.5) * E, '#fff6c8'); // llama
      });
      break;
    }
    case 'mina':
      for (const k of [0, 1]) hacer(tam + 6, tam + 6, (g, cx, cy) => {
        const r = (tam / 2) * E;
        g.fillStyle = C.borde;
        for (let i = 0; i < 8; i++) { const a = (i / 8) * Math.PI * 2; g.fillRect(Math.round(cx + Math.cos(a) * (r + 1.5 * E) - E / 2), Math.round(cy + Math.sin(a) * (r + 1.5 * E) - E / 2), Math.max(1, E), Math.max(1, E)); }
        disco(g, cx, cy, r + E * 0.6, C.borde); disco(g, cx, cy, r - E * 0.2, '#5a2a2a'); disco(g, cx, cy, r * 0.45, k ? C.cuerpo : '#3a1010');
        if (k) disco(g, cx, cy, r * 0.2, C.nucleo);
      });
      break;
    default: // formas que se dibujan al vuelo (haz, anillo, onda): un cuadro vacío
      out.push(lienzo(1, 1));
  }
  return out;
}

const GIROS = 16;
/** El mismo cuadro girado en 16 ángulos (sin suavizado): al pintar se elige el más cercano a la dirección, sin transformar el lienzo. */
function rotados(c) {
  const d = Math.ceil(Math.hypot(c.width, c.height)) + 2;
  return Array.from({ length: GIROS }, (_, k) => {
    const o = lienzo(d, d), g = o.getContext('2d');
    g.imageSmoothingEnabled = false; g.translate(d / 2, d / 2); g.rotate((k * Math.PI * 2) / GIROS); g.drawImage(c, -c.width / 2, -c.height / 2);
    return o;
  });
}
/** Formas que giran según su dirección (las redondas y las que rotan solas no). */
const gira = forma => !['bola', 'bolaGrande', 'mina', 'rombo', 'haz', 'anillo', 'onda'].includes(forma);
/** Pulso (anillo) y onda (arco hacia adelante) para un ancho dado, en sus dos cuadros (y la onda en sus dos sentidos). */
function anilloOnda(forma, color, ancho, alto, E, k, sube) {
  const C = COLORES[color], r = (ancho / 2) * E, h = alto * E, m = Math.ceil(r + h * 2 + 4);
  const c = lienzo(m * 2, m * 2), g = c.getContext('2d'), x = m, y = m;
  g.lineWidth = Math.max(1, E * (forma === 'onda' ? 2 : 1.5));
  if (forma === 'anillo') {
    g.globalAlpha = 0.35; disco(g, x, y, r, C.brillo); g.globalAlpha = 1;
    g.strokeStyle = C.borde; g.beginPath(); g.arc(x, y, r + E / 2, 0, Math.PI * 2); g.stroke();
    g.strokeStyle = k ? C.cuerpo : C.nucleo; g.beginPath(); g.arc(x, y, r, 0, Math.PI * 2); g.stroke();
    disco(g, x, y, E, C.nucleo);
    return c;
  }
  const a0 = sube ? Math.PI * 1.15 : Math.PI * 0.15, a1 = sube ? Math.PI * 1.85 : Math.PI * 0.85;
  for (const [col, f] of [[C.brillo, 1.6 + k * 0.3], [C.borde, 1.15], [C.cuerpo, 0.8], [C.nucleo, 0.3]]) {
    g.strokeStyle = col; g.lineWidth = Math.max(1, h * f);
    g.beginPath(); g.ellipse(x, y + (sube ? r * 0.5 : -r * 0.5), r, r * 0.5, 0, a0, a1); g.stroke();
  }
  return c;
}

/** Brillo radial (luz temporal del fogonazo y de los proyectiles de energía), en píxeles. */
function luz(radio, color) {
  const c = lienzo(radio * 2, radio * 2), g = c.getContext('2d'), gr = g.createRadialGradient(radio, radio, 0, radio, radio, radio);
  gr.addColorStop(0, color); gr.addColorStop(1, 'rgba(0,0,0,0)');
  g.fillStyle = gr; g.fillRect(0, 0, radio * 2, radio * 2);
  return c;
}
const FOGONAZO = { amarillo: ['#ffb030', '#fff6c0'], canon: ['#ff8a1e', '#fff6c8'], celeste: ['#3aa8ff', '#f0fcff'], verde: ['#3ad060', '#f0fff0'], violeta: ['#9a5aff', '#ffffff'], dorado: ['#ffc21e', '#ffffff'], humo: ['#d0d0d0', '#ffffff'] };
/** Aspectos que usa la campaña sobre la bala circular de la 1.0 (solo cambia el dibujo; la caja sigue siendo de 3 px). */
const ASPECTOS = ['rapida', 'energia', 'pesada'];

/**
 * `altoContraste`: contorno blanco en todos los proyectiles enemigos (opción de accesibilidad). `P`: partículas del modo mejorado (o null).
 */
export function crearDibujoProyectiles({ ctx, E, D, ix, iy, pixeles, logico, P, altoContraste = false }) {
  const mejorado = E > 1;
  /** Sprites por clave: tipo de proyectil, o 'c:aspecto' para los aspectos de la bala circular. Se crean todos ahora, nunca durante la partida. */
  const SPR = new Map(), ROT = new Map(), CRECE = new Map();
  const preparar = (clave, d, tam) => {
    let cs = cuadros(d.forma, d.color, tam, E);
    if (d.propietario === 'enemigo' && altoContraste && !d.haz && !d.crece) cs = cs.map(contorno);
    SPR.set(clave, cs);
    if (gira(d.forma)) ROT.set(clave, cs.map(rotados));
  };
  for (const [id, d] of Object.entries(PROYECTILES)) {
    preparar(id, d, d.caja.w);
    // Pulsos y ondas: un lienzo por ancho (cuantizado), cuadro y sentido.
    if (d.crece) {
      const paso = Math.max(1, Math.round((d.crece.a - d.crece.de) / 24)), tabla = [];
      for (let w = d.crece.de; w <= d.crece.a + paso; w += paso) tabla.push([0, 1].map(k => [true, false].map(sube => anilloOnda(d.forma, d.color, w, d.caja.h, E, k, sube))));
      CRECE.set(id, { de: d.crece.de, paso, tabla });
    }
  }
  for (const a of ASPECTOS) preparar('c:' + a, PROYECTILES[a], PROYECTILES.circular.caja.w);
  const LUZ = Object.fromEntries(Object.entries(FOGONAZO).map(([k, [c]]) => [k, luz(10 * E, hexA(c, 0.55))]));
  let retroceso = 0, fogonazo = 0, ultimoT = -1, armaFogonazo = 'amarillo', destellosSuper = 0;

  /** Eventos del último paso (fogonazos, retroceso, humo de lanzamiento). Se llama una vez por cuadro con los pasos simulados. */
  function eventos(j, pasos) {
    if (j.t !== ultimoT) {
      ultimoT = j.t;
      if (j.eventos.includes('disparo')) {
        fogonazo = 3;
        const g = gruposDe(j.armas, j.potencia)[0];
        armaFogonazo = ARMAS[g.arma].fogonazo;
        if (ARMAS[g.arma].categoria === 'canon') retroceso = 3;
      }
      if (j.eventos.includes('superarma')) destellosSuper = 20;
      if (P && !j.jugador.muerto) {
        const p = j.jugador;
        if (j.eventos.includes('arma:canon')) P.estela(p.x, p.y - 10, 'humo');
        if (j.eventos.includes('arma:misil')) for (const dx of [-6, 6]) P.estela(p.x + dx, p.y - 1, 'humo');
      }
      // Estelas de humo y chispas de los proyectiles que las llevan (una por paso nuevo).
      if (P) for (const L of [j.balas, j.balasEnemigas]) for (const b of L) {
        const d = PROYECTILES[b.tipo];
        if (!d?.estela || (j.t + (b.x | 0)) % 2) continue;
        const n = Math.hypot(b.vx, b.vy) || 1;
        if (d.estela === 'humo' && b.tipo !== 'misilEnemigo') P.estela(b.x - (b.vx / n) * 5, b.y - (b.vy / n) * 5, 'humo');
        else if (d.estela === 'chispas' && j.t % 4 === 0) P.estela(b.x, b.y + 4, 'chispas');
      }
    }
    if (pasos) { fogonazo = Math.max(0, fogonazo - pasos); retroceso = Math.max(0, retroceso - pasos); destellosSuper = Math.max(0, destellosSuper - pasos); }
  }

  /** Fogonazos en las bocas de las armas del jugador (las mismas posiciones de las que salen los proyectiles en la simulación). */
  function fogonazos(j, x, y) {
    if (fogonazo <= 0) return;
    const g = gruposDe(j.armas, j.potencia)[0], A = ARMAS[g.arma], [c1, c2] = FOGONAZO[armaFogonazo] ?? FOGONAZO.amarillo;
    for (const bo of g.bocas ?? A.bocas) {
      const fx = D(x + bo.dx), fy = D(y + bo.dy);
      if (armaFogonazo === 'amarillo' || !mejorado) { // el fogonazo de la 1.0: cruz chica del tamaño de la boca
        const r = fogonazo >= 3 ? 3 : 2;
        ctx.fillStyle = c1; ctx.fillRect(fx - r, fy, r * 2 + 1, 1); ctx.fillRect(fx, fy - r - 1, 1, r * 2 + 2);
        ctx.fillStyle = c2; ctx.fillRect(fx - 1, fy - 1, 3, 3);
        continue;
      }
      // Luz temporal + destello con la forma del arma (el cañón, más grande y con chispas).
      const l = LUZ[armaFogonazo];
      ctx.globalCompositeOperation = 'lighter'; ctx.globalAlpha = fogonazo / 3;
      ctx.drawImage(l, fx - l.width / 2, fy - l.height / 2);
      ctx.globalCompositeOperation = 'source-over'; ctx.globalAlpha = 1;
      const r = (armaFogonazo === 'canon' ? 4 : 3) * (fogonazo >= 3 ? 1 : 0.7) * E / 2;
      disco(ctx, fx, fy, r + E / 2, c1); disco(ctx, fx, fy, r * 0.55, c2);
      if (armaFogonazo === 'canon') { ctx.fillStyle = c2; ctx.fillRect(fx - E / 2, fy - r * 2.2, E, r * 1.4); ctx.fillRect(fx - r * 1.6, fy - E / 2, r * 3.2, E); }
    }
  }

  /** Copia el cuadro del sprite centrado en (x, y); si gira, usa la versión pregirada más cercana a su dirección. */
  function dibujarSprite(clave, b, x, y, cuadro) {
    const r = ROT.get(clave);
    let c;
    if (r) { const a = Math.atan2(b.vy, b.vx) + Math.PI / 2, k = ((Math.round(a / ((Math.PI * 2) / GIROS)) % GIROS) + GIROS) % GIROS, f = r[cuadro % r.length]; c = f[k]; }
    else { const cs = SPR.get(clave); c = cs[cuadro % cs.length]; }
    ctx.drawImage(c, Math.round(x - c.width / 2), Math.round(y - c.height / 2));
  }

  /** Haz láser: columna con bordes luminosos, núcleo blanco y bandas de energía que corren; antes, la carga (aliado) o el aviso (enemigo). */
  function haz(j, b, D2, aliado) {
    const C = COLORES[D2.color], x = D(ix(b)), y = D(iy(b)), w = D2.haz.ancho * E;
    if (b.estado === 'carga') {
      const k = Math.min(1, (b.t ?? 0) / D2.haz.carga);
      if (!aliado) { // aviso: línea fina intermitente por donde va a pasar el haz
        if (Math.floor((b.t ?? 0) / 4) % 2 === 0 || k > 0.7) { ctx.globalAlpha = 0.35 + 0.4 * k; ctx.fillStyle = C.cuerpo; for (let yy = y; yy < 320 * E; yy += 6 * E) ctx.fillRect(x - (E >> 1), yy, Math.max(1, E), 3 * E); ctx.globalAlpha = 1; }
      }
      disco(ctx, x, y, (1.5 + k * 3.5) * E, C.borde); disco(ctx, x, y, (1 + k * 3) * E, C.cuerpo); disco(ctx, x, y, (0.5 + k * 1.6) * E, C.nucleo);
      return;
    }
    const y0 = aliado ? 0 : y, y1 = aliado ? y : 320 * E;
    ctx.fillStyle = C.brillo; ctx.fillRect(x - w, y0, w * 2, y1 - y0);
    ctx.fillStyle = C.cuerpo; ctx.fillRect(Math.round(x - w / 2), y0, w, y1 - y0);
    ctx.fillStyle = C.nucleo; ctx.fillRect(Math.round(x - w / 5), y0, Math.max(1, Math.round((w * 2) / 5)), y1 - y0);
    ctx.fillStyle = 'rgba(255,255,255,0.55)';
    for (let yy = y0 + ((j.t * 3 * E * (aliado ? -1 : 1)) % (12 * E) + 12 * E) % (12 * E); yy < y1; yy += 12 * E) ctx.fillRect(Math.round(x - w / 2), yy, w, E);
    disco(ctx, x, y, w * 0.8, C.cuerpo); disco(ctx, x, y, w * 0.45, C.nucleo);
  }
  /** Pulso: anillo que se expande; onda: arco ancho que avanza (la superarma, dorada). El ancho visible es el de su caja de choque. */
  function anilloOndaVuelo(j, b, D2, id) {
    const T = CRECE.get(id), fila = T.tabla[Math.max(0, Math.min(T.tabla.length - 1, Math.round(((b.w ?? D2.caja.w) - T.de) / T.paso)))];
    const c = fila[(j.t >> 2) % 2][b.vy < 0 ? 0 : 1];
    ctx.drawImage(c, Math.round(D(ix(b)) - c.width / 2), Math.round(D(iy(b)) - c.height / 2));
  }

  /** Todos los proyectiles (en píxeles del lienzo). Los de la 1.0 se ven como siempre en el modo clásico. */
  function balas(j) {
    const pulso = Math.floor(j.t / 4) % 2;
    if (!mejorado) {
      for (const b of j.balas) {
        const d = PROYECTILES[b.tipo];
        if (!d || d === PROYECTILES.ametralladora) { const x = Math.round(ix(b)), y = Math.round(iy(b)); ctx.fillStyle = '#fff4a0'; ctx.fillRect(x - 1, y - 3, 2, 6); ctx.fillStyle = '#ffffff'; ctx.fillRect(x - 1, y - 3, 2, 2); continue; }
        especial(j, b, d, true, pulso);
      }
      for (const b of j.balasEnemigas) {
        const d = PROYECTILES[b.tipo], x = Math.round(ix(b)), y = Math.round(iy(b));
        if (b.misil) { ctx.fillStyle = pulso ? '#ff8a1e' : '#ffffff'; ctx.fillRect(x - 2, y - 2, 5, 5); continue; }
        if (!d || d === PROYECTILES.circular) {
          if (b.aspecto && b.aspecto !== 'pesada') { dibujarSprite('c:' + b.aspecto, b, x, y, j.t >> 2); continue; }
          ctx.fillStyle = pulso ? '#ff5ab4' : '#ffffff'; ctx.fillRect(x - 1, y - 1, 3, 3);
          ctx.fillStyle = pulso ? '#ffffff' : '#ff5ab4'; ctx.fillRect(x, y, 1, 1);
          continue;
        }
        especial(j, b, d, false, pulso);
      }
      return;
    }
    pixeles();
    // Superarma activa: aura dorada alrededor del avión.
    const p = j.jugador;
    if (p.super && !p.muerto) { ctx.globalAlpha = 0.25 + 0.15 * Math.sin(j.t * 0.3); disco(ctx, D(ix(p)), D(iy(p)), (14 + (j.t % 8)) * E / 2, COLORES.dorado.cuerpo); ctx.globalAlpha = 1; }
    if (destellosSuper) { ctx.globalAlpha = destellosSuper / 20; ctx.strokeStyle = '#fff6c8'; ctx.lineWidth = 2 * E; ctx.beginPath(); ctx.arc(D(ix(p)), D(iy(p)), (20 - destellosSuper) * 4 * E, 0, Math.PI * 2); ctx.stroke(); ctx.globalAlpha = 1; }
    for (const b of j.balas) {
      const d = PROYECTILES[b.tipo];
      if (!d || d === PROYECTILES.ametralladora) { // la trazadora de la 1.0
        const x = D(ix(b)), y = D(iy(b));
        ctx.fillStyle = 'rgba(255, 200, 60, 0.45)'; ctx.fillRect(x - 2, y - 4 * E, 4, 9 * E);
        ctx.fillStyle = '#ffe680'; ctx.fillRect(x - 1, y - 3 * E, 3, 7 * E);
        ctx.fillStyle = '#ffffff'; ctx.fillRect(x - 1, y - 3 * E, 3, 2 * E);
        continue;
      }
      especial(j, b, d, true, pulso);
    }
    for (const b of j.balasEnemigas) especial(j, b, PROYECTILES[b.tipo] ?? PROYECTILES.circular, false, pulso);
    logico();
  }
  function especial(j, b, d, aliado, pulso) {
    if (d.haz) return haz(j, b, d, aliado);
    const id = b.tipo ?? (aliado ? 'ametralladora' : 'circular');
    if (d.crece) return anilloOndaVuelo(j, b, d, id);
    const x = mejorado ? D(ix(b)) : Math.round(ix(b)), y = mejorado ? D(iy(b)) : Math.round(iy(b));
    const clave = d === PROYECTILES.circular && b.aspecto ? 'c:' + b.aspecto : id;
    // Fragmentado: parpadea cada vez más rápido antes de partirse. Mina dañada: más tenue.
    const cuadro = d.fragmenta ? ((b.t ?? 0) > d.fragmenta.en - 20 ? j.t >> 1 : j.t >> 3) : d.forma === 'rombo' ? j.t >> 2 : d.forma === 'mina' ? j.t >> 4 : pulso;
    if (d.forma === 'mina' && b.hp === 1) ctx.globalAlpha = 0.7;
    dibujarSprite(clave, b, x, y, cuadro);
    ctx.globalAlpha = 1;
  }

  /** Impactos nuevos → partículas (modo mejorado) o un destello chico (clásico). */
  let ultimoImpacto = 0, sistema = null;
  function impactos(j) {
    if (j.proy !== sistema) { sistema = j.proy; ultimoImpacto = 0; } // partida nueva: numera desde 1
    for (const m of j.impactos) {
      if (P) { if (m.n > ultimoImpacto) { P.impacto(m.x, m.y, m.tipo, m.blanco); ultimoImpacto = m.n; } }
      else if (m.t < 3) { ctx.fillStyle = '#ffffff'; ctx.fillRect(Math.round(m.x) - 1, Math.round(m.y) - 1, 3, 3); }
    }
  }

  return { eventos, fogonazos, balas, impactos, get retroceso() { return retroceso; }, sprites: SPR };
}
function hexA(h, a) { return `rgba(${parseInt(h.slice(1, 3), 16)},${parseInt(h.slice(3, 5), 16)},${parseInt(h.slice(5, 7), 16)},${a})`; }
