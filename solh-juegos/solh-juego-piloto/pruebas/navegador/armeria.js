// Armería de LH Piloto (etapa 6): herramienta SOLO de desarrollo. No está en ui/ ni en el .deb ni en la interfaz del juego.
//   Manual:      node pruebas/navegador.mjs servir   → abrir http://127.0.0.1:8787/pruebas/armeria.html
//   Automático:  node pruebas/navegador.mjs armeria auto   → capturas de cada familia, demostración de patrones, estrés, preview.png y animations.json
// Manual: elegir arma o nivel de potencia, cambiar sus parámetros (temporalmente), ver cajas de choque y bocas, lanzar patrones y familias enemigas,
// generar blancos, medir rendimiento, reiniciar con una semilla. Teclas: flechas para volar, espacio para disparar, X rizo, B superarma.
import { crearJuego, paso, crearEnemigo } from '/apps/piloto/piloto/mundo.js';
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie } from '/apps/piloto/piloto/sprites.js';
import { ARMAS, PROYECTILES, PATRONES, PATRONES_PEDIDOS, POTENCIAS, NOMBRES_POTENCIA, gruposDe } from '/apps/piloto/piloto/armas.js';
import { lanzarPatron, emitirEnemigo, nuevaBala, contar } from '/apps/piloto/piloto/proyectiles.js';
import { crearDibujoProyectiles } from '/apps/piloto/piloto/dibujoProyectiles.js';
import { cargarMascota } from '/pruebas/comun.js';

const auto = location.search.includes('auto');
const mascota = await cargarMascota();
const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const hojas = { lh: await cargarHoja(base('player/lh-classic/')), escolta: await cargarHoja(base('escorts/'), 'escort.png'), cazas: await cargarCazas(base('enemies/fighters/')), bombarderos: await cargarBombarderos(base('enemies/bombers/')), superficie: await cargarSuperficie(base('enemies/')) };
const E = 2, Q = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false, especial: false };
const ENEMIGAS = Object.keys(PROYECTILES).filter(k => PROYECTILES[k].propietario === 'enemigo');

function partida({ armas = {}, nivel = 1, semilla = 7, dios = true } = {}) {
  const j = crearJuego({ nivel, semilla, armas });
  j.mapa.eventos = []; j.idxEvento = 0; j.cartelT = 0; j.dios = dios; j.jugador.inv = 0;
  j.jugador.x = 120; j.jugador.y = 280;
  return j;
}
function blancos(j, xs = [70, 120, 170], y = 90, hp = 999) {
  return xs.map(x => { const e = crearEnemigo(j, 'elite', { x, y, ruta: 'quieto', fase: 0 }); e.fuegoT = 1e9; e.hp = e.hpMax = hp; return e; });
}
function lienzo(escala = E, altoContraste = false) {
  const c = document.createElement('canvas'); c.width = 240 * escala; c.height = 320 * escala;
  const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false;
  return { c, ctx, pintor: crearPintor(ctx, { mascota, escala, hojas, altoContraste }) };
}
/** Cajas de choque (rojo enemigos, amarillo/magenta proyectiles, verde el avión) y bocas de las armas (celeste). */
function dibujarCajas(ctx, j, esc = E) {
  ctx.save(); ctx.setTransform(esc, 0, 0, esc, 0, 0); ctx.lineWidth = 1 / esc;
  const rect = (x, y, w, h, c) => { ctx.strokeStyle = c; ctx.strokeRect(x - w / 2, y - h / 2, w, h); };
  const p = j.jugador;
  rect(p.x, p.y, 4, 4, '#3cff6a');
  for (const e of j.escoltas) if (e.estado !== 'destruida') rect(e.x, e.y, e.w, e.h, '#3cff6a');
  for (const e of j.enemigos) rect(e.x, e.y, e.w, e.h, '#ff4040');
  if (j.jefe) rect(j.jefe.x, j.jefe.y, j.jefe.w, j.jefe.h, '#ff4040');
  for (const [L, c] of [[j.balas, '#ffe04a'], [j.balasEnemigas, '#ff4fd8']]) for (const b of L) {
    const d = PROYECTILES[b.tipo] ?? PROYECTILES.circular;
    if (d.haz) { if (b.estado === 'activo') { const al = d.propietario === 'aliado'; rect(b.x, al ? b.y / 2 : (b.y + 320) / 2, d.haz.ancho, al ? b.y : 320 - b.y, c); } continue; }
    rect(b.x, b.y, b.w || d.caja.w, b.h || d.caja.h, c);
  }
  ctx.fillStyle = '#4ae0ff';
  for (const g of gruposDe(j.armas, j.potencia)) for (const bo of g.bocas ?? ARMAS[g.arma].bocas) ctx.fillRect(p.x + bo.dx - 0.5, p.y + bo.dy - 0.5, 1, 1);
  ctx.restore();
}
/** Grilla de capturas con rótulos. */
function grilla(celdas, cols, escala = 0.5, titulo = '') {
  const w = 480 * escala, h = 640 * escala, filas = Math.ceil(celdas.length / cols);
  const c = document.createElement('canvas'); c.width = cols * (w + 6) + 6; c.height = filas * (h + 22) + 28;
  const g = c.getContext('2d'); g.fillStyle = '#1a1c22'; g.fillRect(0, 0, c.width, c.height); g.imageSmoothingEnabled = false;
  g.fillStyle = '#fff'; g.font = 'bold 14px sans-serif'; g.fillText(titulo, 8, 18);
  celdas.forEach(({ lz, rotulo }, i) => {
    const x = 6 + (i % cols) * (w + 6), y = 28 + Math.floor(i / cols) * (h + 22);
    g.drawImage(lz, x, y, w, h); g.fillStyle = '#dde3ee'; g.font = '12px sans-serif'; g.fillText(rotulo, x + 2, y + h + 15);
  });
  return c.toDataURL();
}
const copia = c => { const o = document.createElement('canvas'); o.width = c.width; o.height = c.height; o.getContext('2d').drawImage(c, 0, 0); return o; };
const correr = (j, L, n, entrada = Q, cada = null) => { for (let i = 0; i < n; i++) { paso(j, typeof entrada === 'function' ? entrada(i) : entrada); L.pintor.partida(j, { alfa: 1, pasos: 1 }); cada?.(i); } };

