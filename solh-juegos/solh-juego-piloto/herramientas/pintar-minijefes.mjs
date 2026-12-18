#!/usr/bin/env node
// Etapa 13: sprites de minijefes dibujados en píxeles, sin dependencias externas.
// Lee las definiciones existentes; no altera identidad, anclas, hitboxes ni animaciones.
import { readFile, readdir, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { deflateSync } from 'node:zlib';

const raiz = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui', 'piloto', 'sprites', 'minibosses');
const CELDA = 160;
const paletas = {
  mar: ['#1b303b', '#416c7a', '#82b9c6', '#dff4ef', '#ffc45b'],
  selva: ['#253723', '#547545', '#91b66b', '#e6edbd', '#ffd15c'],
  desierto: ['#443523', '#9a7544', '#d9b578', '#f3e4bd', '#ffda68'],
  noche: ['#29213e', '#504578', '#9288c4', '#e0d8ff', '#ff69ce'],
};
const tipos = {
  lancha: 'barco', submarino: 'submarino', crucero: 'barcoGrande', acorazado: 'barcoGrande',
  destructor: 'barcoGrande', hidroavion: 'avion', bombardero: 'avionGrande', furtivo: 'furtivo',
  helicoptero: 'helicoptero', tanque: 'tanque', anfibia: 'anfibio', tren: 'tren',
  experimental: 'energia', energia: 'energia', fortaleza: 'fortaleza',
};
const colorEstado = (nombre, estado) => {
  const p = paletas[nombre];
  if (['danoCritico', 'derrota', 'destruccion'].includes(estado)) return [p[0], '#842d28', '#e36a47', '#ffd36a', '#fff0ae'];
  if (estado === 'recompensa') return [p[0], '#88712d', '#dcbf62', '#fff0ae', '#ffffff'];
  if (estado === 'eliminacion' || estado === 'esperando') return [p[0], '#3d424a', '#69717a', '#b2bac0', '#d8dce0'];
  if (['presentacion', 'transicionFase'].includes(estado)) return [p[0], p[1], p[2], '#ffffff', p[4]];
  return p;
};

function lienzo(ancho, alto) {
  const pix = Buffer.alloc(ancho * alto * 4);
  const color = c => [c.slice(1, 3), c.slice(3, 5), c.slice(5, 7)].map(x => Number.parseInt(x, 16));
  const punto = (x, y, c) => {
    x = Math.round(x); y = Math.round(y);
    if (x < 0 || y < 0 || x >= ancho || y >= alto) return;
    const i = (y * ancho + x) * 4, rgb = color(c);
    pix[i] = rgb[0]; pix[i + 1] = rgb[1]; pix[i + 2] = rgb[2]; pix[i + 3] = 255;
  };
  const caja = (x0, y0, x1, y1, c) => {
    for (let y = Math.ceil(Math.min(y0, y1)); y <= Math.floor(Math.max(y0, y1)); y++)
      for (let x = Math.ceil(Math.min(x0, x1)); x <= Math.floor(Math.max(x0, x1)); x++) punto(x, y, c);
  };
  const poligono = (puntos, c) => {
    const ys = puntos.map(p => p[1]), xs = puntos.map(p => p[0]);
    for (let y = Math.ceil(Math.min(...ys)); y <= Math.floor(Math.max(...ys)); y++) {
      const cortes = [];
      for (let i = 0; i < puntos.length; i++) {
        const [x1, y1] = puntos[i], [x2, y2] = puntos[(i + 1) % puntos.length];
        if ((y1 <= y && y2 > y) || (y2 <= y && y1 > y)) cortes.push(x1 + (y - y1) * (x2 - x1) / (y2 - y1));
      }
      cortes.sort((a, b) => a - b);
      for (let i = 0; i + 1 < cortes.length; i += 2) caja(Math.ceil(cortes[i]), y, Math.floor(cortes[i + 1]), y, c);
    }
  };
  const linea = (x0, y0, x1, y1, c, grosor = 1) => {
    let x = Math.round(x0), y = Math.round(y0), dx = Math.abs(Math.round(x1) - x), sx = x < x1 ? 1 : -1;
    let dy = -Math.abs(Math.round(y1) - y), sy = y < y1 ? 1 : -1, error = dx + dy;
    while (true) {
      caja(x - Math.floor(grosor / 2), y - Math.floor(grosor / 2), x + Math.floor(grosor / 2), y + Math.floor(grosor / 2), c);
      if (x === Math.round(x1) && y === Math.round(y1)) break;
      const e2 = error * 2;
      if (e2 >= dy) { error += dy; x += sx; }
      if (e2 <= dx) { error += dx; y += sy; }
    }
  };
  const elipse = (cx, cy, rx, ry, c) => {
    for (let y = Math.floor(cy - ry); y <= Math.ceil(cy + ry); y++) for (let x = Math.floor(cx - rx); x <= Math.ceil(cx + rx); x++)
      if (((x - cx) ** 2) / (rx * rx) + ((y - cy) ** 2) / (ry * ry) <= 1) punto(x, y, c);
  };
  return { pix, caja, poligono, linea, elipse, punto };
}

const crcTabla = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
function crc32(datos) {
  let c = 0xffffffff;
  for (const byte of datos) c = crcTabla[(c ^ byte) & 255] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(tipo, datos) {
  const etiqueta = Buffer.from(tipo), cuerpo = Buffer.concat([etiqueta, datos]), cabecera = Buffer.alloc(4), suma = Buffer.alloc(4);
  cabecera.writeUInt32BE(datos.length); suma.writeUInt32BE(crc32(cuerpo));
  return Buffer.concat([cabecera, cuerpo, suma]);
}
function png(ancho, alto, pix) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(ancho, 0); ihdr.writeUInt32BE(alto, 4); ihdr[8] = 8; ihdr[9] = 6;
  const filas = Buffer.alloc(alto * (1 + ancho * 4));
  for (let y = 0; y < alto; y++) pix.copy(filas, y * (1 + ancho * 4) + 1, y * ancho * 4, (y + 1) * ancho * 4);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(filas)), chunk('IEND', Buffer.alloc(0))]);
}

