// Etapa 15 en navegador real: carga las seis hojas, comprueba los once estados y el alfa binario, dibuja cada aeronave,
// demuestra las cinco habilidades, mide el cuadro y guarda capturas en docs/capturas/.
//   node pruebas/navegador.mjs aviones15
import { crearJuego, paso, aplicarPremio, RESPAWN, DURACION_RIZO } from '/apps/piloto/piloto/mundo.js';
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { IDS_AVIONES, AVIONES15 } from '/apps/piloto/piloto/aviones.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie, cargarPremios, cargarAviones } from '/apps/piloto/piloto/sprites.js';
import { PREMIOS } from '/apps/piloto/piloto/premios.js';

import { estadoAvion } from '/apps/piloto/piloto/animacion.js';

const E = 2, Q = { izq: false, der: false, arr: false, aba: false, fuego: true, rizo: false, habilidad: false };
const ESTADOS = ['normal', 'izquierda', 'derecha', 'ascenso', 'descenso', 'rizo', 'disparo', 'habilidad', 'dano', 'destruccion', 'reaparicion'];
const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const mascota = await new Promise(r => { const i = new Image(); i.onload = () => r(i); i.onerror = () => r(null); i.src = '/apps/piloto/piloto/sprites/lh-reposo.png'; });
const aviones = await cargarAviones(base('player/'));
if (Object.values(aviones).filter(Boolean).length !== IDS_AVIONES.length) throw new Error('no cargaron las seis hojas de aeronaves');
// Referencias independientes del manifiesto. Las celdas de aircraft.png de la
// etapa 15 se empacaron en bloques de ocho por fila, incluso entre estados.
const packed = {
  normal: 0, izquierda: 4, derecha: 8, ascenso: 12, descenso: 16,
  rizo: 20, disparo: 28, habilidad: 32, dano: 36, destruccion: 40, reaparicion: 48,
};
const posicionesClassic = {
  normal: [0, 0], izquierda: [0, 1], derecha: [0, 2], ascenso: [0, 3],
  rizo: [0, 5], dano: [0, 6], destruccion: [0, 7],
  disparo: [0, 0], habilidad: [4, 0], reaparicion: [0, 1],
};
const resolveImagen = async (id, archivo) => {
  const img = new Image();
  img.src = base('player/' + id + '/' + archivo);
  await img.decode();
  return img;
};
const ajustes = { respawn: RESPAWN, duracionRizo: DURACION_RIZO };
const reposo = { muerto: 0, rizo: 0, inclinacion: 0, vy: 0, t: 0 };
const entradas = {
  normal: {}, izquierda: { inclinacion: -1 }, derecha: { inclinacion: 1 },
  ascenso: { vy: -1 }, descenso: { vy: 1 }, rizo: { rizo: DURACION_RIZO },
  disparo: { fuego: true }, habilidad: { habilidad: true },
  dano: { muerto: RESPAWN }, reaparicion: { inv: 80, tReaparicion: 0 },
};
const pixelesDe = c => c.getContext('2d').getImageData(0, 0, c.width, c.height).data;
function probarCelda(lienzo, img, columna, fila, etiqueta) {
  const { width: w, height: h } = lienzo;
  const x = columna * w, y = fila * h;
  if (x < 0 || y < 0 || x + w > img.width || y + h > img.height) throw new Error(etiqueta + ': coordenadas fuera del atlas');
  const muestra = document.createElement('canvas');
  muestra.width = w; muestra.height = h;
  muestra.getContext('2d').drawImage(img, x, y, w, h, 0, 0, w, h);
  const esperado = pixelesDe(muestra), real = pixelesDe(lienzo);
  let visibles = 0;
  for (let i = 3; i < real.length; i += 4) {
    if (real[i] === 255) visibles++;
    else if (real[i] !== 0) throw new Error(etiqueta + ': alfa no binario');
  }
  if (!visibles) throw new Error(etiqueta + ': celda transparente');
  if (real.some((v, i) => v !== esperado[i])) throw new Error(etiqueta + ': se seleccionó otro fotograma');
}
let totalCuadros = 0;
for (const [id, hoja] of Object.entries(aviones)) {
  const clasico = id === 'lh-classic';
  const principal = await resolveImagen(id, 'aircraft.png');
  const extra = clasico ? await resolveImagen(id, 'estados-extra.png') : null;
  for (const nombre of ESTADOS) {
    const A = hoja.def.animaciones[nombre];
    if (!A) throw new Error(id + ': falta ' + nombre);
    const excepcion = clasico && ['habilidad', 'descenso'].includes(nombre);
    if (!excepcion && !A.usar.length) throw new Error(id + ': faltan cuadros de ' + nombre);
    const duracionDano = hoja.def.animaciones.dano.usar.length * hoja.def.animaciones.dano.pasosPorCuadro;
    const vistos = new Set();
    for (let t = 0; t < RESPAWN; t++) {
      const dib = { ...reposo, ...entradas[nombre], t };
      if (nombre === 'rizo') {
        if (t >= DURACION_RIZO) break;
        dib.rizo -= t;
      }
      if (nombre === 'dano' && t >= duracionDano) break;
      if (nombre === 'dano') dib.muerto -= t;
      if (nombre === 'destruccion') {
        if (t >= A.usar.length * A.pasosPorCuadro) break;
        dib.muerto = RESPAWN - duracionDano - t;
      }
      if (nombre === 'reaparicion') dib.tReaparicion = t;
      const e = estadoAvion(hoja.def, dib, ajustes);
      if (e.anim !== (excepcion ? 'normal' : nombre)) throw new Error(id + '/' + nombre + ': el selector eligió ' + e.anim);
      vistos.add(e.cuadro);
    }
    const esperados = excepcion ? hoja.def.animaciones.normal.usar : A.usar;
    if (esperados.some(i => !vistos.has(i)) || vistos.size !== esperados.length) throw new Error(id + '/' + nombre + ': el selector omitió cuadros');
    const auxiliares = { habilidad: ['special.png',[0,1,2,3]], dano: ['damaged.png',[0,2]], destruccion: ['destruction.png',[0,2,4,7]] };
    const aux = !clasico ? auxiliares[nombre] : null;
    if (aux && (A.archivo !== aux[0] || A.usar.length !== aux[1].length)) throw new Error(id + '/' + nombre + ': falta enlazar el PNG auxiliar');
    const posiciones = clasico ? posicionesClassic[nombre] : null;
    const img = clasico && ['disparo','habilidad','reaparicion'].includes(nombre) ? extra : principal;
    const indices = clasico && nombre === 'habilidad' ? [0,1,2,3] : A.usar;
    for (const i of indices) {
      const original = packed[nombre] + (aux ? aux[1][i] : i);
      const [x, y] = posiciones ? [posiciones[0] + i, posiciones[1]] : [original % 8, Math.floor(original / 8)];
      // Habilidad usa un dibujo auxiliar propio. Daño y destrucción son
      // recortes de celdas específicas que también existen en aircraft.png.
      const comparacion = aux ? await resolveImagen(id, aux[0]) : img;
      probarCelda(hoja.lienzo(nombre, i), comparacion, aux ? i : x, aux ? 0 : y, id + '/' + nombre + '/' + i);
      if (aux && nombre !== 'habilidad') probarCelda(hoja.lienzo(nombre, i), principal, x, y, id + '/' + nombre + ' vs. original');
      totalCuadros++;
    }
  }
}

