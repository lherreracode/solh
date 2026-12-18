// LH Piloto: dibujo de premios y efectos temporales (etapa 8). Solo dibujo: lee el estado de la simulación y sus sucesos, nunca la cambia.
// - Premios en pantalla: sprite de su hoja (sprites/powerups/<carpeta>/) o ícono procedural, aparición, flotación (≤ 1 px lógico, solo visual),
//   halo del color del premio, anillo de rareza, destellos periódicos y estela cuando el imán lo atrae.
// - Sucesos (recogida, activación, renovación, expiración, superbomba, sorpresa): animaciones de la hoja y el motor de efectos de la etapa 7.
// - Sobre el jugador: burbuja del escudo, aura del superpoder, estela de hipervelocidad, radio del imán y el tinte del tiempo lento.
// - HUD: una columna discreta arriba a la izquierda con los efectos activos (ícono, segundos, barra, multiplicador o cargas) y aviso suave al terminar.
import { conContorno } from './arte.js';
import { ANCHO } from './constantes.js';
import { texto, COLOR_PREMIO } from './pixel.js';
import { PREMIOS, RAREZAS, PASOS_APARICION } from './premios.js';

const nuevoLienzo = (w, h = w) => { const c = document.createElement('canvas'); c.width = w; c.height = h; return c; };

/** Ícono procedural 32×32 (reserva para cuando una hoja no carga). Marco metálico y símbolo. */
export function iconoProcedural(def, tam = 32) {
  const c = nuevoLienzo(tam), g = c.getContext('2d'), u = tam / 32;
  const r = (x, y, w, h, col) => { g.fillStyle = col; g.fillRect(Math.round(x * u), Math.round(y * u), Math.round(w * u), Math.round(h * u)); };
  // Marco: contorno oscuro, metal con brillo arriba a la izquierda, fondo azul noche.
  r(3, 2, 26, 28, '#14161c'); r(2, 3, 28, 26, '#14161c');
  r(4, 3, 24, 26, '#7c8796'); r(3, 4, 26, 24, '#7c8796');
  r(4, 4, 24, 1, '#d2d9e2'); r(4, 4, 1, 23, '#c0c8d2'); r(5, 27, 23, 1, '#4b5361'); r(27, 5, 1, 22, '#4b5361');
  r(6, 6, 20, 20, '#18243a'); r(6, 6, 20, 2, '#22324e');
  if (def.id === 'H') {
    // Doble flecha hacia arriba (hipervelocidad), azul con luz.
    for (const y0 of [8, 15]) for (let i = 0; i < 6; i++) { r(16 - 1 - i, y0 + i, 2, 2, '#9cc0ff'); r(16 - 1 + i, y0 + i, 2, 2, '#2f6bff'); r(16 - 1 - i, y0 + i + 2, 2, 1, '#1a3e9a'); r(16 - 1 + i, y0 + i + 2, 2, 1, '#1a3e9a'); }
  } else if (def.id === 'C') {
    // Imán en U: rama izquierda roja, derecha azul, puntas metálicas.
    r(9, 9, 4, 11, '#e5483b'); r(9, 9, 1, 11, '#ff8a7a'); r(19, 9, 4, 11, '#2f6bff'); r(22, 9, 1, 11, '#1a3e9a');
    r(9, 20, 14, 3, '#b8404a'); r(16, 20, 7, 3, '#2a55c8'); r(11, 23, 10, 2, '#5c2a44');
    r(9, 7, 4, 3, '#e8edf3'); r(19, 7, 4, 3, '#e8edf3');
  } else {
    const L = def.letra, esc = L.length > 1 ? 2 : 3, ancho = L.length * 4 * esc - esc;
    texto(g, L, Math.round(16 * u - ancho / 2) + 1, Math.round(16 * u - 2.5 * esc) + 1, '#000', { esc, sombra: false });
    texto(g, L, Math.round(16 * u - ancho / 2), Math.round(16 * u - 2.5 * esc), def.color, { esc, sombra: false });
  }
  return c;
}
/** Versión blanca de un ícono (destello). */
function blancoDe(c) {
  const o = nuevoLienzo(c.width, c.height), g = o.getContext('2d');
  g.drawImage(c, 0, 0); g.globalCompositeOperation = 'source-in'; g.fillStyle = '#fff'; g.fillRect(0, 0, o.width, o.height);
  return o;
}
/** Halo suave de un color (pre-generado: no se arman degradados por cuadro). */
function halo(color, radio) {
  const c = nuevoLienzo(radio * 2), g = c.getContext('2d'), d = g.createRadialGradient(radio, radio, 0, radio, radio, radio);
  d.addColorStop(0, color + 'cc'); d.addColorStop(0.45, color + '55'); d.addColorStop(1, color + '00');
  g.fillStyle = d; g.fillRect(0, 0, radio * 2, radio * 2);
  return c;
}
/** Anillo (burbuja de escudo, aura): borde de 2 px con brillo arriba a la izquierda. */
function anillo(color, radio, grosor = 2) {
  const c = nuevoLienzo(radio * 2 + 4), g = c.getContext('2d'), m = radio + 2;
  g.strokeStyle = color; g.lineWidth = grosor; g.globalAlpha = 0.85; g.beginPath(); g.arc(m, m, radio, 0, Math.PI * 2); g.stroke();
  g.strokeStyle = '#ffffff'; g.globalAlpha = 0.8; g.lineWidth = 1; g.beginPath(); g.arc(m, m, radio - 1, Math.PI * 1.05, Math.PI * 1.45); g.stroke();
  const d = g.createRadialGradient(m, m, radio * 0.5, m, m, radio); d.addColorStop(0, color + '00'); d.addColorStop(1, color + '40');
  g.globalAlpha = 1; g.fillStyle = d; g.beginPath(); g.arc(m, m, radio, 0, Math.PI * 2); g.fill();
  return c;
}