function dibujarCasco(ctx, forma, x0, y0, x1, y1, p) {
  const { caja: r, poligono: poly, linea: l, elipse: e } = ctx, [tinta, base, medio, luz] = p;
  const cx = (x0 + x1) / 2, w = x1 - x0, h = y1 - y0;
  const polyInterior = puntos => { poly(puntos, tinta); poly(puntos.map(([x, y]) => [cx + (x - cx) * .83, (y0 + y1) / 2 + (y - (y0 + y1) / 2) * .83]), base); };
  if (['barco', 'barcoGrande', 'submarino', 'anfibio'].includes(forma)) {
    if (forma === 'submarino') {
      e(cx, (y0 + y1) / 2, w * .42, h * .30, tinta); e(cx, (y0 + y1) / 2, w * .35, h * .23, base);
      r(cx - w * .09, y0 + h * .22, cx + w * .09, y0 + h * .42, medio);
      r(cx - w * .22, y0 + h * .37, cx + w * .22, y0 + h * .42, luz);
      l(cx, y0 + h * .18, cx, y0 + h * .08, luz, 2);
      for (let x = cx - w * .23; x <= cx + w * .23; x += 8) r(x, y0 + h * .47, x + 2, y0 + h * .49, luz);
    } else {
      const puntos = forma === 'barcoGrande'
        ? [[cx, y0], [x1, y0 + h * .20], [x1 - 2, y1 - h * .18], [cx + w * .28, y1], [cx - w * .28, y1], [x0 + 2, y1 - h * .18], [x0, y0 + h * .20]]
        : [[cx, y0], [x1, y0 + h * .22], [x1 - w * .13, y1 - h * .16], [cx, y1], [x0 + w * .13, y1 - h * .16], [x0, y0 + h * .22]];
      polyInterior(puntos);
      if (forma === 'anfibio') {
        r(x0 - 1, y0 + h * .74, x0 + w * .16, y0 + h * .85, medio);
        r(x1 - w * .16, y0 + h * .74, x1 + 1, y0 + h * .85, medio);
      }
      r(cx - w * .17, y0 + h * .20, cx + w * .17, y0 + h * .44, medio);
      r(cx - w * .11, y0 + h * .25, cx + w * .11, y0 + h * .31, luz);
      l(x0 + w * .18, y0 + h * .55, x1 - w * .18, y0 + h * .55, luz, 2);
      l(x0 + w * .22, y1 - h * .18, x1 - w * .22, y1 - h * .18, tinta, 2);
      if (forma === 'barcoGrande') for (const x of [cx - w * .3, cx + w * .3]) r(x - 3, y0 + h * .28, x + 3, y0 + h * .35, luz);
    }
  } else if (['avion', 'avionGrande', 'furtivo'].includes(forma)) {
    const alas = forma === 'furtivo' ? [[cx, y0], [cx + w * .48, y0 + h * .43], [cx + w * .36, y0 + h * .55], [cx + w * .30, y1], [cx - w * .30, y1], [cx - w * .36, y0 + h * .55], [cx - w * .48, y0 + h * .43]]
      : [[cx - 5, y0 + h * .30], [x1, y0 + h * .57], [x1 - 4, y0 + h * .71], [cx + 5, y0 + h * .60], [cx + 4, y1], [cx - 4, y1], [cx - 5, y0 + h * .60], [x0 + 4, y0 + h * .71], [x0, y0 + h * .57]];
    polyInterior(alas);
    r(cx - w * .10, y0 + h * .15, cx + w * .10, y1 - h * .06, medio);
    r(cx - w * .06, y0 + h * .20, cx + w * .06, y0 + h * .32, luz);
    l(cx - w * .12, y0 + h * .73, cx + w * .12, y0 + h * .73, tinta, 2);
    if (forma === 'avionGrande') for (const x of [cx - w * .24, cx + w * .24]) e(x, y0 + h * .62, 4, 3, luz);
  } else if (forma === 'helicoptero') {
    r(cx - w * .28, y0 + h * .32, cx + w * .28, y0 + h * .72, tinta);
    r(cx - w * .21, y0 + h * .38, cx + w * .21, y0 + h * .65, base);
    e(cx, y0 + h * .36, w * .13, h * .11, medio); e(cx, y0 + h * .36, w * .08, h * .07, luz);
    r(cx - w * .44, y0 + h * .18, cx + w * .44, y0 + h * .22, tinta);
    r(cx - 2, y0 + h * .12, cx + 2, y0 + h * .28, luz);
    r(cx + w * .24, y0 + h * .64, x1, y0 + h * .69, medio);
    r(x1 - 2, y0 + h * .55, x1 + 2, y0 + h * .78, luz);
    l(cx - w * .34, y0 + h * .78, cx + w * .34, y0 + h * .78, tinta, 2);
  } else if (['tanque', 'fortaleza'].includes(forma)) {
    r(x0, y0 + h * .20, x1, y1 - h * .06, tinta);
    r(x0 + 3, y0 + h * .25, x1 - 3, y1 - h * .11, base);
    for (let x = x0 + 5; x < x1 - 4; x += 8) e(x, y1 - h * .10, 3, 3, luz);
    r(cx - w * .28, y0 + h * .12, cx + w * .28, y0 + h * .52, tinta);
    r(cx - w * .21, y0 + h * .18, cx + w * .21, y0 + h * .45, medio);
    r(cx - 2, y0 + h * .06, cx + 2, y0 + h * .25, luz);
    r(x0 + w * .2, y0 + h * .52, x1 - w * .2, y0 + h * .57, luz);
    if (forma === 'fortaleza') for (const x of [x0 + w * .18, x1 - w * .18]) r(x - 3, y0 + h * .25, x + 3, y0 + h * .34, luz);
  } else if (forma === 'tren') {
    for (let i = 0; i < 3; i++) {
      const a = x0 + i * w / 3, b = x0 + (i + 1) * w / 3;
      r(a, y0 + h * .18, b, y1 - h * .12, tinta); r(a + 2, y0 + h * .23, b - 2, y1 - h * .17, i === 1 ? base : medio);
      r(a + 4, y0 + h * .30, b - 4, y0 + h * .39, luz);
      e(a + w / 6, y1 - h * .10, 3, 3, tinta);
    }
    l(x0, y1 - h * .04, x1, y1 - h * .04, luz, 2);
  } else { // unidades experimentales de energía
    polyInterior([[cx, y0], [x1, y0 + h * .25], [x1 - w * .14, y1 - h * .12], [cx, y1], [x0 + w * .14, y1 - h * .12], [x0, y0 + h * .25]]);
    r(cx - w * .08, y0 + h * .22, cx + w * .08, y1 - h * .22, luz);
    l(x0 + w * .22, y0 + h * .52, x1 - w * .22, y0 + h * .52, medio, 2);
    for (const y of [y0 + h * .32, y0 + h * .72]) { r(x0 + w * .2, y - 1, x0 + w * .3, y + 1, luz); r(x1 - w * .3, y - 1, x1 - w * .2, y + 1, luz); }
  }
  // Un destello lateral evita que el casco se lea como un bloque plano.
  l(x0 + w * .18, y0 + h * .17, x0 + w * .18, y0 + h * .30, luz, 2);
}

