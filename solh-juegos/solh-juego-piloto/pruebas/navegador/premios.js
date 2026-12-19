// Laboratorio de premios de LH Piloto (etapa 8): herramienta SOLO de desarrollo (no está en ui/ ni en el .deb ni en la interfaz del juego).
//   Manual:      node pruebas/navegador.mjs servir   → http://127.0.0.1:8787/pruebas/premios.html
//   Automático:  node pruebas/navegador.mjs premios auto   → capturas de los 16 premios, catálogo, partidas, efectos, rendimiento, determinismo con
//                el pintor real, fugas y ui/piloto/sprites/powerups/preview.png
// Manual: generar cualquier premio, activarlo directamente, quitar efectos, cambiar duraciones y pesos de rareza, probar 100.000 selecciones,
// simular muerte y cambio de nivel, ver cajas de choque, pausar y avanzar de a un paso, inspeccionar los efectos activos y medir el cuadro.
import { crearJuego, paso, aplicarPremio, crearEnemigo } from '/apps/piloto/piloto/mundo.js';
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie, cargarPremios } from '/apps/piloto/piloto/sprites.js';
import { PREMIOS, RAREZAS, CATEGORIAS, ORDEN_RAREZAS, nuevoPremio, probabilidades, elegirPorRareza, quitarEfecto, limpiarTemporales } from '/apps/piloto/piloto/premios.js';
import { emitirEnemigo } from '/apps/piloto/piloto/proyectiles.js';
import { azar } from '/apps/piloto/piloto/niveles.js';
import { cargarMascota } from '/pruebas/comun.js';

const auto = location.search.includes('auto');
const mascota = await cargarMascota();
const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const hojas = {
  lh: await cargarHoja(base('player/lh-classic/')), escolta: await cargarHoja(base('escorts/'), 'escort.png'), cazas: await cargarCazas(base('enemies/fighters/')),
  bombarderos: await cargarBombarderos(base('enemies/bombers/')), superficie: await cargarSuperficie(base('enemies/')), efectos: await cargarHoja(base('effects/'), 'explosions/small.png'),
  premios: await cargarPremios(base('powerups/'), PREMIOS),
};
const IDS = Object.keys(PREMIOS);
const conHoja = IDS.filter(id => hojas.premios[id]);
if (conHoja.length !== IDS.length || !hojas.premios.efectos) throw new Error(`hojas de premios: ${conHoja.length} de ${IDS.length}`);
const E = 2, Q = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };

