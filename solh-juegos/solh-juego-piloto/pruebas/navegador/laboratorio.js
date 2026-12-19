// Laboratorio de efectos de LH Piloto (etapa 7): herramienta SOLO de desarrollo (no está en ui/ ni en el .deb ni en la interfaz del juego).
//   Manual:      node pruebas/navegador.mjs servir   → http://127.0.0.1:8787/pruebas/laboratorio.html
//   Automático:  node pruebas/navegador.mjs laboratorio auto   → capturas, cinemática de jefe, perfiles, visibilidad de proyectiles, estrés,
//                determinismo con el pintor real, fugas y ui/piloto/sprites/effects/preview.png
// Manual: elegir efecto, reproducirlo (también en repetición), cambiar escala, duración, cantidad y modo de mezcla, resaltar una capa, elegir el
// escenario y el perfil, efectos reducidos y vibración, pausar, avanzar de a un paso, reiniciar, y ver FPS, partículas, luces y memoria.
import { crearJuego, paso, crearEnemigo } from '/apps/piloto/piloto/mundo.js';
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie } from '/apps/piloto/piloto/sprites.js';
import { EMISORES, PERFILES_GRAFICOS } from '/apps/piloto/piloto/efectos.js';
import { emitirEnemigo } from '/apps/piloto/piloto/proyectiles.js';
import { cargarMascota } from '/pruebas/comun.js';

const auto = location.search.includes('auto');
const mascota = await cargarMascota();
const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const hojas = { lh: await cargarHoja(base('player/lh-classic/')), escolta: await cargarHoja(base('escorts/'), 'escort.png'), cazas: await cargarCazas(base('enemies/fighters/')), bombarderos: await cargarBombarderos(base('enemies/bombers/')), superficie: await cargarSuperficie(base('enemies/')), efectos: await cargarHoja(base('effects/'), 'explosions/small.png') };
if (!hojas.efectos) throw new Error('no cargó la hoja de efectos');
const E = 2, Q = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };
const ESCENARIOS = { mar: 1, selva: 6, desierto: 11, noche: 16 };
const TERRENO = { mar: 'agua', selva: 'tierra', desierto: 'arena', noche: 'agua' };