function dibujarComponente(ctx, c, frame, p) {
  // La hoja está a escala 2: los centros se duplican y el tamaño lógico pasa a semiextensión de atlas.
  const cx = CELDA / 2 + c.dx * 2, cy = CELDA / 2 + c.dy * 2, rx = Math.max(2, c.w), ry = Math.max(2, c.h);
  const tono = frame % 2 ? p[4] : p[3];
  ctx.caja(cx - rx, cy - ry, cx + rx, cy + ry, p[0]);
  ctx.caja(cx - rx + 2, cy - ry + 2, cx + rx - 2, cy + ry - 2, p[1]);
  if (c.sprite === 'turrets') {
    ctx.caja(cx - rx * .45, cy - ry * .35, cx + rx * .45, cy + ry * .35, p[2]);
    ctx.caja(cx - 1, cy - ry, cx + 1, cy + ry * .12, tono);
  } else if (c.sprite === 'engines') {
    ctx.caja(cx - rx * .5, cy - ry * .45, cx + rx * .5, cy + ry * .45, p[0]);
    ctx.caja(cx - rx * .25, cy - ry * .2, cx + rx * .25, cy + ry * .2, tono);
  } else {
    ctx.caja(cx - rx * .5, cy - ry * .5, cx + rx * .5, cy + ry * .5, p[2]);
    ctx.punto(cx, cy, tono);
  }
}