function escena({ nivel = 16, ampliados = true, semilla = 7, config = {} } = {}) {
  const j = crearJuego({ nivel, semilla, premios: { ampliados, ...config } });
  j.mapa.eventos = []; j.idxEvento = 0; j.cartelT = 0; j.dios = true; j.jugador.inv = 0;
  j.jugador.x = 120; j.jugador.y = 270; j.scroll = j.scrollPrev = 300;
  return j;
}
function lienzo(opciones = {}) {
  const escala = opciones.escala ?? E, c = document.createElement('canvas'); c.width = 240 * escala; c.height = 320 * escala;
  const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false;
  const pintor = crearPintor(ctx, { mascota, escala, hojas, perfil: 'alto', ...opciones });
  return { c, ctx, pintor, P: pintor.efectos, DPr: pintor.premios, escala };
}
function avanzar(L, j, entrada = Q) {
  if (j.scroll > j.mapa.largo - 400) j.scroll = j.scrollPrev = 300;
  paso(j, entrada);
  L.pintor.partida(j, { alfa: 1, pasos: 1 });
}
const copia = c => { const o = document.createElement('canvas'); o.width = c.width; o.height = c.height; o.getContext('2d').drawImage(c, 0, 0); return o; };
/** Recorte de una zona lógica del lienzo, ampliada. */
function recorte(L, x, y, w, h, zoom = 2) {
  const o = document.createElement('canvas'); o.width = w * L.escala * zoom; o.height = h * L.escala * zoom;
  const g = o.getContext('2d'); g.imageSmoothingEnabled = false;
  g.drawImage(L.c, Math.round((x - w / 2) * L.escala), Math.round((y - h / 2) * L.escala), w * L.escala, h * L.escala, 0, 0, o.width, o.height);
  return o;
}
/** Tira de imágenes con rótulo, título y subtítulo. */
function tira(celdas, titulo, subtitulo = '') {
  const alto = Math.max(...celdas.map(c => c.lz.height)), ancho = celdas.reduce((a, c) => a + c.lz.width + 8, 8);
  const c = document.createElement('canvas'); c.width = Math.max(ancho, 520); c.height = alto + 64;
  const g = c.getContext('2d'); g.fillStyle = '#1a1c22'; g.fillRect(0, 0, c.width, c.height); g.imageSmoothingEnabled = false;
  g.fillStyle = '#fff'; g.font = 'bold 14px sans-serif'; g.fillText(titulo, 8, 18);
  g.fillStyle = '#9aa3b6'; g.font = '12px sans-serif'; g.fillText(subtitulo, 8, 34);
  let x = 8;
  for (const { lz, rotulo } of celdas) { g.drawImage(lz, x, 42); g.fillStyle = '#dde3ee'; g.fillText(rotulo, x + 2, 42 + alto + 16); x += lz.width + 8; }
  return c;
}
function grilla(celdas, cols, escala = 0.5, titulo = '') {
  const w = 480 * escala, h = 640 * escala, filas = Math.ceil(celdas.length / cols);
  const c = document.createElement('canvas'); c.width = cols * (w + 6) + 6; c.height = filas * (h + 22) + 28;
  const g = c.getContext('2d'); g.fillStyle = '#1a1c22'; g.fillRect(0, 0, c.width, c.height); g.imageSmoothingEnabled = false;
  g.fillStyle = '#fff'; g.font = 'bold 14px sans-serif'; g.fillText(titulo, 8, 18);
  celdas.forEach(({ lz, rotulo }, i) => { const x = 6 + (i % cols) * (w + 6), y = 28 + Math.floor(i / cols) * (h + 22); g.drawImage(lz, x, y, w, h); g.fillStyle = '#dde3ee'; g.font = '12px sans-serif'; g.fillText(rotulo, x + 2, y + h + 15); });
  return c.toDataURL();
}
const seg = p => (p / 60).toFixed(p % 60 ? 1 : 0) + ' s';
const ficha = d => `${d.letra} · ${CATEGORIAS[d.categoria].nombre} · ${RAREZAS[d.rareza].nombre} · nivel ${d.nivelMin}+ · ${d.duracion ? seg(d.duracion) : 'inmediato'} · ${hojas.premios[d.id] ? 'sprite cargado' : 'ícono procedural (falta arte)'}`;
/** Cajas de choque: premio (±10, la de la 1.0) y jugador (4×4). */
function cajas(L, j) {
  const g = L.ctx; g.save(); g.setTransform(L.escala, 0, 0, L.escala, 0, 0); g.lineWidth = 1 / L.escala;
  g.strokeStyle = '#00ff88'; for (const pr of j.premios) g.strokeRect(pr.x - 10, pr.y - 10, 20, 20);
  g.strokeStyle = '#ff00ff'; g.strokeRect(j.jugador.x - 2, j.jugador.y - 2, 4, 4);
  g.restore();
}

// ---------------------------------------------------------------- automático

