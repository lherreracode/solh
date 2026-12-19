import { crearJuego, paso } from '/apps/piloto/piloto/mundo.js';
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie, cargarEscenarios, cargarAtlasDesierto } from '/apps/piloto/piloto/sprites.js';
import { ESCENARIOS, escenarioDe, estadoTormenta, estadoClima } from '/apps/piloto/piloto/escenarios.js';
import { C, generarNivel, altoMapa } from '/apps/piloto/piloto/niveles.js';
import { ANCHO, ALTO } from '/apps/piloto/piloto/constantes.js';
import { cargarMascota } from '/pruebas/comun.js';

const auto = location.search.includes('auto');
const mascota = await cargarMascota();
const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const nombresSelva = ['trees', 'palms', 'vegetation', 'rocks', 'river', 'waterfalls', 'bridges', 'roads', 'ruins', 'buildings', 'mangrove', 'decorations'];
const nombresDesierto = ['sand', 'dunes', 'rocks', 'cliffs', 'roads', 'palms', 'oasis', 'ruins', 'bridges', 'buildings', 'dust', 'storm', 'decorations'];
const nombresNoche = ['water', 'waves', 'foam', 'clouds', 'rain', 'lightning', 'reflections', 'lights', 'buildings', 'hangars', 'radar', 'platforms', 'decorations'];
const [escenariosMar, escenariosSelva, escenariosDesierto, escenariosNoche, atlasDesierto] = await Promise.all([
  cargarEscenarios(base('scenarios/maritime/')),
  cargarEscenarios(base('scenarios/jungle/'), [6, 7, 8, 9, 10], nombresSelva),
  cargarEscenarios(base('scenarios/desert/'), [11, 12, 13, 14, 15], nombresDesierto, 'desierto_'),
  cargarEscenarios(base('scenarios/night/'), [16, 17, 18, 19, 20], nombresNoche, 'noche_'),
  cargarAtlasDesierto(base('scenarios/desert/atlas/')),
]);
const escenarios = {
  fondos: { ...escenariosMar.fondos, ...escenariosSelva.fondos, ...escenariosDesierto.fondos, ...escenariosNoche.fondos },
  definiciones: { ...escenariosMar.definiciones, ...escenariosSelva.definiciones, ...escenariosDesierto.definiciones, ...escenariosNoche.definiciones },
  terrenos: { ...escenariosMar.terrenos, ...escenariosSelva.terrenos, ...escenariosDesierto.terrenos, ...escenariosNoche.terrenos },
  decoraciones: { ...escenariosMar.decoraciones, ...escenariosSelva.decoraciones, ...escenariosDesierto.decoraciones, ...escenariosNoche.decoraciones },
  animaciones: { ...escenariosMar.animaciones, jungle: escenariosSelva.animaciones, desierto: escenariosDesierto.animaciones, noche: escenariosNoche.animaciones },
  comunes: { ...escenariosMar.comunes, ...escenariosSelva.comunes, ...escenariosDesierto.comunes, ...escenariosNoche.comunes },
  atlas: atlasDesierto,
};
const hojas = {
  lh: await cargarHoja(base('player/lh-classic/')), escolta: await cargarHoja(base('escorts/'), 'escort.png'),
  cazas: await cargarCazas(base('enemies/fighters/')), bombarderos: await cargarBombarderos(base('enemies/bombers/')),
  superficie: await cargarSuperficie(base('enemies/')), escenarios,
};
const Q = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };
const capturas = {}, archivos = {}, informe = [];
const porcentil = (a, p) => a.length ? a[Math.min(a.length - 1, Math.floor(a.length * p))] : 0;
const resumen = a => ({ prom: Number((a.reduce((s, v) => s + v, 0) / (a.length || 1)).toFixed(3)), p50: Number(porcentil([...a].sort((x, y) => x - y), 0.5).toFixed(3)), p95: Number(porcentil([...a].sort((x, y) => x - y), 0.95).toFixed(3)), max: Number(Math.max(0, ...a).toFixed(3)) });
const firma = j => [j.t, j.scroll, j.puntos, j.porcentaje, j.jugador.x, j.jugador.y, j.enemigos.length, j.balas.length, j.premios.length, j.fase].join('|');

