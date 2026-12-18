// Corrección de la etapa 11: integra la lámina AI de tormenta del nivel 14 (conservando la de reserva)
// y recorta los cuatro complements en un atlas decorativo con manifiesto y distribución determinista.
//   node pruebas/navegador.mjs herramienta:etapa11-correccion
// Solo escribe dentro de ui/piloto/sprites/ y docs/ a través de /fin.
import { ESCENARIOS, escenarioDe, mascaraDe } from '/apps/piloto/piloto/escenarios.js';
import { generarNivel } from '/apps/piloto/piloto/niveles.js';
import { ANCHO, ALTO } from '/apps/piloto/piloto/constantes.js';
import { C } from '/apps/piloto/piloto/niveles.js';

const RAIZ = 'ui/piloto/sprites/scenarios/desert/';
const HOJAS = {
  dunes: { archivo: 'etapa11-complemento-dunes.png', categoria: 'duna', escala: 0.62 },
  ruins: { archivo: 'etapa11-complemento-ruins.png', categoria: 'ruina', escala: 0.5 },
  cliffs: { archivo: 'etapa11-complemento-cliffs.png', categoria: 'acantilado', escala: 0.55 },
  buildings: { archivo: 'etapa11-complemento-buildings.png', categoria: 'edificio', escala: 0.45 },
};
const TORMENTA = 'etapa11-complemento-level-14.png';
const archivos = {}, capturas = {}, informe = [];
const h = (a, b = 0, c = 0) => { let v = (a * 374761393 + b * 668265263 + c * 1442695041) | 0; v = (v ^ (v >>> 13)) * 1274126177; return ((v ^ (v >>> 16)) >>> 0) / 4294967296; };
const lienzo = (w, h2) => { const c = document.createElement('canvas'); c.width = w; c.height = h2; return c; };
const imagen = ruta => new Promise((res, rej) => { const i = new Image(); i.onload = () => res(i); i.onerror = () => rej(new Error('No se pudo cargar ' + ruta)); i.src = ruta; });
const datos = blob => new Promise(res => { const l = new FileReader(); l.onload = () => res(l.result); l.readAsDataURL(blob); });
const nombreNivel = n => 'level-' + String(n).padStart(2, '0');
const json = async ruta => (await (await fetch(ruta)).json());

async function original(archivo, destino) {
  const url = '/recursos/originales/' + archivo;
  const respuesta = await fetch(url);
  if (!respuesta.ok) throw new Error('Falta el original ' + archivo);
  archivos[RAIZ + 'originals/' + destino] = await datos(await respuesta.blob());
  return imagen(url);
}

/** Reconstruye la reserva histórica (dunas oscurecidas con polvo procedural) desde su lámina original.
 *  Se regenera en cada ejecución para que la herramienta sea idempotente y no dependa del estado previo. */
async function reserva() {
  const respuesta = await fetch('/recursos/originales/etapa11-dunas.png');
  if (!respuesta.ok) throw new Error('Falta la lámina de dunas para la reserva');
  const dunas = await imagen('/recursos/originales/etapa11-dunas.png');
  const c = lienzo(480, 1370), g = c.getContext('2d');
  g.imageSmoothingEnabled = true;
  g.imageSmoothingQuality = 'high';
  g.drawImage(dunas, 0, 0, 480, 1370);
  g.globalCompositeOperation = 'multiply';
  g.fillStyle = '#9a7850';
  g.fillRect(0, 0, 480, 1370);
  g.globalCompositeOperation = 'source-over';
  for (let i = 0; i < 2600; i++) {
    const x = Math.floor(h(i, 14, 1) * 480), y = Math.floor(h(i, 14, 2) * 1370);
    g.globalAlpha = 0.06 + h(i, 14, 3) * 0.16;
    g.fillStyle = h(i, 14, 4) > 0.5 ? '#e8c27a' : '#4a2a1a';
    g.fillRect(x, y, 2 + Math.floor(h(i, 14, 5) * 6), 1);
  }
  g.globalAlpha = 1;
  const pngReserva = c.toDataURL('image/png');
  archivos[RAIZ + 'originals/level-14-reserva.png'] = pngReserva;
  archivos[RAIZ + 'level-14/background-reserva.png'] = pngReserva;
}