// ---------------------------------------------------------------- automático

async function automatico() {
  const capturas = {}, informe = [], archivos = {};

  // 1. Armas del jugador: las 10 familias, con tres blancos de prueba.
  const celdasA = [];
  for (const id of Object.keys(ARMAS)) {
    const L = lienzo(), j = partida({ armas: id === 'superarma' ? { superarma: true, cargasSuper: 1 } : { arma: id } });
    blancos(j);
    const pasos = { laser: 34, misiles: 48, canon: 40, pulsos: 45, superarma: 70 }[id] ?? 38;
    correr(j, L, pasos, i => ({ ...Q, fuego: id !== 'superarma', especial: id === 'superarma' && i === 0, izq: id === 'misiles' && i < 10 }));
    celdasA.push({ lz: copia(L.c), rotulo: ARMAS[id].nombre });
  }
  capturas['etapa6-armas-jugador'] = grilla(celdasA, 5, 0.5, 'Etapa 6 — armas del jugador (configuración de desarrollo, modo mejorado)');

  // 2. Niveles de potencia: los 4 originales y los 8 de la configuración ampliada.
  const celdasP = [];
  for (const [conf, tabla] of Object.entries(POTENCIAS)) tabla.forEach((_, k) => {
    const L = lienzo(), j = partida({ armas: { potencia: conf } });
    j.potencia = k + 1; blancos(j);
    correr(j, L, 44, { ...Q, fuego: true });
    celdasP.push({ lz: copia(L.c), rotulo: `${conf} ${k + 1}: ${NOMBRES_POTENCIA[conf][k]}` });
  });
  capturas['etapa6-potencias'] = grilla(celdasP, 6, 0.5, 'Niveles de potencia: originales (1.0, por omisión) y configuración ampliada de 8');

  // 3. Proyectiles enemigos: las 11 familias (el láser en aviso y activo).
  const celdasE = [];
  for (const tipo of ENEMIGAS) for (const fase of PROYECTILES[tipo].haz ? ['aviso', 'activo'] : ['']) {
    const L = lienzo(), j = partida();
    j.jugador.x = 60;
    const D = PROYECTILES[tipo];
    for (let k = 0; k < 3; k++) {
      const b = emitirEnemigo(j, 90 + k * 30, 40 + k * 10, D.haz ? Math.PI / 2 : Math.atan2(240, (k - 1) * 40), D.vel || 1.5, tipo);
      if (b && tipo === 'perseguidor') b.vy = Math.abs(b.vy);
    }
    correr(j, L, D.haz ? (fase === 'aviso' ? 25 : D.haz.carga + 8) : tipo === 'fragmentada' ? 70 : 60);
    celdasE.push({ lz: copia(L.c), rotulo: D.nombre + (fase ? ` (${fase})` : '') });
  }
  capturas['etapa6-proyectiles-enemigos'] = grilla(celdasE, 6, 0.5, 'Proyectiles enemigos: 11 familias (forma, tamaño y animación propios)');

  // 4. Patrones: los 14 del pedido, con las trayectorias marcadas.
  const celdasT = [];
  for (const nombre of PATRONES_PEDIDOS) {
    const L = lienzo(), j = partida(), rastro = document.createElement('canvas');
    rastro.width = 480; rastro.height = 640;
    const g = rastro.getContext('2d');
    lanzarPatron(j, nombre, { x: 120, y: 60 });
    correr(j, L, 95, Q, () => { g.fillStyle = 'rgba(255,255,255,0.35)'; for (const b of j.balasEnemigas) g.fillRect(Math.round(b.x * 2), Math.round(b.y * 2), 2, 2); });
    const lz = copia(L.c); lz.getContext('2d').drawImage(rastro, 0, 0);
    celdasT.push({ lz, rotulo: nombre });
  }
  capturas['etapa6-patrones'] = grilla(celdasT, 7, 0.5, 'Patrones de disparo (14): estado a los 95 pasos y trayectorias');

  // 5. Contraste sobre los cuatro escenarios, normal y con la opción de alto contraste.
  const celdasC = [];
  for (const nivel of [1, 6, 11, 16]) for (const alto of [false, true]) {
    const L = lienzo(E, alto), j = partida({ nivel });
    j.scroll = 400; j.scrollPrev = 400;
    const tipos = ['circular', 'rapida', 'energia', 'pesada', 'misilEnemigo', 'mina', 'cohete', 'fragmentada'];
    tipos.forEach((t, k) => emitirEnemigo(j, 30 + k * 26, 90 + (k % 3) * 30, Math.PI / 2, 0.01, t));
    for (let k = 0; k < 6; k++) emitirEnemigo(j, 60 + k * 24, 190, Math.PI / 2, 0.01, 'circular', ['rapida', 'energia', 'pesada', null, null, null][k]);
    correr(j, L, 30, i => ({ ...Q, fuego: i < 12 }));
    celdasC.push({ lz: copia(L.c), rotulo: `nivel ${nivel} ${alto ? 'alto contraste' : 'normal'}` });
  }
  capturas['etapa6-contraste'] = grilla(celdasC, 8, 0.5, 'Visibilidad sobre mar, selva, desierto y noche (normal / alto contraste)');

  // 6. Cajas de choque y bocas: las cajas no incluyen brillos ni estelas.
  {
    const celdasH = [];
    for (const id of ['simple', 'canon', 'plasma', 'pulsos', 'misiles', 'laser']) {
      const L = lienzo(), j = partida({ armas: { arma: id } });
      blancos(j);
      ['circular', 'rapida', 'pesada', 'energia', 'mina', 'cohete'].forEach((t, k) => emitirEnemigo(j, 30 + k * 36, 150, Math.PI / 2, 0.02, t));
      correr(j, L, id === 'laser' ? 32 : 30, { ...Q, fuego: true });
      dibujarCajas(L.ctx, j);
      celdasH.push({ lz: copia(L.c), rotulo: ARMAS[id].nombre + ' + cajas' });
    }
    capturas['etapa6-cajas'] = grilla(celdasH, 6, 0.5, 'Cajas de choque (amarillo aliados, magenta enemigos, rojo aviones, verde LH) y bocas (celeste)');
  }

  // 7. Modo clásico (240×320): las familias nuevas también se ven.
  {
    const celdasK = [];
    for (const id of ['simple', 'plasma', 'laser', 'misiles']) {
      const L = lienzo(1), j = partida({ armas: { arma: id } });
      blancos(j);
      ['circular', 'rapida', 'energia', 'mina', 'perseguidor', 'onda'].forEach((t, k) => emitirEnemigo(j, 30 + k * 36, 150, Math.PI / 2, 0.3, t));
      correr(j, L, 34, { ...Q, fuego: true });
      celdasK.push({ lz: copia(L.c), rotulo: 'clásico: ' + ARMAS[id].nombre });
    }
    capturas['etapa6-clasico'] = grilla(celdasK, 4, 1, 'Modo clásico 240×320 (las balas de la 1.0 se ven igual que siempre)');
  }

  // 8. preview.png y animations.json de ui/piloto/sprites/weapons/ (sprites procedurales: no hay lámina de armas).
  {
    const tmp = document.createElement('canvas').getContext('2d');
    const DP = crearDibujoProyectiles({ ctx: tmp, E, D: v => Math.round(v * E), ix: b => b.x, iy: b => b.y, pixeles() {}, logico() {}, P: null });
    const filas = [...DP.sprites.entries()].filter(([, cs]) => cs[0].width > 1);
    const c = document.createElement('canvas'); c.width = 520; c.height = 30 + filas.length * 44;
    const g = c.getContext('2d'); g.fillStyle = '#2a2d36'; g.fillRect(0, 0, c.width, c.height); g.imageSmoothingEnabled = false;
    g.fillStyle = '#fff'; g.font = 'bold 13px sans-serif'; g.fillText('Proyectiles procedurales (provisorios) — escala 2× del modo mejorado, ampliados ×2', 8, 18);
    filas.forEach(([id, cs], i) => {
      g.fillStyle = '#dde3ee'; g.font = '12px sans-serif'; g.fillText(id.startsWith('c:') ? `circular con aspecto ${id.slice(2)}` : `${id} — ${PROYECTILES[id].nombre}`, 8, 50 + i * 44);
      cs.forEach((s, k) => g.drawImage(s, 230 + k * 70, 30 + i * 44, s.width * 2, s.height * 2));
    });
    archivos['ui/piloto/sprites/weapons/preview.png'] = c.toDataURL();
    const anim = { version: 1, nota: 'No hay lámina de armas: todos los proyectiles son procedurales (dibujoProyectiles.js) y se generan una sola vez al crear el pintor. Este archivo describe esas animaciones para reemplazarlas cuando llegue la lámina.', escalaMejorado: E, proyectiles: {} };
    for (const [id, d] of Object.entries(PROYECTILES)) {
      const cs = DP.sprites.get(id);
      anim.proyectiles[id] = { nombre: d.nombre, propietario: d.propietario, forma: d.forma, color: d.color, celda: d.celda, caja: d.caja, origen: 'procedural', cuadros: d.haz || d.crece ? 'al vuelo' : cs.length, pasosPorCuadro: d.forma === 'rombo' ? 4 : d.forma === 'mina' ? 16 : d.fragmenta ? '8 → 2 antes de partirse' : 4, gira: !['bola', 'bolaGrande', 'mina', 'rombo'].includes(d.forma), ancla: 'centro', estela: d.estela ?? null, haz: d.haz ?? null, crece: d.crece ?? null };
    }
    archivos['ui/piloto/sprites/weapons/animations.json'] = JSON.stringify(anim, null, 2) + '\n';
    capturas['etapa6-sprites'] = c.toDataURL();
  }

  // 8b. Costo de dibujo por familia: 300 proyectiles quietos de una sola familia (ms por cuadro, sin contar el resto del cuadro).
  {
    const fila = [];
    const medir = (prep) => { const L = lienzo(), j = partida({ armas: { maxBalasEnemigas: 1200 } }); prep(j); for (let i = 0; i < 20; i++) L.pintor.partida(j, { alfa: 1, pasos: 0 }); L.ctx.getImageData(0, 0, 1, 1); const t0 = performance.now(); for (let i = 0; i < 60; i++) { L.pintor.partida(j, { alfa: 1, pasos: 0 }); L.ctx.getImageData(0, 0, 1, 1); } return (performance.now() - t0) / 60; };
    const vacio = medir(() => {});
    fila.push(`cuadro sin proyectiles ${vacio.toFixed(2)} ms`);
    for (const t of [...Object.keys(PROYECTILES), 'c:rapida', 'c:energia', 'c:pesada']) {
      const ms = medir(j => { for (let k = 0; k < 300; k++) { const tipo = t.startsWith('c:') ? 'circular' : t, x = 10 + (k % 20) * 11, y = 20 + Math.floor(k / 20) * 18; const b = PROYECTILES[tipo].propietario === 'aliado' ? nuevaBala(j, j.balas, tipo, x, y, 0.3, -2) : emitirEnemigo(j, x, y, 1.2, 1.5, tipo, t.startsWith('c:') ? t.slice(2) : null); if (b && PROYECTILES[tipo].haz) b.estado = 'activo'; } });
      fila.push(`${t} ${(ms - vacio).toFixed(2)}`);
    }
    informe.push('dibujo de 300 proyectiles por familia (ms por cuadro, descontado el cuadro vacío): ' + fila.join(' · '));
  }

  // 9. Estrés: 100, 250, 500 y 1000 proyectiles simultáneos (70 % enemigos de varias familias, 30 % aliados), 10 blancos y partículas.
  const estres = { fecha: new Date().toISOString(), navegador: navigator.userAgent, escala: E, casos: [] };
  let s = 12345; const rnd = () => ((s = (s * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
  const famE = ['circular', 'energia', 'rapida', 'pesada', 'misilEnemigo', 'circular', 'onda'], famA = ['ametralladora', 'plasma', 'canon', 'pulso', 'ametralladora'];
  { const t0 = performance.now(); for (let i = 0; i < 5; i++) lienzo(); informe.push(`crear el pintor (incluye generar todos los sprites de proyectiles): ${((performance.now() - t0) / 5).toFixed(1)} ms`); }
  for (const N of [0, 100, 250, 500, 1000]) {
    const L = lienzo(), j = partida({ armas: { maxBalasEnemigas: 1200, arma: 'abanico' } });
    blancos(j, [30, 60, 90, 120, 150, 180, 210], 40, 1e9); blancos(j, [45, 105, 165], 70, 1e9);
    const nE = Math.round(N * 0.7), nA = N - nE, sim = [], dib = [], activos = [], part = [];
    const heap0 = performance.memory?.usedJSHeapSize ?? 0;
    for (let i = 0; i < 420; i++) {
      let k = 0;
      while (j.balasEnemigas.length < nE && k++ < 200) { const t = famE[(rnd() * famE.length) | 0]; emitirEnemigo(j, 10 + rnd() * 220, 10 + rnd() * 120, Math.PI * (0.2 + rnd() * 0.6), 0.6 + rnd() * 1.4, t); }
      k = 0;
      while (j.balas.length < nA && k++ < 200) { const t = famA[(rnd() * famA.length) | 0], v = PROYECTILES[t].vel; nuevaBala(j, j.balas, t, 10 + rnd() * 220, 200 + rnd() * 110, (rnd() - 0.5) * 0.6, -v); }
      const t0 = performance.now();
      paso(j, { ...Q, fuego: true, izq: i % 120 < 60, der: i % 120 >= 60 });
      const t1 = performance.now();
      L.pintor.partida(j, { alfa: 1, pasos: 1 });
      L.ctx.getImageData(0, 0, 1, 1); // fuerza el rasterizado de este cuadro (si no, Chromium lo acumula y aparecen picos falsos cada pocos cuadros)
      const t2 = performance.now();
      if (i >= 120) { sim.push(t1 - t0); dib.push(t2 - t1); activos.push(j.balas.length + j.balasEnemigas.length); part.push(L.pintor.particulas); }
    }
    const heap1 = performance.memory?.usedJSHeapSize ?? 0, c = contar(j);
    const est = a => { if (!a.length) return null; const o = [...a].sort((x, y) => x - y), q = f => +o[Math.min(o.length - 1, Math.floor(o.length * f))].toFixed(3); return { prom: +(a.reduce((x, y) => x + y, 0) / a.length).toFixed(3), p50: q(0.5), p95: q(0.95), max: +o[o.length - 1].toFixed(3) }; };
    const caso = { proyectiles: N, referencia: N === 0 ? 'sin proyectiles: costo del resto del cuadro (escenario, aviones, HUD)' : undefined, activosProm: Math.round(activos.reduce((x, y) => x + y, 0) / activos.length), simulacionMs: est(sim), dibujoMs: est(dib), particulasProm: Math.round(part.reduce((x, y) => x + y, 0) / part.length), objetosCreados: c.creados, reciclados: c.reciclados, heapMB: { antes: +(heap0 / 1048576).toFixed(1), despues: +(heap1 / 1048576).toFixed(1) } };
    caso.fpsEstimado = Math.round(1000 / (caso.simulacionMs.prom + caso.dibujoMs.prom));
    estres.casos.push(caso);
    informe.push(`estrés ${N}: activos ${caso.activosProm}; simulación ${caso.simulacionMs.prom} ms (p95 ${caso.simulacionMs.p95}); dibujo ${caso.dibujoMs.prom} ms (p95 ${caso.dibujoMs.p95}); partículas ${caso.particulasProm}; objetos creados ${c.creados}, reciclados ${c.reciclados}; heap ${caso.heapMB.antes}→${caso.heapMB.despues} MB; ~${caso.fpsEstimado} cuadros/s de trabajo`);
    if (N === 500) capturas['etapa6-estres-500'] = L.c.toDataURL();
  }
  archivos['docs/etapa6-estres.json'] = JSON.stringify(estres, null, 2) + '\n';

  // 10. Fugas: 3600 pasos de partida real con la configuración ampliada (potencia 8) y patrones; el pool no crece sin límite.
  {
    const L = lienzo(), j = crearJuego({ nivel: 12, semilla: 4, armas: { potencia: 'ampliada' } });
    j.dios = true; j.potencia = 8;
    for (let i = 0; i < 3600; i++) { if (i % 90 === 0) lanzarPatron(j, PATRONES_PEDIDOS[(i / 90) % 14], { x: 120, y: 50 }); paso(j, { ...Q, fuego: true, izq: i % 200 < 100, der: i % 200 >= 100 }); if (i % 2 === 0) L.pintor.partida(j, { alfa: 1, pasos: 2 }); }
    const c = contar(j);
    informe.push(`fugas (3600 pasos, nivel 12, potencia 8 + patrones): creados ${c.creados}, reciclados ${c.reciclados}, en pool ${c.pool}, en vuelo ${c.aliados + c.enemigos}, partículas ${L.pintor.particulas}`);
    capturas['etapa6-partida-n12-potencia8'] = L.c.toDataURL();
  }
  await fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas, archivos, informe: informe.join('\n') }) });
}