function lienzo(avion) {
  const c = document.createElement('canvas'); c.width = 240 * E; c.height = 320 * E;
  const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false;
  return { c, ctx, pintor: crearPintor(ctx, { mascota, escala: E, hojas: { aviones }, perfil: 'alto', medir: true, avion }) };
}
/** Escena tranquila con el avión en el centro y el armamento visible. */
function escena(avion, semilla = 15) {
  const j = crearJuego({ nivel: 6, semilla, avion, premios: { ampliados: true } });
  j.mapa.eventos = []; j.pendientes = []; j.dios = true;
  j.potencia = 4;
  aplicarPremio(j, 'E'); aplicarPremio(j, 'M'); aplicarPremio(j, 'L');
  for (let i = 0; i < 90; i++) paso(j, { ...Q, fuego: i % 9 !== 0 });
  return j;
}

const capturas = {}, informe = [], L = lienzo('lh-classic');
for (const id of IDS_AVIONES) {
  const j = escena(id), local = lienzo(id);
  for (let i = 0; i < 90; i++) { paso(j, Q); local.pintor.partida(j, { alfa: 1, pasos: 0 }); }
  capturas['etapa15-' + id] = local.c.toDataURL();
  const H = AVIONES15[id].habilidad;
  if (H) {
    const antes = j.hab.activa;
    paso(j, { ...Q, habilidad: true });
    for (let i = 0; i < 18; i++) { paso(j, Q); local.pintor.partida(j, { alfa: 1, pasos: 0 }); }
    if (j.hab.activa <= antes) throw new Error(`${id}: la habilidad no se activó`);
    capturas['etapa15-' + id + '-habilidad'] = local.c.toDataURL();
    informe.push(`${id}: ${H.nombre} activa ${j.hab.activa}/${H.duracion} · recarga ${j.hab.recarga}/${H.recarga}`);
  } else informe.push(`${id}: sin habilidad (comportamiento 1.0)`);
  const tintas = new Set(Object.values(aviones[id].def.animaciones).map(a => a.archivo ?? 'aircraft.png'));
  informe.push(`${id}: ${Object.keys(aviones[id].def.animaciones).length} animaciones · ${tintas.size} imágenes · hitbox ${AVIONES15[id].hitbox.w}×${AVIONES15[id].hitbox.h}`);
  L.pintor.partida(j, { alfa: 1, pasos: 0 });
}
// La pantalla de título con selección provisional también se captura (avión desbloqueado).
L.pintor.pantallaTitulo({ t: 40, record: 123450, nivelMax: 8, nivelElegido: 3, mudo: false, modoGrafico: 'mejorado', avion: AVIONES15['lh-omega'] });
capturas['etapa15-titulo-seleccion'] = L.c.toDataURL();

// Rendimiento: 180 cuadros reales de la escena más cargada (Omega con todos los premios).
const M = lienzo('lh-omega'), jm = escena('lh-omega', 17);
const tiempos = [];
for (let i = 0; i < 180; i++) {
  paso(jm, Q);
  const t0 = performance.now(); M.pintor.partida(jm, { alfa: 1, pasos: 0 }); tiempos.push(performance.now() - t0);
}
tiempos.sort((a, b) => a - b);
const prom = tiempos.reduce((a, b) => a + b, 0) / tiempos.length;
informe.push(`rendimiento Omega 180 cuadros: medio ${prom.toFixed(2)} ms · p95 ${tiempos[Math.floor(tiempos.length * 0.95)].toFixed(2)} ms · máx ${tiempos.at(-1).toFixed(2)} ms`);
await fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas, informe: informe.join('\n') }) });