function lienzo(capas = null, c = document.createElement('canvas')) {
  c.width = ANCHO * 2; c.height = ALTO * 2;
  const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false;
  return { c, ctx, pintor: crearPintor(ctx, { mascota, escala: 2, hojas, perfil: auto ? 'alto' : 'medio', capas }) };
}
function escena(nivel, scroll = 600) {
  const j = crearJuego({ nivel, semilla: 903 + nivel });
  j.dios = true; j.jugador.inv = 0; j.jugador.x = 120; j.jugador.y = 268;
  j.scrollPrev = j.scroll = Math.min(scroll, j.mapa.largo);
  j.cartelT = 0; j.t = Math.floor(scroll / 2);
  return j;
}
function contacto(cuadros) {
  const c = document.createElement('canvas'); c.width = ANCHO * 2 * cuadros.length; c.height = ALTO * 2;
  const g = c.getContext('2d'); cuadros.forEach((q, i) => g.drawImage(q, i * ANCHO * 2, 0));
  return c.toDataURL();
}
function copiar(c) {
  const q = document.createElement('canvas'); q.width = c.width; q.height = c.height;
  q.getContext('2d').drawImage(c, 0, 0);
  return q;
}
function mascara(ctx, j) {
  const arriba = altoMapa(j.mapa) - ALTO - j.scroll, colores = ['rgba(20,80,160,0.34)', 'rgba(60,170,210,0.34)', 'rgba(240,220,130,0.45)', 'rgba(80,180,80,0.45)', 'rgba(30,100,50,0.5)'];
  ctx.setTransform(2, 0, 0, 2, 0, 0);
  for (let f = Math.max(0, Math.floor(arriba / 4)); f < Math.min(j.mapa.filas, Math.ceil((arriba + ALTO) / 4)); f++) {
    for (let col = 0; col < j.mapa.columnas; col++) {
      ctx.fillStyle = colores[j.mapa.celdas[f * j.mapa.columnas + col]];
      ctx.fillRect(col * 4, f * 4 - arriba, 4, 4);
    }
  }
  ctx.setTransform(1, 0, 0, 1, 0, 0);
}
function puntos(ctx, j) {
  const def = escenarioDe(j.nivel), arriba = altoMapa(j.mapa) - ALTO - j.scroll;
  ctx.setTransform(2, 0, 0, 2, 0, 0);
  for (let f = Math.max(0, Math.floor(arriba / 4)); f < Math.min(j.mapa.filas, Math.ceil((arriba + ALTO) / 4)); f += 2) {
    for (let col = 0; col < j.mapa.columnas; col += 2) {
      const clase = j.mapa.celdas[f * j.mapa.columnas + col], x = col * 4 + 2, y = f * 4 - arriba + 2;
      if (def.puntos.embarcaciones.includes(clase)) { ctx.fillStyle = '#00e5ff'; ctx.fillRect(x - 1, y - 1, 3, 3); }
      if (def.puntos.vehiculos.includes(clase)) { ctx.strokeStyle = '#ffdf4d'; ctx.strokeRect(x - 2, y - 2, 4, 4); }
    }
  }
  ctx.setTransform(1, 0, 0, 1, 0, 0);
}