// ---------------------------------------------------------------- manual

function manual() {
  const L = lienzo();
  document.body.append(L.c);
  const panel = document.createElement('aside');
  document.body.append(panel);
  const op = (v, t) => `<option value="${v}">${t}</option>`;
  panel.innerHTML = `<b>Armería (desarrollo)</b>
  <label>Arma <select id="arma">${op('', '— nivel de potencia —')}${Object.entries(ARMAS).map(([k, a]) => op(k, a.nombre)).join('')}</select></label>
  <label>Configuración <select id="conf">${op('original', 'original (4)')}${op('ampliada', 'ampliada (8)')}</select></label>
  <label>Potencia <input id="pot" type="number" min="1" max="8" value="1"></label>
  <fieldset><legend>Parámetros del arma (temporales)</legend><div id="params"></div></fieldset>
  <label><span><input id="cajas" type="checkbox" checked> cajas y bocas</span><span><input id="contr" type="checkbox"> alto contraste</span></label>
  <label>Patrón <select id="patron">${Object.keys(PATRONES).map(k => op(k, k)).join('')}</select><button id="lanzar">Lanzar</button></label>
  <label>Familia <select id="familia">${ENEMIGAS.map(k => op(k, PROYECTILES[k].nombre)).join('')}</select><button id="familiaB">Lanzar</button></label>
  <label><button id="blancos">Blancos de prueba</button><button id="cargas">+1 superarma</button></label>
  <label>Semilla <input id="semilla" type="number" value="7"><button id="reiniciar">Reiniciar</button></label>
  <pre id="medidas"></pre>`;
  const $ = id => panel.querySelector('#' + id);
  let j, pintor = L.pintor;
  const entrada = { ...Q };
  function reiniciar() { j = partida({ armas: { potencia: $('conf').value, arma: $('arma').value || null, superarma: true, cargasSuper: 1, maxBalasEnemigas: 1200 }, semilla: +$('semilla').value }); j.potencia = +$('pot').value; parametros(); }
  function parametros() {
    const id = $('arma').value || gruposDe(j.armas, j.potencia)[0].arma, A = ARMAS[id];
    $('params').innerHTML = ['dano', 'vel', 'cadencia', 'recarga', 'duracion'].map(k => `<label>${k} <input type="number" step="0.1" data-k="${k}" value="${A[k]}"></label>`).join('') + `<small>${A.nombre}</small>`;
    for (const i of $('params').querySelectorAll('input')) i.onchange = () => { A[i.dataset.k] = +i.value; };
  }
  $('arma').onchange = $('conf').onchange = $('reiniciar').onclick = reiniciar;
  $('pot').onchange = () => { j.potencia = Math.max(1, Math.min(8, +$('pot').value)); parametros(); };
  $('contr').onchange = () => { pintor = crearPintor(L.ctx, { mascota, escala: E, hojas, altoContraste: $('contr').checked }); };
  $('lanzar').onclick = () => lanzarPatron(j, $('patron').value, { x: 40 + Math.random() * 160, y: 50 });
  $('familiaB').onclick = () => { const t = $('familia').value, x = 40 + Math.random() * 160; emitirEnemigo(j, x, 40, Math.atan2(j.jugador.y - 40, j.jugador.x - x), PROYECTILES[t].vel || 1.5, t); };
  $('blancos').onclick = () => blancos(j, [50 + Math.random() * 20, 120, 170 + Math.random() * 20], 60 + Math.random() * 40, 40);
  $('cargas').onclick = () => { j.cargasSuper++; };
  const TECLAS = { ArrowLeft: 'izq', ArrowRight: 'der', ArrowUp: 'arr', ArrowDown: 'aba', ' ': 'fuego', x: 'rizo', X: 'rizo', b: 'especial', B: 'especial' };
  addEventListener('keydown', e => { if (TECLAS[e.key] && e.target.tagName !== 'INPUT') { entrada[TECLAS[e.key]] = true; e.preventDefault(); } });
  addEventListener('keyup', e => { if (TECLAS[e.key]) entrada[TECLAS[e.key]] = false; });
  reiniciar();
  let ult = performance.now(), cuadros = 0, fps = 0, tSim = 0, tDib = 0;
  function bucle(ahora) {
    const t0 = performance.now();
    if (j.scroll > j.mapa.largo - 400) j.scroll = j.scrollPrev = 200; // el escenario se repite: la armería no termina el nivel
    paso(j, entrada); entrada.rizo = false; entrada.especial = false;
    const t1 = performance.now();
    pintor.partida(j, { alfa: 1, pasos: 1 });
    if ($('cajas').checked) dibujarCajas(L.ctx, j);
    const t2 = performance.now();
    tSim = tSim * 0.95 + (t1 - t0) * 0.05; tDib = tDib * 0.95 + (t2 - t1) * 0.05;
    if (++cuadros, ahora - ult > 500) { fps = Math.round((cuadros * 1000) / (ahora - ult)); cuadros = 0; ult = ahora; }
    const c = contar(j), m = performance.memory;
    $('medidas').textContent = `FPS ${fps}\nsimulación ${tSim.toFixed(2)} ms · dibujo ${tDib.toFixed(2)} ms\nproyectiles: ${c.aliados} aliados, ${c.enemigos} enemigos · programas ${c.programas}\npartículas ${pintor.particulas} · pool ${c.pool} (creados ${c.creados})\n${m ? 'memoria ' + (m.usedJSHeapSize / 1048576).toFixed(1) + ' MB\n' : ''}superarma: ${j.cargasSuper} cargas${j.jugador.super ? ', activa ' + j.jugador.super : ''}\nsemilla ${$('semilla').value} · paso ${j.t}`;
    requestAnimationFrame(bucle);
  }
  requestAnimationFrame(bucle);
}

if (auto) await automatico(); else manual();