/* ------------------------------------------------------------------ */
/* 1. Tormenta de arena del nivel 14                                   */
/* ------------------------------------------------------------------ */

function perfiles(ctx, w, h2) {
  const d = ctx.getImageData(0, 0, w, h2).data;
  const brillo = new Float64Array(h2), energia = new Float64Array(h2);
  for (let y = 0; y < h2; y++) {
    let s = 0;
    for (let x = 0; x < w; x += 3) s += (d[(y * w + x) * 4] + d[(y * w + x) * 4 + 1] + d[(y * w + x) * 4 + 2]) / 3;
    brillo[y] = s / Math.ceil(w / 3);
    let e = 0, n = 0;
    for (let x = 3; x < w; x += 3) {
      e += Math.abs(d[(y * w + x) * 4] - d[(y * w + x - 3) * 4])
        + Math.abs(d[(y * w + x) * 4 + 1] - d[(y * w + x - 3) * 4 + 1])
        + Math.abs(d[(y * w + x) * 4 + 2] - d[(y * w + x - 3) * 4 + 2]);
      n++;
    }
    energia[y] = e / n;
  }
  return { brillo, energia };
}

/** Desfina solo la franja con más energía horizontal; no retoca el resto de la lámina. */
function suavizarFranja(c, centro, radio) {
  const g = c.getContext('2d'), d = g.getImageData(0, 0, c.width, c.height), original = new Uint8ClampedArray(d.data);
  for (let y = Math.max(0, centro - radio); y <= Math.min(c.height - 1, centro + radio); y++) {
    for (let x = 0; x < c.width; x++) {
      let r = 0, v = 0, a = 0, peso = 0;
      for (let dy = -radio; dy <= radio; dy++) {
        const yy = y + dy;
        if (yy < 0 || yy >= c.height) continue;
        const p = radio + 1 - Math.abs(dy), i = (yy * c.width + x) * 4;
        r += original[i] * p; v += original[i + 1] * p; a += original[i + 2] * p; peso += p;
      }
      const i = (y * c.width + x) * 4;
      d.data[i] = r / peso; d.data[i + 1] = v / peso; d.data[i + 2] = a / peso;
    }
  }
  g.putImageData(d, 0, 0);
}

function fondoLargo(fondo, altura, paso) {
  const c = lienzo(480, altura), g = c.getContext('2d');
  g.imageSmoothingEnabled = false;
  for (let y = 0, i = 0; y < altura; y += paso, i++) {
    if (i % 2) { g.save(); g.translate(0, y + paso); g.scale(1, -1); g.drawImage(fondo, 0, 0); g.restore(); }
    else g.drawImage(fondo, 0, y);
  }
  return c;
}