/** Catálogo del laboratorio: explosiones, humo, fuego, chispas, agua, tierra, energía y efectos del jugador. */
const EFECTOS = {
  'explosión chica': (P, x, y, t) => P.explotar('chica', x, y, { terreno: t }),
  'explosión mediana': (P, x, y, t) => P.explotar('mediana', x, y, { terreno: t, vehiculo: true }),
  'explosión grande (compuesta)': (P, x, y, t) => P.explotar('grande', x, y, { terreno: t }),
  'explosión de bombardero': (P, x, y, t) => P.explotar('bombardero', x, y, { terreno: t }),
  'explosión submarina': (P, x, y) => P.explotar('submarina', x, y),
  'explosión especial (energía)': (P, x, y) => P.explotar('especial', x, y),
  'explosión especial violeta': (P, x, y) => P.explotar('especial', x, y, { violeta: true }),
  'destrucción de jefe (final)': (P, x, y) => P.explotar('jefeFinal', x, y),
  'humo blanco': (P, x, y) => P.emitir('humoBlanco', x, y), 'humo gris': (P, x, y) => P.emitir('humoGris', x, y), 'humo negro': (P, x, y) => P.emitir('humoNegro', x, y),
  'humo de motor': (P, x, y) => P.emisor('humoMotor', x, y, { frecuencia: 3, duracion: 90, mundo: false }), 'humo de daño crítico': (P, x, y) => P.emisor('humoCritico', x, y, { frecuencia: 4, duracion: 90, mundo: false }),
  'humo posterior (sprite)': (P, x, y) => P.emitir('humoPosterior', x, y),
  'fuego continuo': (P, x, y) => P.emisor('fuego', x, y, { frecuencia: 4, duracion: 120, mundo: false }), 'fuego localizado': (P, x, y) => P.emisor('fuegoLocal', x, y, { frecuencia: 3, duracion: 90, mundo: false }),
  'fuego de motor': (P, x, y) => P.emisor('fuegoMotor', x, y, { frecuencia: 2, duracion: 90, mundo: false }), 'fuego sobre el suelo (sprite)': (P, x, y) => P.emisor('fuegoSuelo', x, y, { frecuencia: 16, duracion: 100 }),
  'fuego residual (estructura)': (P, x, y) => P.emisor('fuegoLocal', x, y, { frecuencia: 10, duracion: 150 }),
  'chispas amarillas': (P, x, y) => P.emitir('chispasAmarillas', x, y), 'chispas naranjas': (P, x, y) => P.emitir('chispasNaranjas', x, y), 'chispas eléctricas': (P, x, y) => P.emitir('chispasElectricas', x, y),
  'fragmentos metálicos': (P, x, y) => P.emitir('fragmentosMetal', x, y), 'tornillos': (P, x, y) => P.emitir('tornillos', x, y), 'restos de alas': (P, x, y) => P.emitir('alas', x, y),
  'restos de vehículo': (P, x, y) => P.emitir('restosVehiculo', x, y), 'restos (sprite)': (P, x, y) => P.emitir('restosSprite', x, y),
  'salpicadura chica': (P, x, y) => P.emitir('salpicaduraChica', x, y), 'salpicadura grande': (P, x, y) => P.emitir('salpicaduraGrande', x, y), 'espuma': (P, x, y) => P.emitir('espuma', x, y),
  'ondas en el agua': (P, x, y) => P.emitir('ondasAgua', x, y), 'burbujas': (P, x, y) => P.emitir('burbujas', x, y),
  'polvo': (P, x, y) => P.emitir('polvo', x, y), 'arena': (P, x, y) => P.emitir('arena', x, y), 'piedras': (P, x, y) => P.emitir('piedras', x, y), 'tierra (sprite)': (P, x, y) => P.emitir('tierraSprite', x, y), 'marca de impacto': (P, x, y) => P.emitir('marca', x, y),
  'destello de plasma': (P, x, y) => P.emitir('destelloPlasma', x, y), 'destello violeta': (P, x, y) => P.emitir('destelloVioleta', x, y), 'chispas de energía': (P, x, y) => P.emitir('chispasEnergia', x, y),
  'anillo expansivo': (P, x, y) => P.emitir('anillo', x, y), 'onda expansiva (sprite)': (P, x, y) => P.emitir('ondaExpansiva', x, y), 'onda azul': (P, x, y) => P.emitir('ondaAzul', x, y),
  'estrellas (premio)': (P, x, y) => P.emitir('estrellas', x, y), 'brillos': (P, x, y) => P.emitir('brillos', x, y),
  'impacto metálico': (P, x, y) => P.impacto(x, y, 'metalico', 'aeronave'), 'impacto energético': (P, x, y) => P.impacto(x, y, 'energetico', 'aeronave'), 'impacto de láser': (P, x, y) => P.impacto(x, y, 'laser', 'vehiculo'),
  'impacto de misil': (P, x, y) => P.impacto(x, y, 'misil', 'estructura'), 'impacto sobre embarcación': (P, x, y) => P.impacto(x, y, 'pesado', 'embarcacion'),
  'luz (fuego)': (P, x, y) => P.luz(x, y, 40, 'fuego', 30, 1), 'vibración grande': P => P.sacudir(2), 'vibración de jefe': P => P.sacudir(3.5),
};