function dibujarMarco(def, estado, cuadro) {
  const ctx = lienzo(CELDA, CELDA), { caja: r, linea: l, punto: dot } = ctx;
  const p = colorEstado(def.capitulo, estado), forma = tipos[def.tipo] || 'avion';
  const cx = CELDA / 2, w = def.tamano.w * 2, h = def.tamano.h * 2;
  if (estado === 'eliminacion') {
    r(cx - w * .30, CELDA / 2 - h * .28, cx + w * .30, CELDA / 2 + h * .28, p[1]);
    r(cx - w * .20, CELDA / 2 - h * .18, cx + w * .20, CELDA / 2 + h * .18, p[2]);
    return ctx.pix;
  }
  if (estado === 'esperando') {
    const tenue = [p[0], p[1], p[0], p[1]];
    dibujarCasco(ctx, forma, cx - w * .76, CELDA / 2 - h * .70, cx + w * .76, CELDA / 2 + h * .70, tenue);
    return ctx.pix;
  }
  dibujarCasco(ctx, forma, cx - w / 2, CELDA / 2 - h / 2, cx + w / 2, CELDA / 2 + h / 2, p);
  for (const c of def.componentes) {
    if ((estado === 'destruccion' || estado === 'derrota') && (c.id.endsWith('Der') || c.id.endsWith('2'))) {
      const x = cx + c.dx * 2, y = CELDA / 2 + c.dy * 2;
      r(x - c.w, y - c.h, x + c.w, y + c.h, p[0]);
      l(x - c.w, y - c.h, x + c.w, y + c.h, p[2], 2);
    } else dibujarComponente(ctx, c, cuadro, p);
  }
  const motor = cuadro % 2 ? p[3] : p[4];
  r(cx - w * .34, CELDA / 2 + h * .36, cx - w * .24, CELDA / 2 + h * .41, motor);
  r(cx + w * .24, CELDA / 2 + h * .36, cx + w * .34, CELDA / 2 + h * .41, motor);
  if (estado === 'presentacion' || estado === 'transicionFase') l(cx - w / 2, CELDA / 2 - h / 2 - 4, cx + w / 2, CELDA / 2 - h / 2 - 4, p[4], 3);
  if (estado === 'recompensa') {
    l(cx, CELDA / 2 - h / 2 - 8, cx, CELDA / 2 - h / 2 + 8, p[4], 3);
    l(cx - 8, CELDA / 2 - h / 2, cx + 8, CELDA / 2 - h / 2, p[4], 3);
  }
  if (estado === 'destruccion') {
    const y = CELDA / 2 - h * .45;
    for (let k = 0; k < 3; k++) { dot(cx - 12 + cuadro * 5 + k * 12, y + (k % 2) * 6, p[4]); dot(cx + 14 - cuadro * 4 - k * 9, y + 15 + k * 3, p[3]); }
  }
  return ctx.pix;
}