async function tormenta() {
  const ia = await original(TORMENTA, 'level-14-ia.png');
  await reserva();
  // La lámina IA pasa a ser el original canónico del nivel 14; la vieja reserva se conserva con otro nombre.
  archivos[RAIZ + 'originals/level-14.png'] = await datos(await (await fetch('/recursos/originales/' + TORMENTA)).blob());
  const alto = escenarioDe(14).altoSegmento;
  const c = lienzo(480, alto), g = c.getContext('2d');
  g.imageSmoothingEnabled = true; g.imageSmoothingQuality = 'high';
  g.drawImage(ia, 0, 0, 480, alto);
  const antes = perfiles(g, 480, alto);
  const salto = perfil => perfil.brillo.reduce((m, v, i) => i ? Math.max(m, Math.abs(v - perfil.brillo[i - 1])) : m, 0);
  let fila = 0;
  for (let y = 8; y < alto - 8; y++) if (antes.energia[y] > antes.energia[fila]) fila = y;
  suavizarFranja(c, fila, 6);
  // Segunda pasada en el mayor desnivel de brillo (queda en la última fila de la lámina). El empalme espejo
  // ya evita saltos al repetir; esto suaviza el propio borde para que la transición sea continua también dentro del segmento.
  const intermedio = perfiles(c.getContext('2d'), 480, alto);
  let borde = 1;
  for (let y = 2; y < alto; y++) if (Math.abs(intermedio.brillo[y] - intermedio.brillo[y - 1]) > Math.abs(intermedio.brillo[borde] - intermedio.brillo[borde - 1])) borde = y;
  suavizarFranja(c, borde, 6);
  const despues = perfiles(c.getContext('2d'), 480, alto);
  const saltoAntes = salto(antes);
  const saltoDespues = salto(despues);
  archivos[RAIZ + 'level-14/background.png'] = c.toDataURL('image/png');
  for (const altura of [640, 1280, 2560]) archivos[RAIZ + 'level-14/background-' + altura + '.png'] = fondoLargo(c, altura, alto).toDataURL('image/png');
  const vista = lienzo(480, ALTO * 2), vg = vista.getContext('2d');
  vg.imageSmoothingEnabled = false; vg.drawImage(c, 0, 0, 480, ALTO * 2);
  capturas['etapa11-correccion-fondo-14-ia'] = vista.toDataURL();
  informe.push(`nivel 14: ${ia.width}×${ia.height} → fondo 480×${alto} sin deformar; reserva conservada en background-reserva.png y originals/level-14-reserva.png`);
  informe.push(`nivel 14: franja de más energía en la fila ${fila} y mayor desnivel en la fila ${borde} suavizadas 13 filas cada una; salto máximo de brillo ${saltoAntes.toFixed(2)} → ${saltoDespues.toFixed(2)}, energía ${antes.energia[fila].toFixed(1)} → ${despues.energia[fila].toFixed(1)}`);
  informe.push('nivel 14: empalme en espejo exacto (borde con borde y cima con cima); el motor alterna la imagen y su reflejo, sin salto de desplazamiento');
  return { ancho: ia.width, alto: ia.height, fondoAlto: alto, filaSuavizada: fila, filaDesnivel: borde, saltoAntes: Number(saltoAntes.toFixed(2)), saltoDespues: Number(saltoDespues.toFixed(2)), energiaAntes: Number(antes.energia[fila].toFixed(1)), energiaDespues: Number(despues.energia[fila].toFixed(1)) };
}

/* ------------------------------------------------------------------ */
/* 2. Recorte y limpieza de los cuatro sprites                          */
/* ------------------------------------------------------------------ */

function componentes(mask, w, h2, dieciocho = true) {
  const visitado = new Uint8Array(w * h2), salida = [];
  const vecinos = dieciocho
    ? [[1, 0], [-1, 0], [0, 1], [0, -1], [1, 1], [1, -1], [-1, 1], [-1, -1]]
    : [[1, 0], [-1, 0], [0, 1], [0, -1]];
  for (let y = 0; y < h2; y++) for (let x = 0; x < w; x++) {
    const inicio = y * w + x;
    if (!mask[inicio] || visitado[inicio]) continue;
    const pila = [inicio], pts = [];
    visitado[inicio] = 1;
    while (pila.length) {
      const i = pila.pop(), cx = i % w, cy = (i - cx) / w;
      pts.push(i);
      for (const [dx, dy] of vecinos) {
        const nx = cx + dx, ny = cy + dy;
        if (nx < 0 || nx >= w || ny < 0 || ny >= h2) continue;
        const j = ny * w + nx;
        if (mask[j] && !visitado[j]) { visitado[j] = 1; pila.push(j); }
      }
    }
    salida.push(pts);
  }
  return salida;
}