if (!auto) {
  document.body.innerHTML = `
    <style>body{background:#111827;color:#e5e7eb;font:14px sans-serif;margin:12px}canvas{image-rendering:pixelated;width:480px;height:640px;border:2px solid #374151}.bar{display:flex;gap:12px;flex-wrap:wrap;margin:8px 0}</style>
    <div class="bar"><label>Nivel <select id="nivel">${Array.from({ length: 20 }, (_, i) => i + 1).map(n => `<option value="${n}">${n} — ${ESCENARIOS[n].nombre}</option>`).join('')}</select></label>
    <label>Velocidad <input id="vel" type="range" min="0" max="4" step="0.5" value="1"></label>
    <label>Iluminación <input id="luz" type="range" min="0" max="0.4" step="0.02" value="0"></label>
    <label>Tormenta <input id="tormenta" type="range" min="0" max="100" step="1" value="0"></label>
    <label>Clima nocturno <input id="clima" type="range" min="0" max="100" step="1" value="0"></label>
    <button id="pausa">Pausar</button><button id="paso">Un paso</button><button id="trans">Transición</button></div>
    <div class="bar">${['fondoMarino', 'aguaSuperficial', 'decoraciones', 'sombras', 'nubes', 'terreno', 'arena', 'dunas', 'rocas', 'caminos', 'agua', 'polvo', 'particulas', 'iluminacion', 'reflectores', 'lluvia'].map(k => `<label><input type="checkbox" data-capa="${k}" checked> ${k}</label>`).join('')}
    <label><input type="checkbox" id="verMascara"> Máscara</label><label><input type="checkbox" id="verPuntos"> Puntos de aparición</label></div>
    <div class="bar"><span id="estado"></span></div><canvas id="pantalla" width="480" height="640"></canvas>`;
  const $ = id => document.getElementById(id);
  const ctx = $('pantalla').getContext('2d'); ctx.imageSmoothingEnabled = false;
  const capas = Object.fromEntries([...document.querySelectorAll('[data-capa]')].map(e => [e.dataset.capa, true]));
  let L = lienzo(capas, $('pantalla')), j = escena(1), pausa = false, luz = 0;
  const dibujar = () => {
    L.pintor.partida(j, { pausa });
    if ($('verMascara').checked) mascara(ctx, j);
    if ($('verPuntos').checked) puntos(ctx, j);
    if (luz) { ctx.fillStyle = `rgba(255,236,180,${luz})`; ctx.fillRect(0, 0, ANCHO * 2, ALTO * 2); }
    const tor = estadoTormenta(escenarioDe(j.nivel), j.scroll, j.t, false);
    const cl = estadoClima(escenarioDe(j.nivel), j.scroll, j.t, false);
    $('estado').textContent = `nivel ${j.nivel} · scroll ${Math.round(j.scroll)} · ${escenarioDe(j.nivel).id} · ${pausa ? 'pausa' : 'jugando'}${tor.activo ? ` · tormenta ${tor.estado} ${Math.round(tor.intensidad * 100)}%` : ''}${cl.activo ? ` · clima ${cl.estado} ${Math.round(cl.lluvia * 100)}%` : ''}`;
  };
  const recrear = () => { L = lienzo(capas, $('pantalla')); dibujar(); };
  $('nivel').onchange = e => { j = escena(Number(e.target.value)); $('tormenta').value = 0; dibujar(); };
  $('vel').oninput = e => { j.scrollPrev = j.scroll; };
  $('luz').oninput = e => { luz = Number(e.target.value); dibujar(); };
  $('tormenta').oninput = e => { j.scrollPrev = j.scroll = Number(e.target.value) / 100 * j.mapa.largo; j.t = Math.floor(j.scroll / 2); dibujar(); };
  $('clima').oninput = e => { j.scrollPrev = j.scroll = Number(e.target.value) / 100 * j.mapa.largo; j.t = Math.floor(j.scroll / 2); dibujar(); };
  $('pausa').onclick = () => { pausa = !pausa; $('pausa').textContent = pausa ? 'Seguir' : 'Pausar'; dibujar(); };
  $('paso').onclick = () => { paso(j, Q); j.scrollPrev = j.scroll; dibujar(); };
  $('trans').onclick = () => { j.fase = 'completo'; j.cartelT = 160; dibujar(); };
  document.querySelectorAll('[data-capa]').forEach(e => { e.onchange = () => { capas[e.dataset.capa] = e.checked; recrear(); }; });
  const bucle = () => {
    if (!pausa) { j.scrollPrev = j.scroll; j.scroll = Math.min(j.mapa.largo, j.scroll + Number($('vel').value)); j.t++; paso(j, Q); dibujar(); }
    requestAnimationFrame(bucle);
  };
  bucle();
} else {
  const informeMar = [], informeSelva = [], informeDesierto = [], informeNoche = [];
  const informeDe = n => (n <= 5 ? informeMar : n <= 10 ? informeSelva : n <= 15 ? informeDesierto : informeNoche);
  const prefijo = n => (n <= 5 ? 'etapa9' : n <= 10 ? 'etapa10' : n <= 15 ? 'etapa11' : 'etapa12');
  const etiqueta = n => String(n).padStart(2, '0');
  for (let n = 1; n <= 20; n++) {
    const L = lienzo(), cuadros = [];
    for (const s of [200, 1300, 2700]) {
      const j = escena(n, s);
      L.pintor.partida(j, { record: 123450, alfa: 1, pasos: 1 });
      const copiaL = copiar(L.c);
      cuadros.push(copiaL);
      if (s === 1300) capturas[prefijo(n) + '-nivel-' + etiqueta(n)] = copiaL.toDataURL();
    }
    capturas[prefijo(n) + '-scroll-' + etiqueta(n)] = contacto(cuadros);
  }
  // Corrección de la etapa 11: capturas nuevas de los cinco niveles desérticos con el fondo IA y el atlas integrados.
  for (let n = 11; n <= 15; n++) capturas['etapa11-correccion-nivel-' + etiqueta(n)] = capturas['etapa11-nivel-' + etiqueta(n)];
  // Demo en movimiento del nivel 14: 16 fotogramas consecutivos a lo largo de la tormenta intensa.
  {
    const L = lienzo(), cuadros = [];
    for (let i = 0; i < 16; i++) {
      const j = escena(14, 300 + i * 150);
      j.t = i * 6;
      L.pintor.partida(j, { record: 0, alfa: 1, pasos: 1 });
      const clave = 'etapa11-correccion-movimiento-' + String(i).padStart(2, '0');
      capturas[clave] = L.c.toDataURL();
      cuadros.push(clave + '.png');
    }
    archivos['docs/etapa11-correccion-capturas.json'] = JSON.stringify({
      generadoPor: 'node pruebas/navegador.mjs escenarios auto',
      niveles: [11, 12, 13, 14, 15].map(n => 'docs/capturas/etapa11-correccion-nivel-' + etiqueta(n) + '.png'),
      movimiento14: { fotogramas: cuadros, scrollInicial: 300, paso: 150, cuadrosPorSegundo: 8 },
      nota: 'Los fotogramas se unen con ffmpeg en docs/capturas/etapa11-correccion-movimiento-14.mp4 y .gif.',
    }, null, 2) + '\n';
  }
  {
    const L = lienzo(), j = escena(18, 2200);
    L.pintor.partida(j, { record: 0, alfa: 1, pasos: 1 });
    capturas['etapa12-tormenta-nocturna'] = L.c.toDataURL();
  }
  {
    const L = lienzo(), j = escena(14, 2400);
    L.pintor.partida(j, { record: 0, alfa: 1, pasos: 1 });
    capturas['etapa11-tormenta-intensa'] = L.c.toDataURL();
  }
  for (let n = 1; n <= 20; n++) {
    const L = lienzo(), tiempos = [], j = escena(n, 500);
    const antes = performance.memory?.usedJSHeapSize ?? 0;
    for (let i = 0; i < 180; i++) {
      j.scrollPrev = j.scroll; j.scroll = Math.min(j.mapa.largo, j.scroll + 1); j.t++;
      const t0 = performance.now(); L.pintor.partida(j, { record: 0, alfa: 1, pasos: 1 }); tiempos.push(performance.now() - t0);
    }
    const despues = performance.memory?.usedJSHeapSize ?? 0;
    informeDe(n).push(`nivel ${n} (${ESCENARIOS[n].id}): dibujo ${JSON.stringify(resumen(tiempos))} ms · heap ${(antes / 1048576).toFixed(1)}→${(despues / 1048576).toFixed(1)} MB`);
  }
  // La etapa 11 pide medir a propósito la tormenta intensa: scroll 2400 (82 % del nivel 14) → estado «intensa» sin tocar la simulación.
  {
    const L = lienzo(), tiempos = [], j = escena(14, 2400);
    for (let i = 0; i < 180; i++) {
      j.scrollPrev = j.scroll; j.scroll = Math.min(j.mapa.largo, j.scroll + 1); j.t++;
      const t0 = performance.now(); L.pintor.partida(j, { record: 0, alfa: 1, pasos: 1 }); tiempos.push(performance.now() - t0);
    }
    const tor = estadoTormenta(ESCENARIOS[14], 2400, j.t, false);
    informeDesierto.push(`tormenta intensa (nivel 14, ${tor.estado}, ${tor.particulas} partículas): dibujo ${JSON.stringify(resumen(tiempos))} ms`);
  }
  {
    const L = lienzo(), tiempos = [], j = escena(18, 2200);
    for (let i = 0; i < 180; i++) {
      j.scrollPrev = j.scroll; j.scroll = Math.min(j.mapa.largo, j.scroll + 1); j.t++;
      const t0 = performance.now(); L.pintor.partida(j, { record: 0, alfa: 1, pasos: 1 }); tiempos.push(performance.now() - t0);
    }
    const cl = estadoClima(ESCENARIOS[18], 2200, j.t, false);
    informeNoche.push(`lluvia nocturna (nivel 18, ${cl.estado}, ${cl.gotas} gotas): dibujo ${JSON.stringify(resumen(tiempos))} ms`);
  }
  const L = lienzo();
  const comparar = (n, etiquetaComparacion) => {
    const sin = crearJuego({ nivel: n, semilla: 77 }), con = crearJuego({ nivel: n, semilla: 77 });
    sin.dios = con.dios = true;
    for (let i = 0; i < 400; i++) {
      const e = { izq: i % 71 < 8, der: i % 83 < 7, arr: false, aba: false, fuego: i % 4 < 2, rizo: i % 137 === 0 };
      paso(sin, e); paso(con, e);
      if (i % 20 === 0) L.pintor.partida(con, { alfa: 1, pasos: 1 });
    }
    const igual = firma(sin) === firma(con);
    informeDe(n).push(`determinismo ${etiquetaComparacion} con el pintor real: ${igual ? 'IDÉNTICO' : 'DISTINTO'} · ${firma(con)}`);
    return igual;
  };
  const probarPausa = (n, etiquetaPausa) => {
    const j = crearJuego({ nivel: n, semilla: 12 }), antesPausa = firma(j);
    for (let i = 0; i < 30; i++) L.pintor.partida(j, { pausa: true, pasos: 0, alfa: 1 });
    const igual = antesPausa === firma(j);
    informeDe(n).push(`pausa y reanudación ${etiquetaPausa}: ${igual ? 'sin cambios' : 'CAMBIÓ'} · ${firma(j)}`);
    return igual;
  };
  const probarJefe = (n, etiquetaJefe, clave) => {
    const j = escena(n, 0);
    j.scroll = j.mapa.largo;
    paso(j, Q);
    L.pintor.partida(j, { alfa: 1, pasos: 1 });
    capturas[clave] = L.c.toDataURL();
    informeDe(n).push(`${etiquetaJefe}: ${j.jefe ? 'aparece' : 'NO aparece'} · variante ${j.jefe?.variante} · hp ${j.jefe?.hp}`);
    return !!j.jefe;
  };
  const determinismoMar = comparar(3, 'marítimo'), determinismoSelva = comparar(8, 'selvático'), determinismoDesierto = comparar(13, 'desértico'), determinismoNoche = comparar(18, 'nocturno');
  const pausaMar = probarPausa(2, 'marítima'), pausaSelva = probarPausa(7, 'selvática'), pausaDesierto = probarPausa(12, 'desértica'), pausaNoche = probarPausa(17, 'nocturna');
  const jefeMar = probarJefe(5, 'primer jefe', 'etapa9-jefe'), jefeSelva = probarJefe(10, 'segundo jefe', 'etapa10-jefe'), jefeDesierto = probarJefe(15, 'tercer jefe', 'etapa11-jefe'), jefeNoche = probarJefe(20, 'cuarto jefe', 'etapa12-jefe');
  archivos['docs/etapa9-rendimiento.json'] = JSON.stringify({
    generadoPor: 'node pruebas/navegador.mjs escenarios auto',
    niveles: [1, 2, 3, 4, 5].map(n => escenarioDe(n).id),
    determinismo: determinismoMar, pausa: pausaMar, jefe: jefeMar, informe: informeMar,
  }, null, 2) + '\n';
  archivos['docs/etapa10-rendimiento.json'] = JSON.stringify({
    generadoPor: 'node pruebas/navegador.mjs escenarios auto',
    niveles: [6, 7, 8, 9, 10].map(n => escenarioDe(n).id),
    determinismo: determinismoSelva, pausa: pausaSelva, jefe: jefeSelva, informe: informeSelva,
  }, null, 2) + '\n';
  archivos['docs/etapa11-rendimiento.json'] = JSON.stringify({
    generadoPor: 'node pruebas/navegador.mjs escenarios auto',
    niveles: [11, 12, 13, 14, 15].map(n => escenarioDe(n).id),
    determinismo: determinismoDesierto, pausa: pausaDesierto, jefe: jefeDesierto, informe: informeDesierto,
  }, null, 2) + '\n';
  archivos['docs/etapa12-rendimiento.json'] = JSON.stringify({
    generadoPor: 'node pruebas/navegador.mjs escenarios auto',
    niveles: [16, 17, 18, 19, 20].map(n => escenarioDe(n).id),
    determinismo: determinismoNoche, pausa: pausaNoche, jefe: jefeNoche, informe: informeNoche,
  }, null, 2) + '\n';
  await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe: [...informeMar, ...informeSelva, ...informeDesierto, ...informeNoche].join('\n'), capturas, archivos }) });
}