/**
 * `hojas`: { [id]: hoja|null, efectos: hoja|null } (sprites.js `cargarPremios`). Sin hoja, ícono procedural. `P`: motor de efectos (null en el modo
 * clásico: ahí los premios se dibujan como en la versión 1.0 y el HUD usa letras).
 */
export function crearDibujoPremios({ ctx, E, ix, iy, pixeles, logico, P, hojas = {}, reducidos = false }) {
  const mejorado = E > 1;
  /** Por premio: ícono (32 px), versión blanca, mini ícono del HUD (8 px lógicos) y halo. */
  const arte = {};
  for (const [id, d] of Object.entries(PREMIOS)) {
    const H = hojas[id];
    const icono = mejorado ? (H ? H.lienzo('normal', 0) : iconoProcedural(d, 32)) : null;
    let mini = null;
    if (mejorado) { mini = nuevoLienzo(8 * E); const g = mini.getContext('2d'); g.imageSmoothingEnabled = true; g.imageSmoothingQuality = 'high'; g.drawImage(icono, 0, 0, 8 * E, 8 * E); }
    // Giro de la lámina (la moneda P): se usa como flotación, una vuelta cada tanto.
    const giro = mejorado && H?.def.animaciones.giro ? Array.from({ length: H.def.animaciones.giro.cuadros }, (_, i) => H.lienzo('giro', i)) : null;
    arte[id] = { icono, blanco: icono && blancoDe(icono), mini, halo: mejorado ? halo(d.color, 12 * E) : null, procedural: !H, giro };
  }
  const burbuja = mejorado ? anillo('#5cc8ff', 13 * E) : null, aura = mejorado ? anillo('#ffc93a', 15 * E, 3) : null;
  const HE = hojas.efectos ?? null;
  /** Animaciones de la hoja en curso: { lienzos, x, y, t, ppc, sigue (el jugador), alfa }. */
  const anims = [];
  /** Textos flotantes (nombre del premio recogido): { texto, color, x, y, t }. */
  const rotulos = [];
  let ultimoN = 0, destelloBomba = 0;

  function cuadros(hoja, anim) {
    const A = hoja?.def.animaciones[anim];
    return A ? Array.from({ length: A.cuadros }, (_, i) => hoja.lienzo(anim, i)) : null;
  }
  function animar(hoja, anim, x, y, opciones = {}) {
    const L = cuadros(hoja, anim);
    if (L) anims.push({ lienzos: L, x, y, t: 0, ppc: hoja.def.animaciones[anim].pasosPorCuadro ?? 3, alfa: 1, ...opciones });
  }

  /** Un premio en pantalla. La posición dibujada es la lógica (interpolada); la flotación es de ±0,8 px lógicos: no engaña sobre la caja (±10). */
  function premio(pr, j) {
    if (pr.t > 300 && Math.floor(pr.t / 6) % 2) return; // parpadea antes de irse, como en la 1.0
    const d = PREMIOS[pr.tipo] ?? PREMIOS.P, x = ix(pr), y = iy(pr);
    if (!mejorado) {
      // Modo clásico: el dibujo de la 1.0 (los premios nuevos, igual, con su letra y color).
      const col = COLOR_PREMIO[pr.tipo] ?? d.color, xr = Math.round(x), yr = Math.round(y);
      ctx.fillStyle = '#16161c'; ctx.fillRect(xr - 6, yr - 6, 12, 12);
      ctx.fillStyle = Math.floor(pr.t / 10) % 2 ? col : '#ffffff'; ctx.fillRect(xr - 5, yr - 5, 10, 10);
      texto(ctx, d.letra, xr, yr - 2, '#16161c', { alinear: 'centro', sombra: false });
      return;
    }
    const A = arte[pr.tipo] ?? arte.P, k = Math.min(1, pr.t / PASOS_APARICION), esc = 0.35 + 0.65 * (1 - (1 - k) * (1 - k));
    const bob = reducidos ? 0 : Math.sin(pr.t * 0.12) * 0.8;
    const px = Math.round(x * E), py = Math.round((y + bob) * E);
    pixeles();
    // Halo del color del premio (pulsa) y anillo de rareza para los raros, épicos y legendarios.
    ctx.globalAlpha = (0.45 + 0.2 * Math.sin(pr.t * 0.2)) * k;
    ctx.drawImage(A.halo, px - A.halo.width / 2, py - A.halo.height / 2);
    const R = d.rareza;
    if (R === 'raro' || R === 'epico' || R === 'legendario') {
      ctx.globalAlpha = 0.7 * k; ctx.strokeStyle = RAREZAS[R].color; ctx.lineWidth = E;
      const a0 = pr.t * 0.06;
      for (let i = 0; i < 3; i++) { ctx.beginPath(); ctx.arc(px, py, 11 * E, a0 + i * 2.094, a0 + i * 2.094 + 1.2); ctx.stroke(); }
    }
    ctx.globalAlpha = 1;
    const w = Math.round(A.icono.width * esc), h = Math.round(A.icono.height * esc), fg = (pr.t + pr.id * 31) % 150;
    const icono = A.giro && k === 1 && !reducidos && fg < A.giro.length * 4 ? A.giro[fg >> 2] : A.icono;
    const borde = conContorno(icono, E);
    ctx.drawImage(borde, px - (w >> 1) - E, py - (h >> 1) - E, w + E * 2, h + E * 2);
    // Destello periódico: el ícono se ilumina un instante y aparece un brillo de cuatro puntas en una esquina.
    const fase = (pr.t + pr.id * 17) % 90;
    if (k === 1 && fase < 8) {
      ctx.globalAlpha = (reducidos ? 0.25 : 0.55) * (1 - fase / 8);
      ctx.drawImage(A.blanco, px - (w >> 1), py - (h >> 1), w, h);
      ctx.globalAlpha = 1 - fase / 8; ctx.fillStyle = '#ffffff';
      const sx = px + 5 * E, sy = py - 6 * E, l = (3 - Math.abs(fase - 3) * 0.5) * E;
      ctx.fillRect(sx - l, sy, l * 2 + 1, 1 * E / 2 + 1); ctx.fillRect(sx, sy - l, 1 * E / 2 + 1, l * 2 + 1);
    }
    ctx.globalAlpha = 1;
    logico();
    if (pr.estado === 'atraccion' && P && !P.config.bloqueado) P.emitir('estelaPremio', x, y, { colores: [d.color, '#ffffff'] });
  }

  /** Sucesos nuevos de la simulación → efectos (cada uno una sola vez, aunque el cuadro llegue tarde o haya varios pasos por cuadro). */
  function sucesos(j) {
    for (const s of j.sucesos ?? []) {
      if (s.n <= ultimoN) continue;
      ultimoN = s.n;
      if (!P) continue;
      const d = PREMIOS[s.id], col = d?.color ?? '#ffffff', p = j.jugador;
      switch (s.tipo) {
        case 'generado': P.emitir('anillo', s.x, s.y, { colores: [col], escala: 0.7 }); break;
        case 'recogido':
          if (HE) animar(HE, 'recogida', s.x, s.y, { alfa: reducidos ? 0.4 : 0.75, mezcla: 'lighter' }); // aditiva: no tapa al avión ni a las balas
          P.emitir('doradas', s.x, s.y, { colores: [col, '#ffffff', '#ffe14a'] });
          P.emitir('anillo', s.x, s.y, { colores: [col] });
          P.luz(s.x, s.y, 22, 'dorada', 14, 0.7);
          if (d) rotulos.push({ texto: d.nombre, color: col, x: s.x, y: s.y - 10, t: 0 });
          break;
        case 'activado':
          P.emitir('anillo', p.x, p.y, { colores: [col], escala: 1.4 });
          if (s.id === 'S' && hojas.S) animar(hojas.S, 'activacion', p.x, p.y, { sigue: p, alfa: reducidos ? 0.3 : 0.55, mezcla: 'lighter' });
          if (s.id === 'T') P.emitir('ondaAzul', p.x, p.y, { escala: 1.6 });
          if (s.id === 'L') P.emitir('destelloVioleta', p.x, p.y - 6);
          if (s.id === 'U' || s.id === 'D') P.emitir('brillos', p.x, p.y, { cantidad: 3 });
          if (s.id === 'LH') { P.emitir('doradas', p.x, p.y, { cantidad: 24 }); P.luz(p.x, p.y, 50, 'dorada', 30, 1); }
          break;
        case 'renovado': P.emitir('brillos', p.x, p.y, { cantidad: 2 }); break;
        case 'expirado':
          if (s.motivo === 'impacto') { P.emitir('chispasEnergia', p.x, p.y, { cantidad: 10 }); P.emitir('anillo', p.x, p.y, { colores: ['#5cc8ff'], escala: 1.8 }); P.luz(p.x, p.y, 26, 'azul', 12, 0.8); }
          else if (s.motivo === 'tiempo') P.emitir('anillo', p.x, p.y, { colores: ['#8a93a3'], escala: 0.9 });
          break;
        case 'superbomba':
          P.emitir('ondaExpansiva', s.x, s.y, { escala: 3 }); P.emitir('anillo', s.x, s.y, { colores: ['#ffffff'], escala: 4 });
          P.luz(s.x, s.y, 120, 'blanca', 24, 1); P.sacudir(2.2); destelloBomba = reducidos ? 0 : 10;
          break;
        case 'sorpresa':
          if (hojas['?']) animar(hojas['?'], 'revelar', p.x, p.y - 4, { sigue: p, alfa: reducidos ? 0.4 : 0.75, mezcla: 'lighter' });
          rotulos.push({ texto: '¡' + d.nombre + '!', color: '#ffe14a', x: p.x, y: p.y - 18, t: 0 });
          break;
        case 'recompensa': P.emitir('doradas', p.x, p.y); break;
      }
    }
  }

  /** Efectos sobre el jugador según los efectos activos (antes de las balas: no las tapan). */
  function jugador(j, nuevoPaso) {
    const p = j.jugador, m = j.mods;
    if (!m || p.muerto) return;
    if (!mejorado) { // modo clásico: solo la burbuja del escudo, como un círculo de un píxel
      if (m.escudo && Math.floor(j.t / 4) % 4) { ctx.strokeStyle = '#5cc8ff'; ctx.lineWidth = 1; ctx.beginPath(); ctx.arc(Math.round(ix(p)) + 0.5, Math.round(iy(p)) + 0.5, 11, 0, Math.PI * 2); ctx.stroke(); }
      return;
    }
    const x = ix(p), y = iy(p), px = Math.round(x * E), py = Math.round(y * E), t = j.t;
    pixeles();
    if (m.iman) { // radio del imán: un círculo punteado muy tenue
      ctx.globalAlpha = 0.24; ctx.strokeStyle = '#ff8a7a'; ctx.lineWidth = 1; ctx.setLineDash([3 * E, 4 * E]); ctx.lineDashOffset = -t * 0.5;
      ctx.beginPath(); ctx.arc(px, py, m.iman * E, 0, Math.PI * 2); ctx.stroke(); ctx.setLineDash([]);
    }
    if (p.super) { ctx.globalAlpha = 0.5 + 0.3 * Math.sin(t * 0.3); ctx.drawImage(aura, px - aura.width / 2, py - aura.height / 2); }
    if (m.escudo) {
      const a = j.activos.find(e => e.id === 'S'), avisa = a && a.restante < 120;
      ctx.globalAlpha = (avisa ? 0.35 + 0.35 * (Math.sin(t * 0.35) * 0.5 + 0.5) : 0.75 + 0.15 * Math.sin(t * 0.15)) * (p.inv && !avisa ? 0.8 : 1);
      ctx.drawImage(burbuja, px - burbuja.width / 2, py - burbuja.height / 2);
    }
    ctx.globalAlpha = 1;
    logico();
    if (nuevoPaso && P) {
      if (m.velJugador > 1 && t % 2 === 0) P.emitir('estelaPremio', x, y + 8, { colores: ['#9cc0ff', '#2f6bff'] });
      if (m.potenciaMax && t % 9 === 0) P.emitir('estelaPremio', x + ((t * 7) % 13) - 6, y, { colores: ['#ff3df0', '#ffffff'] });
    }
  }
  /** Tinte del tiempo lento sobre el mundo (muy suave; las balas se dibujan encima). */
  function tinte(j) {
    if (!j.mods || j.mods.lento >= 1) return;
    ctx.fillStyle = reducidos ? 'rgba(90,120,190,0.06)' : 'rgba(90,120,190,0.12)';
    ctx.fillRect(0, 0, ANCHO, 320);
  }
  /** Animaciones de hoja y rótulos (se avanzan con los pasos de simulación: se detienen en pausa). */
  function animaciones(pasos) {
    pixeles();
    for (let i = anims.length - 1; i >= 0; i--) {
      const a = anims[i], k = Math.floor(a.t / a.ppc);
      if (k >= a.lienzos.length) { anims.splice(i, 1); continue; }
      const L = a.lienzos[k], x = a.sigue ? ix(a.sigue) : a.x, y = a.sigue ? iy(a.sigue) : a.y;
      ctx.globalAlpha = a.alfa;
      if (a.mezcla) ctx.globalCompositeOperation = a.mezcla;
      ctx.drawImage(L, Math.round(x * E - L.width / 2), Math.round(y * E - L.height / 2));
      ctx.globalCompositeOperation = 'source-over';
      a.t += pasos;
    }
    ctx.globalAlpha = 1;
    logico();
    for (let i = rotulos.length - 1; i >= 0; i--) {
      const r = rotulos[i];
      if (r.t > 50) { rotulos.splice(i, 1); continue; }
      ctx.globalAlpha = Math.min(1, (50 - r.t) / 15);
      texto(ctx, r.texto, Math.max(30, Math.min(ANCHO - 30, r.x)), r.y - r.t * 0.3, r.color, { alinear: 'centro' });
      r.t += pasos;
    }
    ctx.globalAlpha = 1;
  }
  /** Destello de la superbomba (pantalla completa, tenue y breve; nada con efectos reducidos). */
  function destellos(pasos) {
    if (!destelloBomba) return;
    ctx.fillStyle = `rgba(255,255,240,${(destelloBomba / 10) * 0.35})`;
    ctx.fillRect(0, 0, ANCHO, 320);
    destelloBomba = Math.max(0, destelloBomba - pasos);
  }

  /** HUD de efectos activos: arriba a la izquierda, debajo de la barra de puntos (no tapa la barra del jefe, que empieza en x = 40). */
  function hud(j) {
    const L = j.activos;
    if (!L?.length) return;
    let y = 11;
    for (const a of L.slice(-8)) {
      const d = PREMIOS[a.id], avisa = a.restante <= 120, seg = Math.ceil(a.restante / 60);
      ctx.globalAlpha = avisa ? 0.55 + 0.45 * (Math.sin(j.t * 0.3) * 0.5 + 0.5) : 1;
      ctx.fillStyle = 'rgba(0,0,0,0.45)'; ctx.fillRect(1, y - 1, 37, 10);
      if (arte[a.id]?.mini) { pixeles(); ctx.drawImage(arte[a.id].mini, 2 * E, y * E); logico(); }
      else { ctx.fillStyle = d.color; ctx.fillRect(2, y, 8, 8); texto(ctx, d.letra[0], 6, y + 1, '#16161c', { alinear: 'centro', sombra: false }); }
      const extra = a.modificadores.puntos > 1 ? 'X' + a.modificadores.puntos : a.modificadores.escudo ? '' : '';
      texto(ctx, (extra ? extra + ' ' : '') + seg + 'S', 12, y, avisa ? '#ffb0a0' : '#ffffff', { sombra: false });
      if (a.modificadores.escudo) for (let i = 0; i < a.modificadores.escudo; i++) { ctx.fillStyle = '#5cc8ff'; ctx.fillRect(33 - i * 3, y, 2, 4); }
      ctx.fillStyle = 'rgba(255,255,255,0.2)'; ctx.fillRect(12, y + 6, 24, 2);
      ctx.fillStyle = avisa ? '#ff8a7a' : d.color; ctx.fillRect(12, y + 6, Math.max(1, Math.round(24 * a.restante / a.duracion)), 2);
      y += 11;
    }
    ctx.globalAlpha = 1;
  }

  /** Para el laboratorio: lo que hay en curso (para ver que no se acumula). */
  const estadisticas = () => ({ animaciones: anims.length, rotulos: rotulos.length, ultimoSuceso: ultimoN });
  return { premio, sucesos, jugador, tinte, animaciones, destellos, hud, arte, iconoProcedural, estadisticas };
}