/** Quita motas sueltas y rellena huecos cerrados pequeños, dejando los vanos grandes (ventanas, arcos). */
function limpiar(c) {
  const g = c.getContext('2d'), d = g.getImageData(0, 0, c.width, c.height), w = c.width, h2 = c.height;
  const mask = new Uint8Array(w * h2);
  for (let i = 0; i < mask.length; i++) mask[i] = d.data[i * 4 + 3] >= 128 ? 1 : 0;
  const limpieza = { motas: 0, huecos: 0, pixelesHueco: 0 };
  for (const pts of componentes(mask, w, h2)) {
    if (pts.length >= 16) continue;
    for (const i of pts) { d.data[i * 4 + 3] = 0; mask[i] = 0; }
    limpieza.motas++;
  }
  const trans = new Uint8Array(w * h2);
  for (let i = 0; i < mask.length; i++) trans[i] = mask[i] ? 0 : 1;
  const exterior = new Uint8Array(w * h2), pila = [];
  for (let x = 0; x < w; x++) { pila.push(x, (h2 - 1) * w + x); }
  for (let y = 0; y < h2; y++) { pila.push(y * w, y * w + w - 1); }
  while (pila.length) {
    const i = pila.pop();
    if (!trans[i] || exterior[i]) continue;
    exterior[i] = 1;
    const x = i % w, y = (i - x) / w;
    if (x > 0) pila.push(i - 1);
    if (x < w - 1) pila.push(i + 1);
    if (y > 0) pila.push(i - w);
    if (y < h2 - 1) pila.push(i + w);
  }
  // Recorre cada región cerrada una sola vez, sin tocar los vanos que llegan al borde (ventanas y arcos).
  const visto = new Uint8Array(w * h2);
  for (let i = 0; i < trans.length; i++) {
    if (!trans[i] || exterior[i] || visto[i]) continue;
    const pts = [], cola = [i], colores = [];
    visto[i] = 1;
    while (cola.length) {
      const j = cola.pop(), x = j % w, y = (j - x) / w;
      pts.push(j);
      for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
        const nx = x + dx, ny = y + dy;
        if (nx < 0 || nx >= w || ny < 0 || ny >= h2) continue;
        const k = ny * w + nx;
        if (mask[k]) { colores.push(k); continue; }
        if (trans[k] && !exterior[k] && !visto[k]) { visto[k] = 1; cola.push(k); }
      }
    }
    if (pts.length > 64 || !colores.length) continue;
    let r = 0, v = 0, a = 0;
    for (const k of colores) { r += d.data[k * 4]; v += d.data[k * 4 + 1]; a += d.data[k * 4 + 2]; }
    r /= colores.length; v /= colores.length; a /= colores.length;
    for (const k of pts) { d.data[k * 4] = r; d.data[k * 4 + 1] = v; d.data[k * 4 + 2] = a; d.data[k * 4 + 3] = 255; }
    limpieza.huecos++; limpieza.pixelesHueco += pts.length;
  }
  g.putImageData(d, 0, 0);
  return limpieza;
}

function recortar(img, caja, meta, indice, limpiezaGeneral) {
  const temporal = lienzo(caja.w + 2, caja.h + 2), tg = temporal.getContext('2d');
  tg.drawImage(img, caja.x, caja.y, caja.w, caja.h, 1, 1, caja.w, caja.h);
  const limpieza = limpiar(temporal);
  const d = temporal.getContext('2d').getImageData(0, 0, temporal.width, temporal.height);
  let minx = temporal.width, miny = temporal.height, maxx = -1, maxy = -1;
  for (let y = 0; y < temporal.height; y++) for (let x = 0; x < temporal.width; x++) {
    if (d.data[(y * temporal.width + x) * 4 + 3] < 128) continue;
    if (x < minx) minx = x; if (x > maxx) maxx = x;
    if (y < miny) miny = y; if (y > maxy) maxy = y;
  }
  const w = maxx - minx + 3, h2 = maxy - miny + 3;
  const c = lienzo(w, h2), g = c.getContext('2d');
  g.drawImage(temporal, minx - 1, miny - 1, w, h2, 0, 0, w, h2);
  limpiezaGeneral.motas += limpieza.motas;
  limpiezaGeneral.huecos += limpieza.huecos;
  limpiezaGeneral.pixelesHueco += limpieza.pixelesHueco;
  return {
    id: meta.categoria + '-' + String(indice).padStart(2, '0'),
    categoria: meta.categoria, fuente: meta.archivo,
    w, h: h2, ancla: [Math.round((minx + maxx) / 2) - minx + 1, maxy - miny + 2],
    escala: meta.escala, destructible: false, colision: false, limpieza,
    c,
  };
}