function escenario(nombre, { semilla = 7 } = {}) {
  const j = crearJuego({ nivel: ESCENARIOS[nombre] ?? 1, semilla });
  j.mapa.eventos = []; j.idxEvento = 0; j.cartelT = 0; j.dios = true; j.jugador.inv = 0;
  j.jugador.x = 120; j.jugador.y = 290; j.scroll = j.scrollPrev = 300;
  return j;
}
function lienzo(opciones = {}) {
  const c = document.createElement('canvas'); c.width = 480; c.height = 640;
  const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false;
  const pintor = crearPintor(ctx, { mascota, escala: E, hojas, perfil: 'alto', ...opciones });
  return { c, ctx, pintor, P: pintor.efectos };
}
const copia = c => { const o = document.createElement('canvas'); o.width = c.width; o.height = c.height; o.getContext('2d').drawImage(c, 0, 0); return o; };
function grilla(celdas, cols, escala = 0.5, titulo = '') {
  const w = 480 * escala, h = 640 * escala, filas = Math.ceil(celdas.length / cols);
  const c = document.createElement('canvas'); c.width = cols * (w + 6) + 6; c.height = filas * (h + 22) + 28;
  const g = c.getContext('2d'); g.fillStyle = '#1a1c22'; g.fillRect(0, 0, c.width, c.height); g.imageSmoothingEnabled = false;
  g.fillStyle = '#fff'; g.font = 'bold 14px sans-serif'; g.fillText(titulo, 8, 18);
  celdas.forEach(({ lz, rotulo }, i) => { const x = 6 + (i % cols) * (w + 6), y = 28 + Math.floor(i / cols) * (h + 22); g.drawImage(lz, x, y, w, h); g.fillStyle = '#dde3ee'; g.font = '12px sans-serif'; g.fillText(rotulo, x + 2, y + h + 15); });
  return c.toDataURL();
}
/** Un paso de la escena del laboratorio (el escenario se repite: no termina el nivel). */
function avanzar(L, j, entrada = Q) {
  if (j.scroll > j.mapa.largo - 400) j.scroll = j.scrollPrev = 300;
  paso(j, entrada);
  L.pintor.partida(j, { alfa: 1, pasos: 1 });
}
function lanzar(L, nombre, x, y, terreno) { L.P.config.bloqueado = false; EFECTOS[nombre](L.P, x, y, terreno); }

// ---------------------------------------------------------------- automático