async function automatico() {
  const capturas = {}, informe = [], archivos = {};

  // 1. Cada premio: aparición, flotación, destello, recogida, activación (o efecto inmediato) y el HUD de efectos activos.
  for (const id of IDS) {
    const d = PREMIOS[id], L = lienzo(), j = escena({ nivel: 20 });
    if (id === 'B') for (let i = 0; i < 24; i++) emitirEnemigo(j, 30 + i * 8, 60 + (i % 4) * 14, Math.PI / 2, 0.2, 'circular');
    avanzar(L, j);
    const pr = nuevoPremio(j, 120, 110, id, 'laboratorio');
    j.premios.push(pr);
    const celdas = [];
    const foto = rotulo => celdas.push({ lz: recorte(L, pr.x, pr.y, 40, 40, 2), rotulo });
    avanzar(L, j); avanzar(L, j); foto('aparición +2');
    for (let i = 0; i < 6; i++) avanzar(L, j); foto('aparición +8');
    for (let i = 0; i < 22; i++) avanzar(L, j); foto('normal');
    for (let i = 0; i < 12; i++) avanzar(L, j); foto('flotación');
    while ((pr.t + pr.id * 17) % 90 !== 3) avanzar(L, j);
    foto('destello');
    const x0 = pr.x, y0 = pr.y;
    j.jugador.x = pr.x; j.jugador.y = pr.y + 4;
    avanzar(L, j);
    for (const [n, k] of [[2, 'recogida +2'], [4, 'recogida +6'], [8, 'recogida +14']]) { for (let i = 0; i < n; i++) avanzar(L, j); celdas.push({ lz: recorte(L, x0, y0, 60, 60, 2), rotulo: k }); }
    for (let i = 0; i < 16; i++) avanzar(L, j);
    celdas.push({ lz: recorte(L, j.jugador.x, j.jugador.y, 60, 60, 2), rotulo: d.duracion ? 'activo' : 'después' });
    if (d.duracion) {
      const a = j.activos.find(x => x.id === id);
      if (a) { a.restante = 100; for (let i = 0; i < 8; i++) avanzar(L, j); }
      celdas.push({ lz: recorte(L, 20, 30, 40, 44, 3), rotulo: 'HUD (por terminar)' });
      if (a) { a.restante = 1; avanzar(L, j); for (let i = 0; i < 6; i++) avanzar(L, j); celdas.push({ lz: recorte(L, j.jugador.x, j.jugador.y, 60, 60, 2), rotulo: 'expiración' }); }
    }
    capturas['etapa8-premio-' + d.sprite] = tira(celdas, `${d.nombre} (${id})`, ficha(d)).toDataURL();
  }
  informe.push(`premios individuales: ${IDS.length} capturas (etapa8-premio-<carpeta>.png); con sprite cargado: ${conHoja.length}; procedurales: ${IDS.filter(i => !hojas.premios[i]).join(', ')}`);

  // 2. Catálogo (también es ui/piloto/sprites/powerups/preview.png): ícono 32×32 ×3, animaciones de la lámina y ficha de cada premio.
  {
    const L = lienzo(), filas = IDS.length, c = document.createElement('canvas'); c.width = 1180; c.height = 40 + filas * 104;
    const g = c.getContext('2d'); g.fillStyle = '#23262e'; g.fillRect(0, 0, c.width, c.height); g.imageSmoothingEnabled = false;
    g.fillStyle = '#fff'; g.font = 'bold 15px sans-serif'; g.fillText('Premios de LH Piloto (etapa 8): ícono, animaciones de la lámina y ficha', 10, 24);
    IDS.forEach((id, i) => {
      const d = PREMIOS[id], y = 36 + i * 104, H = hojas.premios[id];
      g.drawImage(L.DPr.arte[id].icono, 10, y, 96, 96);
      g.fillStyle = d.color; g.font = 'bold 14px sans-serif'; g.fillText(`${d.nombre} (${id})`, 116, y + 18);
      g.fillStyle = '#dde3ee'; g.font = '12px sans-serif'; g.fillText(d.descripcion, 116, y + 36); g.fillStyle = '#9aa3b6'; g.fillText(ficha(d), 116, y + 54);
      let x = 116;
      if (H) for (const [n, a] of Object.entries(H.def.animaciones)) {
        if (n === 'normal') continue;
        const cel = a.celda ?? H.def.celda, tam = cel === 64 ? 40 : 32;
        for (let k = 0; k < a.cuadros && x < c.width - 40; k++) { g.drawImage(H.lienzo(n, k), x, y + 60, tam, tam); x += tam + 2; }
        x += 10;
      }
      g.fillStyle = RAREZAS[d.rareza].color; g.fillRect(4, y, 3, 96);
    });
    archivos['ui/piloto/sprites/powerups/preview.png'] = c.toDataURL();
    capturas['etapa8-catalogo'] = c.toDataURL();
  }

  // 3. Partidas reales con los premios ampliados (experimental), piloto automático invulnerable que va a buscar los premios: un cuadro con un premio
  // en pantalla y otro poco después de recogerlo (efecto activo en el HUD).
  {
    const celdas = [];
    for (const n of [4, 9, 14, 19]) {
      const L = lienzo(), j = crearJuego({ nivel: n, semilla: 4, premios: { ampliados: true } });
      j.dios = true; j.potencia = 3;
      let visto = null, recogido = null, tras = -1;
      for (let i = 0; i < 12000 && j.nivel === n && j.fase === 'jugando' && !recogido; i++) {
        const pr = j.premios.find(p => p.y > 30), o = pr ?? j.enemigos.find(e => e.y > 0 && e.y < 200);
        paso(j, { ...Q, fuego: true, izq: o && o.x < j.jugador.x - 2, der: o && o.x > j.jugador.x + 2, arr: !!pr && pr.y < j.jugador.y - 6, aba: !pr && j.jugador.y < 260 || !!pr && pr.y > j.jugador.y + 6 });
        if (i % 2 === 0 || pr || tras >= 0) L.pintor.partida(j, { alfa: 1, pasos: i % 2 === 0 || pr || tras >= 0 ? 1 : 2 });
        if (!visto && pr && pr.y > 70 && pr.y < 200) visto = { lz: copia(L.c), rotulo: `nivel ${n}: premio ${pr.tipo} (${PREMIOS[pr.tipo].nombre})` };
        if (tras < 0 && j.sucesos.some(s => s.t === j.t && s.tipo === 'recogido')) tras = 0;
        if (tras >= 0 && ++tras === 24) recogido = { lz: copia(L.c), rotulo: `nivel ${n}: recogido · activos ${j.activos.map(a => a.id).join(' ') || '—'}` };
      }
      celdas.push(visto ?? { lz: copia(L.c), rotulo: `nivel ${n}: sin premio` }, recogido ?? { lz: copia(L.c), rotulo: `nivel ${n}: no llegó a recoger` });
    }
    capturas['etapa8-partidas'] = grilla(celdas, 4, 0.5, 'Partidas con los premios ampliados (experimental): un premio en pantalla y el momento después de recogerlo');
  }

  // 4. Varios efectos a la vez: escudo, imán (con premios atraídos), doble puntuación, tiempo lento, láser, misiles y disparo rápido; enemigos y balas.
  {
    const celdas = [];
    for (const [rot, op] of [['perfil alto', {}], ['efectos reducidos', { reducidos: true }], ['modo clásico (240×320)', { escala: 1 }]]) {
      const L = lienzo(op), j = escena({ nivel: 16 });
      j.dios = false;
      for (const id of ['S', 'C', 'D', 'T', 'L', 'M', 'F']) aplicarPremio(j, id);
      for (let i = 0; i < 4; i++) { const e = crearEnemigo(j, 'caza', { x: 40 + i * 50, y: 40, ruta: 'recta', fase: i }); e.fuegoT = 20 + i * 5; }
      for (let i = 0; i < 12; i++) emitirEnemigo(j, 30 + i * 16, 120 + (i % 3) * 20, Math.PI / 2 + (i % 3 - 1) * 0.3, 0.8, 'circular', ['rapida', 'energia', 'pesada'][i % 3]);
      j.premios.push(nuevoPremio(j, 150, 230, 'P', 'lab'), nuevoPremio(j, 60, 170, 'E', 'lab'), nuevoPremio(j, 200, 120, 'U', 'lab'));
      for (let i = 0; i < 24; i++) avanzar(L, j, { ...Q, fuego: true });
      cajas(L, j);
      celdas.push({ lz: copia(L.c), rotulo: `${rot}: S C D T L M F activos` });
    }
    capturas['etapa8-efectos'] = grilla(celdas, 3, 0.75, 'Efectos combinados (cajas de choque en verde: premios ±10; jugador en magenta). Tinte azul: tiempo lento; círculo punteado: imán');
  }

  // 5. Superbomba y superpoder LH, en tres momentos.
  {
    const celdas = [];
    for (const id of ['B', 'LH']) {
      const L = lienzo(), j = escena({ nivel: 16 });
      for (let i = 0; i < 5; i++) { const e = crearEnemigo(j, i % 2 ? 'pesado' : 'caza', { x: 30 + i * 45, y: 60 + (i % 2) * 30, ruta: 'quieto', fase: 0 }); e.fuegoT = 1e9; }
      for (let i = 0; i < 40; i++) emitirEnemigo(j, 20 + (i % 10) * 22, 100 + Math.floor(i / 10) * 25, Math.PI / 2, 0.3, 'circular');
      avanzar(L, j);
      aplicarPremio(j, id);
      let hecho = 0;
      for (const t of [2, 10, 30]) { for (; hecho < t; hecho++) avanzar(L, j, { ...Q, fuego: true }); celdas.push({ lz: copia(L.c), rotulo: `${PREMIOS[id].nombre} +${t}` }); }
    }
    capturas['etapa8-especiales'] = grilla(celdas, 6, 0.5, 'Superbomba (borra balas, daña enemigos) y superpoder LH (superarma 5 s): +2, +10 y +30 pasos');
  }

  // 6. Premios contra proyectiles enemigos: todos los premios entre balas de todos los aspectos (deben distinguirse).
  {
    const L = lienzo(), j = escena({ nivel: 20 });
    IDS.forEach((id, i) => j.premios.push(nuevoPremio(j, 24 + (i % 4) * 64, 50 + Math.floor(i / 4) * 52, id, 'lab')));
    for (let i = 0; i < 40; i++) emitirEnemigo(j, 12 + (i % 10) * 24, 70 + Math.floor(i / 10) * 52, Math.PI / 2, 0.01, i % 5 === 4 ? 'misilEnemigo' : 'circular', ['rapida', 'energia', 'pesada', null][i % 4]);
    for (let i = 0; i < 40; i++) avanzar(L, j);
    capturas['etapa8-distincion'] = L.c.toDataURL();
  }

  // 7. Rendimiento: 30 premios en pantalla (se reponen) y 8 efectos activos, contra la misma escena sin premios. Rasterizado forzado.
  {
    const medir = conPremios => {
      const L = lienzo({ perfil: 'ultra' }), j = escena({ nivel: 16 }), t = [];
      for (let i = 0; i < 660; i++) {
        if (conPremios) {
          while (j.premios.length < 30) j.premios.push(nuevoPremio(j, 12 + ((j.sigPremio * 37) % 216), 20 + ((j.sigPremio * 53) % 160), IDS[j.sigPremio % IDS.length], 'lab'));
          if (i % 60 === 0) for (const id of ['S', 'C', 'D', 'T', 'M', 'F', 'H', 'U']) aplicarPremio(j, id);
        }
        paso(j, { ...Q, fuego: true, izq: i % 120 < 60, der: i % 120 >= 60 });
        const t0 = performance.now(); L.pintor.partida(j, { alfa: 1, pasos: 1 }); L.ctx.getImageData(0, 0, 1, 1); if (i >= 60) t.push(performance.now() - t0);
      }
      const o = [...t].sort((a, b) => a - b);
      return { prom: +(t.reduce((a, b) => a + b, 0) / t.length).toFixed(2), p95: +o[Math.floor(o.length * 0.95)].toFixed(2), max: +o.at(-1).toFixed(2), dpr: L.DPr.estadisticas() };
    };
    const sin = medir(false), con = medir(true);
    // Simulación sola: 20.000 pasos con premios y efectos (sin dibujo).
    const j = escena({ nivel: 16 }), t0 = performance.now();
    for (let i = 0; i < 20000; i++) { if (j.premios.length < 30) j.premios.push(nuevoPremio(j, 20 + (i % 200), 30, IDS[i % IDS.length], 'lab')); if (i % 300 === 0) aplicarPremio(j, 'C'); paso(j, Q); }
    const sim = (performance.now() - t0) / 20000;
    informe.push(`rendimiento (ultra, cuadro completo): sin premios ${sin.prom} ms (p95 ${sin.p95}); con 30 premios y 8 efectos ${con.prom} ms (p95 ${con.p95}, máx ${con.max}); simulación con 30 premios ${sim.toFixed(4)} ms/paso`);
    archivos['docs/etapa8-rendimiento.json'] = JSON.stringify({ fecha: new Date().toISOString(), navegador: navigator.userAgent, nota: 'Chromium sin ventana y sin GPU; rasterizado forzado en cada cuadro (getImageData 1×1).', sinPremios: sin, conPremios: con, simulacionMsPorPaso: +sim.toFixed(4) }, null, 2) + '\n';
  }

  // 8. Determinismo con el pintor real: la misma partida con premios ampliados, dibujada con cada perfil (o sin dibujo), termina igual.
  {
    const res = [];
    for (const [perfil, op] of [[null, {}], ['bajo', {}], ['medio', {}], ['ultra', {}], ['ultra', { reducidos: true, vibracion: false }], ['clasico', { escala: 1 }]]) {
      const j = crearJuego({ nivel: 16, semilla: 21, premios: { ampliados: true } }), L = perfil ? lienzo(perfil === 'clasico' ? op : { perfil, ...op }) : null;
      j.dios = true;
      for (let i = 0; i < 3000; i++) {
        if (i % 400 === 200) j.premios.push(nuevoPremio(j, j.jugador.x, j.jugador.y, '?', 'lab'));
        paso(j, { ...Q, fuego: i % 3 !== 0, izq: i % 300 < 150, der: i % 300 >= 150 });
        if (L && i % 2 === 0) L.pintor.partida(j, { alfa: 1, pasos: 2 });
      }
      res.push([perfil ?? 'sin dibujo', JSON.stringify([j.puntos, j.vidas, j.stats.derribados, j.premios.map(p => p.tipo + Math.round(p.x * 1000) + ',' + Math.round(p.y * 1000)).join(), j.activos.map(a => a.id + a.restante).join(), j.nSuceso, Math.round(j.jugador.x * 1000)])]);
    }
    const iguales = res.every(([, r]) => r === res[0][1]);
    informe.push(`determinismo con el pintor (premios ampliados): ${iguales ? 'IDÉNTICO' : 'DISTINTO'} en ${res.map(([p]) => p).join(', ')} → ${res[0][1]}`);
    if (!iguales) informe.push('FALLA: ' + res.map(r => r.join('=')).join(' | '));
  }

  // 9. Fugas del dibujo: 6000 pasos con premios cada 40 pasos; al final no quedan animaciones ni rótulos colgados.
  {
    const L = lienzo({ perfil: 'ultra' }), j = escena({ nivel: 16 }), heap0 = performance.memory?.usedJSHeapSize ?? 0;
    let max = { animaciones: 0, rotulos: 0 };
    for (let i = 0; i < 6000; i++) {
      if (i % 40 === 0) j.premios.push(nuevoPremio(j, j.jugador.x, j.jugador.y - 30, IDS[(i / 40) % IDS.length], 'lab'));
      paso(j, { ...Q, fuego: true, izq: i % 200 < 100, der: i % 200 >= 100 });
      if (i % 2 === 0) { L.pintor.partida(j, { alfa: 1, pasos: 2 }); const e = L.DPr.estadisticas(); max = { animaciones: Math.max(max.animaciones, e.animaciones), rotulos: Math.max(max.rotulos, e.rotulos) }; }
    }
    for (let i = 0; i < 200; i++) { paso(j, Q); L.pintor.partida(j, { alfa: 1, pasos: 1 }); }
    const fin = L.DPr.estadisticas();
    informe.push(`fugas del dibujo (6000 pasos, un premio cada 40): máximo ${max.animaciones} animaciones y ${max.rotulos} rótulos; al final ${fin.animaciones} y ${fin.rotulos}; efectos activos ${j.activos.length}; sucesos guardados ${j.sucesos.length}; heap ${(heap0 / 1048576).toFixed(1)}→${((performance.memory?.usedJSHeapSize ?? 0) / 1048576).toFixed(1)} MB`);
  }

  // 10. 100.000 selecciones por nivel (el mismo cálculo de las pruebas, acá para el informe).
  {
    for (const nivel of [1, 6, 11, 16]) {
      const C = escena({ nivel }).configPremios, esp = probabilidades(C, nivel), N = 100000, cuenta = {}, rng = azar(99 + nivel);
      for (let i = 0; i < N; i++) { const id = elegirPorRareza(rng, C, nivel); cuenta[id] = (cuenta[id] ?? 0) + 1; }
      const peor = Math.max(...Object.keys(esp).map(id => Math.abs((cuenta[id] ?? 0) / N - esp[id])));
      informe.push(`selección nivel ${nivel}: ${Object.keys(esp).map(id => `${id} ${((cuenta[id] ?? 0) / N * 100).toFixed(2)}% (${(esp[id] * 100).toFixed(2)}%)`).join(' · ')} — mayor diferencia ${(peor * 100).toFixed(3)} puntos`);
    }
  }
  await fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas, archivos, informe: informe.join('\n') }) });
}