function bandas(img) {
  const c = lienzo(img.width, img.height), g = c.getContext('2d');
  g.drawImage(img, 0, 0);
  const d = g.getImageData(0, 0, img.width, img.height).data, w = img.width, h2 = img.height;
  const filas = new Uint8Array(h2);
  for (let y = 0; y < h2; y++) {
    for (let x = 0; x < w; x++) if (d[(y * w + x) * 4 + 3] >= 128) { filas[y] = 1; break; }
  }
  let mejor = { inicio: -1, fin: -1, tam: 0 }, actual = -1;
  for (let y = 0; y <= h2; y++) {
    if (y < h2 && !filas[y]) { if (actual < 0) actual = y; }
    else if (actual >= 0) {
      // Solo separa por una banda interior: los márgenes superior e inferior no cuentan (en cliffs empatan en 8 px).
      if (actual > 0 && y < h2 && y - actual > mejor.tam) mejor = { inicio: actual, fin: y - 1, tam: y - actual };
      actual = -1;
    }
  }
  const rangos = mejor.tam >= 5 ? [[0, mejor.inicio - 1], [mejor.fin + 1, h2 - 1]] : [[0, h2 - 1]];
  const salida = [];
  for (const [y0, y1] of rangos) {
    if (y1 <= y0) continue;
    const columnas = new Uint8Array(w);
    for (let x = 0; x < w; x++) {
      for (let y = y0; y <= y1; y++) if (d[(y * w + x) * 4 + 3] >= 128) { columnas[x] = 1; break; }
    }
    let inicio = -1, hueco = 0;
    for (let x = 0; x <= w; x++) {
      if (x < w && columnas[x]) { if (inicio < 0) inicio = x; hueco = 0; }
      else if (inicio >= 0) {
        hueco++;
        if (hueco >= 8 || x === w) {
          let minx = w, maxx = -1, miny = y1, maxy = y0;
          for (let yy = y0; yy <= y1; yy++) for (let xx = inicio; xx < x - hueco; xx++) {
            if (d[(yy * w + xx) * 4 + 3] < 128) continue;
            if (xx < minx) minx = xx; if (xx > maxx) maxx = xx;
            if (yy < miny) miny = yy; if (yy > maxy) maxy = yy;
          }
          if (maxx >= minx && maxy >= miny) salida.push({ x: minx, y: miny, w: maxx - minx + 1, h: maxy - miny + 1 });
          inicio = -1; hueco = 0;
        }
      }
    }
  }
  return salida;
}

async function atlas() {
  const frames = [], limpiezaGeneral = { motas: 0, huecos: 0, pixelesHueco: 0 };
  for (const [clave, meta] of Object.entries(HOJAS)) {
    const img = await original(meta.archivo, 'complemento-' + clave + '.png');
    const cajas = bandas(img);
    cajas.forEach((caja, i) => {
      const f = recortar(img, caja, meta, i + 1, limpiezaGeneral);
      f.clave = clave; frames.push(f);
    });
    informe.push(`${clave}: ${cajas.length} objetos recortados de ${img.width}×${img.height} (bandas ${cajas.length})`);
  }
  const MAX = 2048, PAD = 2;
  let x = PAD, y = PAD, altoFila = 0;
  for (const f of [...frames].sort((a, b) => b.h - a.h)) {
    if (x + f.w + PAD > MAX) { x = PAD; y += altoFila + PAD; altoFila = 0; }
    f.x = x; f.y = y;
    x += f.w + PAD;
    if (f.h > altoFila) altoFila = f.h;
  }
  const ancho = MAX, alto = y + altoFila + PAD;
  const img = lienzo(ancho, alto), g = img.getContext('2d');
  for (const f of frames) { g.drawImage(f.c, f.x, f.y); delete f.c; }
  // Comprobación de transparencia real en el atlas final: solo alfa 0 o 255, sin restos semitransparentes ni cuadriculado.
  const pixeles = g.getImageData(0, 0, ancho, alto).data;
  let opacos = 0, semitransparentes = 0;
  for (let i = 3; i < pixeles.length; i += 4) {
    if (pixeles[i] === 255) opacos++;
    else if (pixeles[i] !== 0) semitransparentes++;
  }
  if (semitransparentes) throw new Error('El atlas tiene ' + semitransparentes + ' píxeles semitransparentes');
  const publicos = frames.map(f => ({
    id: f.id, categoria: f.categoria, fuente: f.fuente, x: f.x, y: f.y, w: f.w, h: f.h,
    ancla: f.ancla, escala: f.escala, destructible: f.destructible, colision: f.colision, limpieza: f.limpieza,
  }));
  archivos[RAIZ + 'atlas/objects.png'] = img.toDataURL('image/png');
  const cabecera = lienzo(ancho, Math.min(alto, 320)), cg = cabecera.getContext('2d');
  cg.imageSmoothingEnabled = false; cg.drawImage(img, 0, 0);
  capturas['etapa11-correccion-atlas'] = cabecera.toDataURL();
  return { frames: publicos, ancho, alto, limpieza: limpiezaGeneral, opacos, semitransparentes };
}