async function automatico() {
  const capturas = {}, informe = [], archivos = {};

  // 1. Explosiones por tamaño y categoría, en tres momentos (inicio, medio, final).
  {
    const celdas = [];
    const lista = [['explosión chica', 'mar', [4, 12, 22]], ['explosión mediana', 'selva', [4, 18, 36]], ['explosión grande (compuesta)', 'desierto', [6, 30, 70]], ['explosión de bombardero', 'mar', [6, 30, 70]], ['explosión submarina', 'mar', [4, 16, 36]], ['explosión especial (energía)', 'noche', [4, 14, 26]]];
    for (const [nombre, esc, ts] of lista) for (const t of ts) {
      const L = lienzo({ perfil: 'ultra' }), j = escenario(esc);
      avanzar(L, j); lanzar(L, nombre, 120, 140, TERRENO[esc]);
      for (let i = 0; i < t; i++) avanzar(L, j);
      celdas.push({ lz: copia(L.c), rotulo: `${nombre} (${esc}) +${t}` });
    }
    capturas['etapa7-explosiones'] = grilla(celdas, 6, 0.5, 'Explosiones: chica, mediana, grande compuesta, bombardero, submarina y especial (perfil ultra), en tres momentos');
  }

  // 2. Catálogo: cada efecto del laboratorio en su escenario, recortado alrededor del punto (100×100 lógicos, a escala 2×), en su momento más visible.
  {
    const ESC = n => (/agua|salpic|espuma|burbuj|submarina|embarcaci/.test(n) ? 'mar' : /arena|piedras|tierra|marca|suelo|residual|vehículo/.test(n) ? 'desierto' : /energía|plasma|violeta|onda|anillo|estrellas|brillos|láser|eléctric/.test(n) ? 'noche' : 'selva');
    const momento = n => (/grande|bombardero|jefe/.test(n) ? 22 : /humo|fuego|motor|marca|residual|posterior/.test(n) ? 28 : /onda|anillo|espuma|ondas/.test(n) ? 8 : 6);
    const nombres = Object.keys(EFECTOS).filter(n => !/^vibración|^luz/.test(n)), T = 200, cols = 8;
    const c = document.createElement('canvas'); c.width = cols * (T + 6) + 6; c.height = Math.ceil(nombres.length / cols) * (T + 22) + 28;
    const g = c.getContext('2d'); g.fillStyle = '#1a1c22'; g.fillRect(0, 0, c.width, c.height); g.imageSmoothingEnabled = false;
    g.fillStyle = '#fff'; g.font = 'bold 14px sans-serif'; g.fillText('Catálogo de efectos (perfil ultra): recorte de 100×100 px lógicos alrededor del efecto', 8, 18);
    nombres.forEach((n, i) => {
      const esc = ESC(n), L = lienzo({ perfil: 'ultra' }), j = escenario(esc);
      avanzar(L, j); lanzar(L, n, 120, 150, TERRENO[esc]);
      for (let k = 0; k < momento(n); k++) avanzar(L, j);
      const x = 6 + (i % cols) * (T + 6), y = 28 + Math.floor(i / cols) * (T + 22);
      g.drawImage(L.c, (120 - 50) * E, (150 - 50 - (/humo|fuego/.test(n) ? 15 : 0)) * E, 100 * E, 100 * E, x, y, T, T);
      g.fillStyle = '#dde3ee'; g.font = '11px sans-serif'; g.fillText(n.slice(0, 32), x + 2, y + T + 14);
    });
    capturas['etapa7-catalogo'] = c.toDataURL();
  }

  // 3. Perfiles gráficos y efectos reducidos: la misma escena (explosión grande y mediana a los 12 pasos).
  {
    const celdas = [], cuenta = [];
    for (const [perfil, op] of [['bajo', {}], ['medio', {}], ['alto', {}], ['ultra', {}], ['ultra', { reducidos: true }]]) {
      const L = lienzo({ perfil, ...op }), j = escenario('selva');
      avanzar(L, j); lanzar(L, 'explosión grande (compuesta)', 120, 130, 'tierra'); lanzar(L, 'explosión mediana', 60, 200, 'tierra');
      let pico = 0;
      for (let i = 0; i < 12; i++) { avanzar(L, j); pico = Math.max(pico, L.P.vivas); }
      celdas.push({ lz: copia(L.c), rotulo: perfil + (op.reducidos ? ' + reducidos' : '') });
      cuenta.push(`${perfil}${op.reducidos ? '+reducidos' : ''}: pico ${pico} partículas (tope ${L.P.max}), luces ${L.P.luces}`);
    }
    capturas['etapa7-perfiles'] = grilla(celdas, 5, 0.5, 'Perfiles gráficos: bajo, medio, alto, ultra y ultra con efectos reducidos');
    informe.push('perfiles: ' + cuenta.join(' · '));
  }

  // 4. Visibilidad: balas enemigas que cruzan una explosión grande y su humo. Cada bala debe verse (color de bala en su centro).
  {
    const L = lienzo({ perfil: 'ultra' }), j = escenario('selva');
    avanzar(L, j);
    lanzar(L, 'explosión grande (compuesta)', 120, 150, 'tierra'); lanzar(L, 'humo negro', 120, 150); lanzar(L, 'humo gris', 110, 140);
    for (let i = 0; i < 14; i++) avanzar(L, j);
    const balas = [];
    for (let k = 0; k < 9; k++) balas.push(emitirEnemigo(j, 92 + k * 7, 132 + (k % 3) * 9, Math.PI / 2, 0.0001, 'circular'));
    L.pintor.partida(j, { alfa: 1, pasos: 0 });
    let visibles = 0;
    const d = L.ctx.getImageData(0, 0, 480, 640).data;
    for (const b of balas) {
      // El sprite de la bala circular: cuerpo magenta (#ff4fa8 / #ff7ac0) con borde oscuro y brillo blanco. Se busca su color en un radio de 2 px.
      let ok = false;
      for (let dy = -2; dy <= 2 && !ok; dy++) for (let dx = -2; dx <= 2 && !ok; dx++) { const i = ((Math.round(b.y * 2) + dy) * 480 + Math.round(b.x * 2) + dx) * 4; ok = d[i] > 230 && d[i + 1] > 60 && d[i + 1] < 140 && d[i + 2] > 150; }
      if (ok) visibles++;
    }
    capturas['etapa7-visibilidad'] = L.c.toDataURL();
    informe.push(`visibilidad: ${visibles}/${balas.length} balas enemigas se ven encima de una explosión grande con humo`);
    if (visibles < balas.length) informe.push('FALLA: hay balas tapadas por los efectos');
  }

  // 5. Cinemática de destrucción de jefe: nivel 5 real, piloto invulnerable; capturas a lo largo de la secuencia y después de la explosión final.
  {
    const L = lienzo({ perfil: 'ultra' }), j = crearJuego({ nivel: 5, semilla: 3 });
    j.dios = true; j.potencia = 4;
    let i = 0;
    while (!(j.jefe && j.jefe.muriendo) && i++ < 30000) { const o = j.jefe ?? j.enemigos.find(e => e.y > 0); paso(j, { ...Q, fuego: true, izq: o && o.x < j.jugador.x - 2, der: o && o.x > j.jugador.x + 2 }); if (i % 4 === 0) L.pintor.partida(j, { alfa: 1, pasos: 4 }); }
    const celdas = [], marcas = new Set([2, 30, 60, 95, 125]);
    let tras = -1, maxSac = 0;
    for (let k = 0; k < 330; k++) {
      const m = j.jefe?.muriendo;
      paso(j, Q); L.pintor.partida(j, { alfa: 1, pasos: 1 });
      maxSac = Math.max(maxSac, Math.abs(L.P.sacudida.x) + Math.abs(L.P.sacudida.y));
      if (m && marcas.has(m)) celdas.push({ lz: copia(L.c), rotulo: `muriendo ${m}/130` });
      if (!j.jefe && tras < 0) tras = 0;
      if (tras >= 0) { tras++; if ([3, 25, 70].includes(tras)) celdas.push({ lz: copia(L.c), rotulo: `final +${tras}` }); }
    }
    capturas['etapa7-jefe'] = grilla(celdas, 8, 0.5, 'Destrucción del jefe 1 (nivel 5): explosiones crecientes, componentes, explosión central, ondas, fragmentos y humo');
    informe.push(`jefe: ${celdas.length} capturas; nivel completo: ${j.fase}; vibración máxima ${maxSac} px; jefe derrotado ${j.jefeDerrotado}`);
  }

  // 6. Estrés: 100, 250, 500, 1000 y 2000 partículas vivas a la vez (mezcla de humo, fuego, chispas, fragmentos, agua y sprites).
  {
    const casos = [];
    const mezcla = ['humoGris', 'fuego', 'chispasNaranjas', 'fragmentosMetal', 'salpicaduraChica', 'polvo', 'humoNegro', 'chispasEnergia', 'brillos', 'restosSprite'];
    for (const N of [100, 250, 500, 1000, 2000]) {
      const L = lienzo({ perfil: 'ultra', maxParticulas: N }), j = escenario('mar'), P = L.P;
      const heap0 = performance.memory?.usedJSHeapSize ?? 0, dib = [], avz = [];
      let s = 7; const r = () => ((s = (s * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
      for (let i = 0; i < 360; i++) {
        P.config.bloqueado = false;
        let k = 0;
        while (P.vivas < N * 0.97 && k++ < 400) P.emitir(mezcla[(r() * mezcla.length) | 0], 20 + r() * 200, 30 + r() * 260, { vida: [60, 120] });
        if (i % 20 === 0) P.explotar('grande', 40 + r() * 160, 60 + r() * 200);
        paso(j, Q);
        const t0 = performance.now();
        L.pintor.partida(j, { alfa: 1, pasos: 1 });
        L.ctx.getImageData(0, 0, 1, 1);
        const t1 = performance.now();
        if (i >= 60) dib.push(t1 - t0);
      }
      // Avance solo (sin dibujo): costo del motor por paso con N partículas.
      for (let i = 0; i < 200; i++) { const t0 = performance.now(); P.avanzar(1, 0.3); avz.push(performance.now() - t0); P.config.bloqueado = false; while (P.vivas < N * 0.97) P.emitir('humoGris', 20 + r() * 200, 30 + r() * 260, { vida: [60, 120] }); }
      const est = a => { const o = [...a].sort((x, y) => x - y); return { prom: +(a.reduce((x, y) => x + y, 0) / a.length).toFixed(3), p95: +o[Math.floor(o.length * 0.95)].toFixed(3), max: +o.at(-1).toFixed(3) }; };
      const caso = { particulas: N, vivas: P.vivas, dibujoMs: est(dib), avanceMs: est(avz), descartadas: P.estadisticas.descartadas, heapMB: { antes: +(heap0 / 1048576).toFixed(1), despues: +((performance.memory?.usedJSHeapSize ?? 0) / 1048576).toFixed(1) } };
      caso.fpsEstimado = Math.round(1000 / caso.dibujoMs.prom);
      casos.push(caso);
      informe.push(`estrés ${N}: dibujo del cuadro ${caso.dibujoMs.prom} ms (p95 ${caso.dibujoMs.p95}); avance del motor ${caso.avanceMs.prom} ms/paso; vivas ${caso.vivas}; heap ${caso.heapMB.antes}→${caso.heapMB.despues} MB; ~${caso.fpsEstimado} cuadros/s`);
      if (N === 1000) capturas['etapa7-estres-1000'] = L.c.toDataURL();
    }
    archivos['docs/etapa7-estres.json'] = JSON.stringify({ fecha: new Date().toISOString(), navegador: navigator.userAgent, nota: 'Chromium sin ventana y sin GPU; rasterizado forzado en cada cuadro (getImageData 1×1).', casos }, null, 2) + '\n';
  }

  // 7. Determinismo con el pintor real: la misma partida (semilla y entradas) dibujada con cada perfil termina igual.
  {
    const res = [];
    for (const [perfil, op] of [[null, {}], ['bajo', {}], ['medio', {}], ['alto', {}], ['ultra', {}], ['ultra', { reducidos: true, vibracion: false }]]) {
      const j = crearJuego({ nivel: 13, semilla: 21 }), L = perfil ? lienzo({ perfil, ...op }) : null;
      for (let i = 0; i < 2400; i++) { paso(j, { ...Q, fuego: i % 3 !== 0, izq: i % 300 < 150, der: i % 300 >= 150 }); if (L && i % 2 === 0) L.pintor.partida(j, { alfa: 1, pasos: 2 }); }
      res.push([perfil ?? 'sin dibujo', JSON.stringify([j.puntos, j.vidas, j.stats.derribados, j.enemigos.length, j.balasEnemigas.length, j.premios.length, Math.round(j.jugador.x * 1000)])]);
    }
    const iguales = res.every(([, r]) => r === res[0][1]);
    informe.push(`determinismo con el pintor: ${iguales ? 'IDÉNTICO' : 'DISTINTO'} en ${res.map(([p]) => p).join(', ')} → ${res[0][1]}`);
    if (!iguales) informe.push('FALLA: ' + res.map(r => r.join('=')).join(' | '));
  }

  // 8. Fugas: 6000 pasos de partida real con perfil ultra; al final no quedan emisores ni diferidos colgados y el pool vuelve a vaciarse.
  {
    const L = lienzo({ perfil: 'ultra' }), j = crearJuego({ nivel: 19, semilla: 5 });
    j.dios = true; j.potencia = 4;
    const heap0 = performance.memory?.usedJSHeapSize ?? 0;
    for (let i = 0; i < 6000 && j.fase !== 'victoria'; i++) { paso(j, { ...Q, fuego: true, izq: i % 200 < 100, der: i % 200 >= 100 }); if (i % 2 === 0) L.pintor.partida(j, { alfa: 1, pasos: 2 }); }
    const st1 = L.P.estadisticas;
    for (let i = 0; i < 700; i++) L.P.avanzar(1, 0.3);
    const st2 = L.P.estadisticas;
    informe.push(`fugas (6000 pasos, nivel 19, ultra): durante vivas ${st1.vivas}/${st1.max}, continuos ${st1.continuos}, diferidos ${st1.diferidos}, descartadas ${st1.descartadas}; después de apagar: vivas ${st2.vivas}, continuos ${st2.continuos}, diferidos ${st2.diferidos}, luces ${st2.luces}; heap ${(heap0 / 1048576).toFixed(1)}→${((performance.memory?.usedJSHeapSize ?? 0) / 1048576).toFixed(1)} MB`);
  }

  // 9. preview.png: todas las animaciones de la hoja de efectos.
  {
    const H = hojas.efectos, A = Object.entries(H.def.animaciones);
    const c = document.createElement('canvas'); c.width = 200 + 11 * 66; c.height = 26 + A.length * 68;
    const g = c.getContext('2d'); g.fillStyle = '#2a2d36'; g.fillRect(0, 0, c.width, c.height); g.imageSmoothingEnabled = false;
    g.fillStyle = '#fff'; g.font = 'bold 13px sans-serif'; g.fillText('Hoja de efectos (etapa 7): animación, archivo y cuadros', 8, 18);
    A.forEach(([n, a], i) => {
      g.fillStyle = '#dde3ee'; g.font = '12px sans-serif'; g.fillText(`${n}`, 8, 50 + i * 68); g.fillStyle = '#9aa3b6'; g.fillText(`${a.archivo} ×${a.cuadros}`, 8, 66 + i * 68);
      for (let k = 0; k < a.cuadros; k++) g.drawImage(H.lienzo(n, k), 200 + k * 66, 26 + i * 68, 64, 64);
    });
    archivos['ui/piloto/sprites/effects/preview.png'] = c.toDataURL();
    capturas['etapa7-hoja'] = c.toDataURL();
  }
  await fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas, archivos, informe: informe.join('\n') }) });
}

