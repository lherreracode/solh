// Etapa 5: los 12 enemigos de superficie en el modo mejorado (estados, torretas, daño, restos), los estados del submarino y partidas reales.
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie } from '/apps/piloto/piloto/sprites.js';
import { paso, crearJuego } from '/apps/piloto/piloto/mundo.js';
import { SUPERFICIE } from '/apps/piloto/piloto/superficie.js';
import { escena, cargarMascota } from '/pruebas/comun.js';
const mascota = await cargarMascota();
const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const hojas = { lh: await cargarHoja(base('player/lh-classic/')), escolta: await cargarHoja(base('escorts/'), 'escort.png'), cazas: await cargarCazas(base('enemies/fighters/')), bombarderos: await cargarBombarderos(base('enemies/bombers/')), superficie: await cargarSuperficie(base('enemies/')) };
const capturas = {}, informe = [];
const W = 100, Z = 2;
function hojaDe(filas, cols, titulo) {
  const c = document.createElement('canvas'); c.width = cols.length * (W * Z + 6) + 130; c.height = filas * (W * Z + 6) + 24;
  const g = c.getContext('2d'); g.fillStyle = '#222'; g.fillRect(0, 0, c.width, c.height); g.imageSmoothingEnabled = false;
  g.fillStyle = '#fff'; g.font = '13px sans-serif'; cols.forEach((e, i) => g.fillText(e, 134 + i * (W * Z + 6), 16));
  return { c, g, celda: (fila, col, src, cx, cy) => g.drawImage(src, Math.round(cx * 2) - W / 2, Math.round(cy * 2) - W / 2, W, W, 130 + col * (W * Z + 6), 24 + fila * (W * Z + 6), W * Z, W * Z), rotulo: (fila, a, b) => { g.fillStyle = '#fff'; g.fillText(a, 4, 44 + fila * (W * Z + 6)); g.fillText(b, 4, 62 + fila * (W * Z + 6)); } };
}
function enemigoDe(tipo, x, y) {
  const S = SUPERFICIE[tipo];
  return { tipo, sup: S, w: S.w, h: S.h, hp: S.hp, hpMax: S.hp, t: 0, flash: 0, aviso: 0, fuegoT: 1e9, x, y, px: x, py: y, x0: x, y0: y, ruta: 'superficie', rumbo: Math.PI / 2, angs: S.torretas.map(() => Math.PI / 2), disparoT: 0, rondas: 0, ...(S.movimiento.tipo === 'submarino' ? { sub: { estado: 'superficie', t: 0 } } : {}) };
}
function lienzo() { const c = document.createElement('canvas'); c.width = 480; c.height = 640; const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false; return { c, pintor: crearPintor(ctx, { mascota, escala: 2, hojas }) }; }
function partidaVacia(n) { const j = escena(n, { pasos: 20, fuego: () => false, potencia: 1, escoltas: 0 }); j.dios = true; j.enemigos = []; j.balasEnemigas = []; j.mapa.eventos = []; j.cartelT = 0; j.jugador.x = 220; j.jugador.y = 310; return j; }

const estados = ['normal', 'torreta al jugador', 'disparo', 'daño 60%', 'humo 40%', 'crítico 15%', 'aviso', 'restos (t=12)', 'restos (t=90)'];
const H = hojaDe(12, estados);
for (const [fila, tipo] of Object.keys(SUPERFICIE).entries()) {
  const S = SUPERFICIE[tipo], naval = S.categoria === 'agua';
  H.rotulo(fila, `${S.id} ${S.nombre}`.slice(0, 18), S.hoja ? 'lámina' : 'procedural');
  for (const [col, est] of estados.entries()) {
    const { c, pintor } = lienzo(), j = partidaVacia(naval ? 1 : 13);
    const e = enemigoDe(tipo, 120, 220);
    if (est.startsWith('restos')) j.restos.push({ tipo, x: 120, y: 220, px: 120, py: 220, t: est.includes('90') ? 90 : 12, naval, angs: e.angs, rumbo: e.rumbo, w: e.w, h: e.h });
    else j.enemigos.push(e);
    if (est === 'torreta al jugador') e.angs = e.angs.map(() => Math.atan2(300 - 220, 200 - 120));
    if (est === 'disparo') e.disparoT = 6;
    const pct = { 'daño 60%': 0.6, 'humo 40%': 0.4, 'crítico 15%': 0.15 }[est];
    if (pct) e.hp = Math.max(1, Math.round(e.hpMax * pct));
    if (est === 'aviso') e.aviso = 6;
    for (let i = 0; i < 24; i++) { e.t++; if (est === 'disparo') e.disparoT = 6; pintor.partida(j, { record: 0, alfa: 1, pasos: 1 }); }
    H.celda(fila, col, c, 120, 220 + (S.h > 30 ? 6 : 0));
  }
}
capturas['etapa5-modelos'] = H.c.toDataURL();

// Submarino: los estados de su máquina, en el mar.
const estSub = [['sumergido', 50], ['preparando', 20], ['preparando', 65], ['emergiendo', 10], ['emergiendo', 30], ['superficie', 10], ['atacando', 30], ['sumergiendose', 20]];
const HS = hojaDe(1, estSub.map(([s, t]) => `${s} ${t}`));
HS.rotulo(0, 'N-04 Submarino', 'estados');
estSub.forEach(([estado, t], col) => {
  const { c, pintor } = lienzo(), j = partidaVacia(1), e = enemigoDe("submarino", 120, 220);
  e.sub = { estado, t }; j.enemigos.push(e);
  for (let i = 0; i < 3; i++) pintor.partida(j, { record: 0, alfa: 1, pasos: 1 });
  HS.celda(0, col, c, 120, 220);
});
capturas['etapa5-submarino'] = HS.c.toDataURL();

// Partidas reales: un nivel por capítulo, piloto invulnerable que dispara; captura cuando hay varios enemigos de superficie a la vista.
for (const n of [3, 9, 13, 19]) {
  const { c, pintor } = lienzo(), j = crearJuego({ nivel: n, semilla: 11 }); j.dios = true;
  let hecha = false;
  for (let i = 0; i < 60 * 120 && !hecha; i++) {
    paso(j, { fuego: i % 4 < 2, izq: i % 400 < 200, der: i % 400 >= 200 });
    pintor.partida(j, { record: 0, alfa: 1, pasos: 1 });
    const vistos = j.enemigos.filter(e => e.sup && e.y > 30 && e.y < 260);
    if (vistos.length >= (n === 3 ? 1 : 2) && (j.restos.length || n >= 19 || n === 3) && i > 600 && (n !== 3 || vistos.some(e => e.tipo !== 'lancha'))) { capturas[`etapa5-partida-n${n}`] = c.toDataURL(); hecha = true; informe.push(`nivel ${n}: ${vistos.map(e => e.tipo).join(', ')}; restos ${j.restos.length}`); }
  }
  if (!hecha) informe.push(`nivel ${n}: sin escena con 2 enemigos de superficie`);
}
await fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas, informe: informe.join('\n') || 'ok' }) });