// ---------------------------------------------------------------- manual

function manual() {
  const L = lienzo(), panel = document.createElement('aside');
  L.c.style.width = '480px'; L.c.style.height = '640px';
  document.body.append(L.c, panel);
  let j = escena({ nivel: 16 }), pausa = false, verCajas = false, nivel = 16, elegido = 'S', ms = 0;
  const config = { duraciones: {}, rarezas: Object.fromEntries(ORDEN_RAREZAS.map(r => [r, RAREZAS[r].peso])) };
  const entrada = { ...Q };
  const reiniciar = () => { j = escena({ nivel, config }); };
  const el = (tag, props = {}, ...hijos) => { const e = Object.assign(document.createElement(tag), props); e.append(...hijos); return e; };
  const boton = (texto, fn) => el('button', { textContent: texto, onclick: fn });
  const sel = el('select', { onchange: () => { elegido = sel.value; } }, ...IDS.map(id => el('option', { value: id, textContent: `${id} — ${PREMIOS[id].nombre}`, selected: id === elegido })));
  const durac = el('input', { type: 'number', min: 1, max: 120, step: 1, placeholder: 's', onchange: () => { if (durac.value) config.duraciones[elegido] = Math.round(durac.value * 60); else delete config.duraciones[elegido]; j.configPremios.duraciones = config.duraciones; } });
  const pesos = ORDEN_RAREZAS.map(r => el('label', {}, RAREZAS[r].nombre, el('input', { type: 'number', min: 0, value: RAREZAS[r].peso, onchange: e => { config.rarezas[r] = +e.target.value; j.configPremios.rarezas[r] = +e.target.value; } })));
  const info = el('pre'), tabla = el('pre');
  panel.append(
    el('b', { textContent: 'Laboratorio de premios (desarrollo)' }),
    el('label', {}, 'Premio', sel),
    el('div', { className: 'fila' },
      boton('Generar arriba', () => j.premios.push(nuevoPremio(j, j.jugador.x, 60, elegido, 'lab'))),
      boton('Generar los 16', () => IDS.forEach((id, i) => j.premios.push(nuevoPremio(j, 24 + (i % 4) * 64, 40 + Math.floor(i / 4) * 40, id, 'lab')))),
      boton('Activar ya', () => aplicarPremio(j, elegido)),
      boton('Quitar efecto', () => quitarEfecto(j, elegido, null, 'laboratorio')),
      boton('Quitar todos', () => limpiarTemporales(j, null, 'laboratorio'))),
    el('label', {}, 'Duración del elegido (s, vacío = la del registro)', durac),
    el('b', { textContent: 'Pesos de rareza' }), ...pesos,
    boton('100.000 selecciones en este nivel', () => {
      const N = 100000, c = {}, rng = azar(Date.now() & 0xffff), esp = probabilidades(j.configPremios, j.nivel);
      for (let i = 0; i < N; i++) { const id = elegirPorRareza(rng, j.configPremios, j.nivel); c[id] = (c[id] ?? 0) + 1; }
      tabla.textContent = Object.keys(esp).map(id => `${id.padEnd(3)} ${(c[id] / N * 100).toFixed(2).padStart(6)} % (tabla ${(esp[id] * 100).toFixed(2)} %)`).join('\n');
    }),
    tabla,
    el('div', { className: 'fila' },
      boton('Simular muerte', () => { j.dios = false; j.jugador.inv = 0; j.jugador.rizo = 0; emitirEnemigo(j, j.jugador.x, j.jugador.y - 1, Math.PI / 2, 0.1, 'circular'); }),
      boton('Cambiar de nivel', () => { j.fase = 'completo'; j.faseT = 0; }),
      boton('Invulnerable', () => { j.dios = !j.dios; }),
      boton('Reiniciar', reiniciar)),
    el('label', {}, 'Nivel', el('input', { type: 'number', min: 1, max: 20, value: nivel, onchange: e => { nivel = +e.target.value; reiniciar(); } })),
    el('div', { className: 'fila' },
      boton('Pausa', () => { pausa = !pausa; }), boton('Un paso', () => { pausa = true; paso(j, entrada); L.pintor.partida(j, { alfa: 1, pasos: 1 }); }),
      boton('Cajas de choque', () => { verCajas = !verCajas; })),
    el('small', { textContent: 'Flechas para mover, espacio para disparar (sobre la página).' }),
    info,
  );
  const teclas = { ArrowLeft: 'izq', ArrowRight: 'der', ArrowUp: 'arr', ArrowDown: 'aba', ' ': 'fuego' };
  addEventListener('keydown', e => { if (teclas[e.key]) { entrada[teclas[e.key]] = true; e.preventDefault(); } });
  addEventListener('keyup', e => { if (teclas[e.key]) entrada[teclas[e.key]] = false; });
  let ultimo = performance.now(), fps = 60;
  const bucle = ahora => {
    fps += (1000 / Math.max(1, ahora - ultimo) - fps) * 0.05; ultimo = ahora;
    const t0 = performance.now();
    if (!pausa) { if (j.scroll > j.mapa.largo - 400) j.scroll = j.scrollPrev = 300; paso(j, entrada); }
    L.pintor.partida(j, { alfa: 1, pasos: pausa ? 0 : 1, pausa: false });
    if (verCajas) cajas(L, j);
    ms += (performance.now() - t0 - ms) * 0.05;
    info.textContent = `nivel ${j.nivel} · fase ${j.fase} · t ${j.t} · ${fps.toFixed(0)} FPS · cuadro ${ms.toFixed(2)} ms\npuntos ${j.puntos} · vidas ${j.vidas} · potencia ${j.potencia} · rizos ${j.rizos}\n` +
      `premios en pantalla: ${j.premios.map(p => `${p.tipo}(${p.estado})`).join(' ') || '—'}\n\nEfectos activos:\n` +
      (j.activos.map(a => `  ${a.id.padEnd(3)} ${a.estado.padEnd(10)} ${(a.restante / 60).toFixed(1).padStart(5)} / ${(a.duracion / 60).toFixed(1)} s · ${a.politica} · intensidad ${a.intensidad} · ${JSON.stringify(a.modificadores)}`).join('\n') || '  —') +
      `\n\nModificadores: ${JSON.stringify(j.mods)}\nDibujo: ${JSON.stringify(L.DPr.estadisticas())} · partículas ${L.P.vivas}`;
    requestAnimationFrame(bucle);
  };
  requestAnimationFrame(bucle);
}

if (auto) await automatico(); else manual();