async function pintarCompartido() {
  const carpeta = join(raiz, 'shared'), definicion = JSON.parse(await readFile(join(carpeta, 'animations.json'), 'utf8'));
  for (const [pieza, anim] of Object.entries(definicion.animaciones)) {
    const ancho = 32 * anim.cuadros, ctx = lienzo(ancho, 32), { caja: r } = ctx;
    for (let i = 0; i < anim.cuadros; i++) {
      const x = i * 32 + 16, brillo = i % 2 ? '#ffd45a' : '#d9e7f0';
      if (pieza === 'body') {
        r(x - 10, 7, x + 10, 25, '#5a6b7a'); r(x - 6, 10, x + 6, 22, brillo);
      } else if (pieza === 'turrets') {
        r(x - 9, 13, x + 9, 21, '#4c5764'); r(x - 3, 8, x + 3, 17, brillo);
      } else if (pieza === 'engines') {
        r(x - 10, 10, x + 10, 22, '#3a4450'); r(x - 6, 13, x + 6, 19, brillo);
      } else {
        r(x - 8, 8, x + 8, 24, '#48545f'); r(x - 4, 12, x + 4, 20, brillo);
      }
    }
    await writeFile(join(carpeta, anim.archivo), png(ancho, 32, ctx.pix));
  }
}

async function main() {
  for (const ent of await readdir(raiz, { withFileTypes: true })) {
    if (!ent.isDirectory() || ent.name === 'originals' || ent.name === 'shared') continue;
    const carpeta = join(raiz, ent.name), def = JSON.parse(await readFile(join(carpeta, 'definition.json'), 'utf8'));
    for (const [estado, anim] of Object.entries(def.animaciones)) {
      const ancho = CELDA * anim.cuadros, pix = Buffer.alloc(ancho * CELDA * 4);
      for (let cuadro = 0; cuadro < anim.cuadros; cuadro++) {
        const marco = dibujarMarco(def, estado, cuadro);
        for (let y = 0; y < CELDA; y++) marco.copy(pix, (y * ancho + cuadro * CELDA) * 4, y * CELDA * 4, (y + 1) * CELDA * 4);
      }
      await writeFile(join(carpeta, anim.archivo), png(ancho, CELDA, pix));
    }
  }
  await pintarCompartido();
  console.log(`Etapa 13: PNG legibles generados en ${raiz}`);
}

await main();