// ---------------------------------------------------------------- manual

function manual() {
  let L = lienzo(), j = escenario('mar');
  document.body.append(L.c);
  const panel = document.createElement('aside');
  document.body.append(panel);
  const op = (v, t = v) => `<option value="${v}">${t}</option>`;
  panel.innerHTML = `<b>Laboratorio de efectos (desarrollo)</b>
  <label>Efecto <select id="efecto">${Object.keys(EFECTOS).map(k => op(k)).join('')}</select></label>
  <label><button id="lanzar">Reproducir</button><span><input id="repetir" type="checkbox"> repetir cada 60 pasos</span></label>
  <label>Escala <input id="escala" type="range" min="0.3" max="3" step="0.1" value="1"></label>
  <label>Duración <input id="duracion" type="range" min="0.3" max="3" step="0.1" value="1"></label>
  <label>Cantidad <input id="cantidad" type="range" min="0.2" max="4" step="0.1" value="1"></label>
  <label>Mezcla <select id="mezcla">${op('', 'la del efecto')}${op('source-over')}${op('lighter')}${op('screen')}</select></label>
  <label>Resaltar capa <select id="capa">${op('', 'ninguna')}${op('suelo')}${op('humo')}${op('aire')}</select></label>
  <label>Escenario <select id="esc">${Object.keys(ESCENARIOS).map(k => op(k)).join('')}</select></label>
  <label>Perfil <select id="perfil">${Object.keys(PERFILES_GRAFICOS).map(k => op(k)).join('')}</select></label>
  <label><span><input id="reducidos" type="checkbox"> efectos reducidos</span><span><input id="vibracion" type="checkbox" checked> vibración</span></label>
  <label><button id="pausa">Pausa</button><button id="paso">Avanzar 1 paso</button><button id="reiniciar">Reiniciar</button></label>
  <small>Clic en la pantalla: reproduce el efecto ahí.</small>
  <pre id="medidas"></pre>`;
  const $ = id => panel.querySelector('#' + id);
  $('perfil').value = 'alto';
  let pausado = false, ultimo = 0, x = 120, y = 150;
  const aplicar = () => Object.assign(L.P.config, { escala: +$('escala').value, duracion: +$('duracion').value, cantidad: +$('cantidad').value, mezcla: $('mezcla').value || null });
  function rehacer() { L.c.remove(); L = lienzo({ perfil: $('perfil').value, reducidos: $('reducidos').checked, vibracion: $('vibracion').checked }); document.body.insertBefore(L.c, panel); L.c.onclick = clic; j = escenario($('esc').value); aplicar(); }
  function disparar() { aplicar(); lanzar(L, $('efecto').value, x, y, TERRENO[$('esc').value]); ultimo = j.t; }
  function clic(ev) { const r = L.c.getBoundingClientRect(); x = ((ev.clientX - r.left) / r.width) * 240; y = ((ev.clientY - r.top) / r.height) * 320; disparar(); }
  L.c.onclick = clic;
  for (const id of ['escala', 'duracion', 'cantidad', 'mezcla']) $(id).oninput = aplicar;
  for (const id of ['esc', 'perfil', 'reducidos', 'vibracion']) $(id).onchange = rehacer;
  $('lanzar').onclick = disparar;
  $('pausa').onclick = () => { pausado = !pausado; $('pausa').textContent = pausado ? 'Seguir' : 'Pausa'; };
  $('paso').onclick = () => { pausado = true; $('pausa').textContent = 'Seguir'; avanzar(L, j); };
  $('reiniciar').onclick = () => { L.P.reiniciar(); j = escenario($('esc').value); };
  let cuadros = 0, t0 = performance.now(), fps = 0, tDib = 0;
  function bucle(ahora) {
    const a = performance.now();
    if (!pausado) { avanzar(L, j); if ($('repetir').checked && j.t - ultimo >= 60) disparar(); }
    else L.pintor.partida(j, { alfa: 1, pasos: 0 });
    const capa = $('capa').value;
    if (capa) { // resaltar: un punto en cada partícula de esa capa
      L.ctx.setTransform(1, 0, 0, 1, 0, 0); L.ctx.fillStyle = capa === 'suelo' ? '#3cff6a' : capa === 'humo' ? '#9aa3b6' : '#ff4fd8';
      for (const p of L.P.vivasLista()) if (p.capa === capa) L.ctx.fillRect(Math.round(p.x * E) - 1, Math.round(p.y * E) - 1, 3, 3);
    }
    tDib = tDib * 0.95 + (performance.now() - a) * 0.05;
    if (++cuadros, ahora - t0 > 500) { fps = Math.round((cuadros * 1000) / (ahora - t0)); cuadros = 0; t0 = ahora; }
    const st = L.P.estadisticas, m = performance.memory, porCapa = {};
    for (const p of L.P.vivasLista()) porCapa[p.capa] = (porCapa[p.capa] ?? 0) + 1;
    $('medidas').textContent = `FPS ${fps} · cuadro ${tDib.toFixed(2)} ms\npartículas ${st.vivas}/${st.max} (${Object.entries(porCapa).map(([k, v]) => k + ' ' + v).join(', ')})\nluces ${st.luces} · emisores ${st.continuos} · diferidos ${st.diferidos}\ndescartadas ${st.descartadas} · reemplazadas ${st.reemplazadas}\nvibración ${L.P.sacudida.x},${L.P.sacudida.y}\n${m ? 'memoria ' + (m.usedJSHeapSize / 1048576).toFixed(1) + ' MB\n' : ''}paso ${j.t}${pausado ? ' (pausa)' : ''}`;
    requestAnimationFrame(bucle);
  }
  requestAnimationFrame(bucle);
}

if (auto) await automatico(); else manual();