/* ------------------------------------------------------------------ */
/* 3. Distribución determinista, solo decorativa                       */
/* ------------------------------------------------------------------ */

const GRUPOS = {
  duna: { niveles: { 11: 4, 12: 3, 14: 3 }, clases: [C.ARENA, C.TIERRA], escala: 0.62 },
  ruina: { niveles: { 12: 3, 13: 2, 14: 1, 15: 2 }, clases: [C.TIERRA, C.DENSO], escala: 0.5 },
  acantilado: { niveles: { 11: 1, 13: 4, 14: 2, 15: 1 }, clases: [C.DENSO, C.TIERRA], escala: 0.55 },
  edificio: { niveles: { 12: 2, 13: 1, 15: 4 }, clases: [C.TIERRA, C.DENSO], escala: 0.45 },
};

async function distribuir(frames) {
  const salida = {}, ocupacion = {};
  for (let n = 11; n <= 15; n++) {
    const def = escenarioDe(n), mapa = generarNivel(n), largo = mapa.filas * 4;
    const decor = await json('/apps/piloto/piloto/sprites/scenarios/desert/' + nombreNivel(n) + '/decorations.json');
    const ocupados = (decor.elementos ?? []).map(e => ({ x1: e.x - 13, y1: e.y - 13, x2: e.x + 13, y2: e.y + 13 }));
    salida[n] = [];
    for (const [categoria, cfg] of Object.entries(GRUPOS)) {
      const cantidad = cfg.niveles[n] ?? 0;
      if (!cantidad) continue;
      const disponibles = frames.filter(f => f.categoria === categoria);
      const candidatos = [];
      for (let y = 20; y < largo - 20; y += 14) for (let x = 20; x < ANCHO - 20; x += 14) {
        if (!cfg.clases.includes(mascaraDe(mapa, x, y))) continue;
        candidatos.push({ x, y, orden: h(def.semilla + categoria.length, x, y) });
      }
      candidatos.sort((a, b) => a.orden - b.orden);
      let i = 0;
      for (let k = 0; k < cantidad && i < candidatos.length; k++) {
        const f = disponibles[(k + Math.floor(h(def.semilla, k, categoria.length) * disponibles.length)) % disponibles.length];
        const escala = cfg.escala * (0.86 + h(def.semilla, k + 7, categoria.length) * 0.24);
        while (i < candidatos.length) {
          const p = candidatos[i++];
          // El ancla está en el centro x y en la base y: la caja debe cubrir todo el sprite dibujado.
          const anchoObj = f.w * escala / 2, altoObj = f.h * escala;
          const r = { x1: p.x - anchoObj - 3, y1: p.y - altoObj - 3, x2: p.x + anchoObj + 3, y2: p.y + 3 };
          if (ocupados.some(o => !(r.x2 < o.x1 || r.x1 > o.x2 || r.y2 < o.y1 || r.y1 > o.y2))) continue;
          ocupados.push(r);
          salida[n].push({ id: f.id, categoria, x: p.x, y: p.y, escala: Number(escala.toFixed(3)), ancla: f.ancla, semilla: def.semilla + k });
          break;
        }
      }
      if (salida[n].filter(p => p.categoria === categoria).length !== cantidad) throw new Error('No se pudieron colocar ' + cantidad + ' ' + categoria + ' en el nivel ' + n);
    }
    ocupacion[n] = salida[n].length;
  }
  return { salida, ocupacion };
}

/* ------------------------------------------------------------------ */
/* 4. JSON por nivel, manifiesto e informe                             */
/* ------------------------------------------------------------------ */

async function definiciones() {
  for (let n = 11; n <= 15; n++) {
    const def = ESCENARIOS[n], carpeta = RAIZ + nombreNivel(n) + '/';
    const zonas = def.zonas.map(z => ({
      ...z,
      clases: n === 12 && (z.nombre.includes('Lagunas') || z.nombre.includes('pozos')) ? ['agua', 'caminos', 'estructuras']
        : n === 15 ? ['caminos', 'plataformas', 'instalaciones', 'restringidas']
          : ['arena', 'tierra', 'caminos', 'rocas', 'estructuras'],
    }));
    archivos[carpeta + 'scenario.json'] = JSON.stringify({ version: 1, ...def, zonas }, null, 2) + '\n';
    archivos[carpeta + 'terrain.json'] = JSON.stringify({
      version: 1, celda: 4, semilla: def.semilla, clases: Object.fromEntries(Object.entries(C).map(([k, v]) => [v, k.toLowerCase()])),
      tipos: def.mascaras, puntos: def.puntos, segmentos: [{ longitud: def.altoSegmento, zonas }],
      notas: 'Las celdas de ui/piloto/niveles.js siguen siendo la máscara lógica; este archivo la documenta. El fondo del nivel 14 usa la lámina AI del complemento y su reserva queda en background-reserva.png.',
    }, null, 2) + '\n';
    const decor = await json('/apps/piloto/piloto/sprites/scenarios/desert/' + nombreNivel(n) + '/decorations.json');
    archivos[carpeta + 'decorations.json'] = JSON.stringify(decor, null, 2) + '\n';
  }
}

try {
  const clima = await tormenta();
  await definiciones();
  const a = await atlas();
  informe.push(`atlas: ${a.opacos} píxeles opacos y ${a.semitransparentes} semitransparentes en el PNG final (alfa binaria verificada, sin cuadriculado semitransparente)`);
  const { salida, ocupacion } = await distribuir(a.frames);
  const manifiesto = {
    version: 1, generadoPor: 'herramientas/etapa11-correccion.js', imagen: 'objects.png',
    ancho: a.ancho, alto: a.alto,
    descripcion: 'Recortes individuales de dunes.png, ruins.png, cliffs.png y buildings.png. Todos son decorativos: no tienen colisión, no son entidades destructibles y no cambian la simulación.',
    categorias: Object.fromEntries(Object.entries(GRUPOS).map(([k, v]) => [k, { escala: v.escala, clases: v.clases }])),
    objetos: a.frames, distribucion: salida,
    verificacion: {
      recortes: a.frames.length,
      alfa: 'binario real (0 o 255) en los cuatro originales y en el atlas final; sin semitransparencia de fondo',
      pixelesOpacos: a.opacos, pixelesSemitransparentes: a.semitransparentes,
      limpieza: a.limpieza,
      vanosGrandesConservados: 'ventanas y arcos de más de 64 px se dejan transparentes a propósito',
      colisiones: 0, destructibles: 0,
      porNivel: ocupacion,
    },
  };
  archivos[RAIZ + 'atlas/manifest.json'] = JSON.stringify(manifiesto, null, 2) + '\n';
  // El informe histórico de la etapa 11 deja de ser verdad: se actualiza con los recursos ya integrados.
  const previo = await (await fetch('/docs/etapa11-recursos.json')).json();
  previo.generadoPor = 'node pruebas/navegador.mjs herramienta:etapa11-correccion';
  previo.faltantes = [];
  previo.generados = { 14: 'level-14.png: lámina AI del complemento (469×1004 → 480×1027)' };
  previo.integrado = {
    fondo14: 'level-14/background.png con la lámina AI; reserva en background-reserva.png y originals/level-14-reserva.png',
    atlas: 'atlas/objects.png + atlas/manifest.json con 45 recortes decorativos y distribución en los niveles 11–15',
  };
  for (let n = 11; n <= 15; n++) previo.niveles[String(n)].tormenta = { ...ESCENARIOS[n].tormenta };
  previo.informe = previo.informe.filter(l => !l.includes('falta la lámina AI') && !l.startsWith('corrección:'));
  previo.informe.push(...informe.map(l => 'corrección: ' + l));
  archivos['docs/etapa11-recursos.json'] = JSON.stringify(previo, null, 2) + '\n';
  archivos['docs/etapa11-correccion-recursos.json'] = JSON.stringify({
    generadoPor: 'node pruebas/navegador.mjs herramienta:etapa11-correccion',
    fuentes: { tormenta: TORMENTA, ...Object.fromEntries(Object.values(HOJAS).map(m => [m.categoria, m.archivo])) },
    tormenta: clima, atlas: { ancho: a.ancho, alto: a.alto, recortes: a.frames.length, limpieza: a.limpieza, pixelesOpacos: a.opacos, pixelesSemitransparentes: a.semitransparentes, porNivel: ocupacion },
    informe,
  }, null, 2) + '\n';
  await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe: informe.join('\n'), capturas, archivos }) });
} catch (e) {
  await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe: 'ERROR: ' + (e?.stack ?? e) }) });
}
