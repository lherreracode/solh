// Recorta los fotogramas de una lámina con transparencia: por zonas, separa los sprites por componentes conectados (alfa ≥ alfaMinimo),
// verifica la cantidad esperada, descarta el resplandor casi transparente y devuelve cada fotograma recortado a su caja.
// Uso: node pruebas/navegador.mjs herramienta:recortar "config=etapa1.json"   → docs/capturas/recorte-<zona>.png (control) e informe.
const config = await (await fetch('/herramientas/' + (new URLSearchParams(location.search).get('config') ?? 'etapa1.json'))).json();
// Una o varias láminas: `fuente` (una) o `fuentes` { id: ruta } con `fuente: id` en cada zona (etapa 7: explosiones y partículas en dos láminas).
const cargar = ruta => new Promise((r, e) => { const i = new Image(); i.onload = () => r(i); i.onerror = e; i.src = '/recursos/' + ruta; });
const FUENTES = {};
for (const [id, ruta] of Object.entries(config.fuentes ?? { principal: config.fuente })) {
  const img = await cargar(ruta), c = document.createElement('canvas'); c.width = img.width; c.height = img.height;
  const g = c.getContext('2d'); g.drawImage(img, 0, 0);
  FUENTES[id] = { W: img.width, H: img.height, datos: g.getImageData(0, 0, img.width, img.height).data };
}
let W, H, datos;
const usarFuente = z => { ({ W, H, datos } = FUENTES[z.fuente ?? Object.keys(FUENTES)[0]]); };
let A = config.alfaMinimo ?? 110;

/**
 * Fotogramas por componentes conectados (para cuadros que se superponen en horizontal): cada mancha de alfa ≥ A es un candidato; los `cuadros` más grandes
 * son los núcleos y las manchas chicas (humo, chispas, restos) se agregan al núcleo más cercano. Cada fotograma recorta SOLO sus píxeles (máscara), así un
 * vecino que se asoma en su caja no se cuela. Devuelve null si no hay manchas separadas suficientes (cuadros que se tocan).
 */
function fotogramasPorComponentes(z) {
  const w = z.x1 - z.x0, h = z.y1 - z.y0, etiqueta = new Int32Array(w * h), comps = [];
  const pila = [];
  for (let y0 = 0; y0 < h; y0++) for (let x0 = 0; x0 < w; x0++) {
    if (etiqueta[y0 * w + x0] || datos[((z.y0 + y0) * W + z.x0 + x0) * 4 + 3] < A) continue;
    const id = comps.length + 1, c = { id, area: 0, x0: x0, y0: y0, x1: x0, y1: y0 };
    pila.push([x0, y0]); etiqueta[y0 * w + x0] = id;
    while (pila.length) {
      const [x, y] = pila.pop();
      c.area++; c.x0 = Math.min(c.x0, x); c.x1 = Math.max(c.x1, x); c.y0 = Math.min(c.y0, y); c.y1 = Math.max(c.y1, y);
      for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) {
        const nx = x + dx, ny = y + dy;
        if (nx < 0 || ny < 0 || nx >= w || ny >= h || etiqueta[ny * w + nx] || datos[((z.y0 + ny) * W + z.x0 + nx) * 4 + 3] < A) continue;
        etiqueta[ny * w + nx] = id; pila.push([nx, ny]);
      }
    }
    comps.push(c);
  }
  // Manchas que contienen dos o más aviones superpuestos: se parten en 2 por agrupamiento (2-medias sobre las coordenadas de sus píxeles).
  const grandes = () => comps.filter(c => c.area > 0.2 * Math.max(...comps.map(k => k.area)));
  while (z.dividir && grandes().length < z.cuadros) {
    const c = grandes().sort((a, b) => b.area - a.area)[0], px = [];
    for (let y = c.y0; y <= c.y1; y++) for (let x = c.x0; x <= c.x1; x++) if (etiqueta[y * w + x] === c.id) px.push([x, y]);
    let A1 = [c.x0, (c.y0 + c.y1) / 2], B1 = [c.x1, (c.y0 + c.y1) / 2], grupo = [];
    for (let it = 0; it < 12; it++) {
      grupo = px.map(([x, y]) => (Math.hypot(x - A1[0], y - A1[1]) <= Math.hypot(x - B1[0], y - B1[1]) ? 0 : 1));
      for (const [g, ref] of [[0, A1], [1, B1]]) { const m = px.filter((_, i) => grupo[i] === g); if (m.length) { ref[0] = m.reduce((u, v) => u + v[0], 0) / m.length; ref[1] = m.reduce((u, v) => u + v[1], 0) / m.length; } }
    }
    const nuevo = { id: comps.length + 1, area: 0, x0: w, y0: h, x1: 0, y1: 0 };
    c.area = 0; const viejo = { x0: w, y0: h, x1: 0, y1: 0 };
    px.forEach(([x, y], i) => { const t = grupo[i] ? nuevo : viejo; if (grupo[i]) etiqueta[y * w + x] = nuevo.id; t.x0 = Math.min(t.x0, x); t.x1 = Math.max(t.x1, x); t.y0 = Math.min(t.y0, y); t.y1 = Math.max(t.y1, y); if (grupo[i]) nuevo.area++; else c.area++; });
    Object.assign(c, viejo); comps.push(nuevo);
    if (!nuevo.area || !c.area) break;
  }
  const nucleos = [...comps].sort((a, b) => b.area - a.area).slice(0, z.cuadros);
  if (nucleos.length < z.cuadros) return null;
  const dueno = new Map(nucleos.map(n => [n.id, n.id]));
  for (const c of comps) {
    if (dueno.has(c.id)) continue;
    const cx = (c.x0 + c.x1) / 2, cy = (c.y0 + c.y1) / 2;
    let mejor = nucleos[0], dmin = Infinity;
    for (const n of nucleos) { const d = Math.hypot(Math.max(n.x0 - cx, 0, cx - n.x1), Math.max(n.y0 - cy, 0, cy - n.y1)); if (d < dmin) { dmin = d; mejor = n; } }
    dueno.set(c.id, mejor.id);
  }
  return nucleos.sort((a, b) => (a.x0 + a.x1) - (b.x0 + b.x1)).map(n => {
    const ids = new Set([...dueno].filter(([, d]) => d === n.id).map(([i]) => i));
    let x0 = w, y0 = h, x1 = 0, y1 = 0;
    for (const c of comps) if (ids.has(c.id)) { x0 = Math.min(x0, c.x0); y0 = Math.min(y0, c.y0); x1 = Math.max(x1, c.x1); y1 = Math.max(y1, c.y1); }
    const fw = x1 - x0 + 1, fh = y1 - y0 + 1, mascara = new Uint8Array(fw * fh);
    for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) if (ids.has(etiqueta[y * w + x])) mascara[(y - y0) * fw + (x - x0)] = 1;
    return { x0: z.x0 + x0, y0: z.y0 + y0, x1: z.x0 + x1, y1: z.y0 + y1, w: fw, h: fh, mascara };
  });
}

/** Fotogramas de una zona: columnas con sprite separadas por huecos; si salen más de los esperados, se unen los más cercanos. */
/** Columnas vacías (sin alfa ≥ A) de una zona, como tramos [desde, hasta] de al menos `min` px: ayudan a elegir `cortes`. */
function huecos(z, min = 3) {
  const out = []; let ini = -1;
  for (let x = z.x0; x <= z.x1; x++) {
    let vacia = x < z.x1;
    if (vacia) for (let y = z.y0; y < z.y1; y++) if (datos[(y * W + x) * 4 + 3] >= A) { vacia = false; break; }
    if (vacia && ini < 0) ini = x;
    if (!vacia && ini >= 0) { if (x - ini >= min) out.push(`${ini}-${x - 1}`); ini = -1; }
  }
  return out;
}
/**
 * Fotogramas por cortes fijos (`cortes`: lista de x donde termina cada cuadro): para láminas con cuadros que se disipan en motas sueltas (humo, chispas)
 * y no se pueden separar por huecos ni por manchas. Cada cuadro es la caja de lo que hay con alfa ≥ A entre dos cortes.
 */
function fotogramasPorCortes(z) {
  const xs = [z.x0, ...z.cortes, z.x1];
  const out = [];
  for (let i = 0; i < xs.length - 1; i++) {
    let x0 = xs[i + 1], x1 = xs[i], y0 = z.y1, y1 = z.y0;
    for (let y = z.y0; y < z.y1; y++) for (let x = xs[i]; x < xs[i + 1]; x++) if (datos[(y * W + x) * 4 + 3] >= A) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
    if (x1 >= x0) out.push({ x0, y0, x1, y1, w: x1 - x0 + 1, h: y1 - y0 + 1 });
  }
  return out;
}
function fotogramas(z) {
  if (z.cortes) return fotogramasPorCortes(z);
  if (z.componentes) { const r = fotogramasPorComponentes(z); if (r) return r; }
  const cols = [];
  for (let x = z.x0; x < z.x1; x++) { let n = 0; for (let y = z.y0; y < z.y1; y++) if (datos[(y * W + x) * 4 + 3] >= A) n++; cols.push(n); }
  let tramos = [], ini = -1;
  for (let i = 0; i <= cols.length; i++) {
    const hay = i < cols.length && cols[i] > 1;
    if (hay && ini < 0) ini = i;
    if (!hay && ini >= 0) { tramos.push([z.x0 + ini, z.x0 + i - 1]); ini = -1; }
  }
  tramos = tramos.filter(([a, b]) => b - a >= 3); // motas sueltas
  while (tramos.length > z.cuadros) { // unir el par con el hueco más chico
    let k = 0, menor = Infinity;
    for (let i = 0; i < tramos.length - 1; i++) { const g = tramos[i + 1][0] - tramos[i][1]; if (g < menor) { menor = g; k = i; } }
    tramos.splice(k, 2, [tramos[k][0], tramos[k + 1][1]]);
  }
  // Menos de los esperados: fotogramas que se tocan (humo de una explosión). Se divide el tramo más ancho en partes iguales según el ancho típico.
  while (tramos.length < z.cuadros && tramos.length) {
    const anchos = tramos.map(([a, b]) => b - a + 1).sort((a, b) => a - b), tipico = anchos[Math.floor(anchos.length / 2)];
    const k = tramos.reduce((m, t, i) => (t[1] - t[0] > tramos[m][1] - tramos[m][0] ? i : m), 0);
    const [a, b] = tramos[k], partes = Math.min(z.cuadros - tramos.length + 1, Math.max(2, Math.round((b - a + 1) / tipico)));
    // Cortes en el valle (la columna con menos píxeles) cerca de cada borde esperado, no en partes exactamente iguales.
    const paso = (b - a + 1) / partes, cortes = [a];
    for (let i = 1; i < partes; i++) {
      const centro = Math.round(a + i * paso);
      let mejor = centro;
      for (let x = centro - 24; x <= centro + 24; x++) if (x > a && x < b && cols[x - z.x0] < cols[mejor - z.x0]) mejor = x;
      cortes.push(mejor);
    }
    cortes.push(b + 1);
    tramos.splice(k, 1, ...cortes.slice(0, -1).map((c, i) => [c, cortes[i + 1] - 1]));
    z.dividido = true;
  }
  return tramos.map(([x0, x1]) => {
    let y0 = z.y1, y1 = z.y0;
    for (let y = z.y0; y < z.y1; y++) for (let x = x0; x <= x1; x++) if (datos[(y * W + x) * 4 + 3] >= A) { y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
    return { x0, y0, x1, y1, w: x1 - x0 + 1, h: y1 - y0 + 1 };
  });
}

/** El fotograma recortado, sin el resplandor (alfa < A → 0) y con los bordes al alfa original. */
function recorte(f) {
  const c = document.createElement('canvas'); c.width = f.w; c.height = f.h;
  const ctx = c.getContext('2d'), im = ctx.createImageData(f.w, f.h);
  for (let y = 0; y < f.h; y++) for (let x = 0; x < f.w; x++) {
    const i = ((f.y0 + y) * W + f.x0 + x) * 4, o = (y * f.w + x) * 4;
    if (datos[i + 3] < A || (f.mascara && !f.mascara[y * f.w + x])) continue;
    im.data.set([datos[i], datos[i + 1], datos[i + 2], datos[i + 3]], o);
  }
  ctx.putImageData(im, 0, 0);
  return c;
}

const informe = [], resultado = {}, capturas = {};
for (const z of config.zonas) {
  usarFuente(z);
  A = z.alfaMinimo ?? config.alfaMinimo ?? 110;
  const fs = fotogramas(z);
  const ok = fs.length === z.cuadros;
  if (z.perfil) informe.push(`   huecos de ${z.nombre}: ${huecos(z).join(' ')}`);
  informe.push(`${ok ? 'OK   ' : 'FALLA'}${z.dividido ? ' (dividido)' : ''} ${z.nombre.padEnd(12)} esperados ${z.cuadros}, encontrados ${fs.length}: ${fs.map(f => `${f.w}×${f.h}@${f.x0},${f.y0}`).join(' ')}`);
  resultado[z.nombre] = fs.map(recorte);
  // Inclinación de cada cuadro (en la orientación original, nariz arriba): desplazamiento horizontal de la nariz respecto de la cola, como fracción del alto.
  // Negativo = nariz hacia la izquierda; sirve para asignar cada cuadro de giro al lado correcto sin adivinar.
  if (z.inclinacion) informe.push('   inclinación de ' + z.nombre + ': ' + resultado[z.nombre].map(c => {
    const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data, med = (y0, y1) => { let sx = 0, n = 0; for (let y = y0; y < y1; y++) for (let x = 0; x < c.width; x++) if (d[(y * c.width + x) * 4 + 3] > 0) { sx += x; n++; } return n ? sx / n : 0; };
    const h = c.height; return ((med(0, Math.floor(h * 0.3)) - med(Math.floor(h * 0.7), h)) / h).toFixed(2);
  }).join(' '));
  // Lámina de control: cada fotograma sobre azul, con su caja.
  const ancho = fs.reduce((a, f) => a + f.w + 12, 12), alto = Math.max(...fs.map(f => f.h)) + 24;
  const c = document.createElement('canvas'); c.width = ancho; c.height = alto;
  const ctx = c.getContext('2d'); ctx.fillStyle = '#3a6ea5'; ctx.fillRect(0, 0, ancho, alto);
  let x = 12;
  for (const [i, f] of fs.entries()) { ctx.drawImage(resultado[z.nombre][i], x, 12); ctx.strokeStyle = '#ff00ff'; ctx.strokeRect(x - 0.5, 11.5, f.w + 1, f.h + 1); x += f.w + 12; }
  capturas['recorte-' + z.nombre] = c.toDataURL();
}
// ---------------------------------------------------------------- salida: atlas, hélice y definición de animaciones
const archivos = {};
/** Reduce un recorte a la escala común (filtro de alta calidad) y lo centra en una celda; los bordes quedan nítidos (alfa < 128 → 0, si no → 255). */
function celdaDe(c, tam, esc, rotar180 = false, escalones = 0, filtro = '', matiz = null) {
  const w = Math.round(c.width * esc), h = Math.round(c.height * esc);
  const t = document.createElement('canvas'); t.width = tam; t.height = tam;
  const ctx = t.getContext('2d'); ctx.imageSmoothingEnabled = true; ctx.imageSmoothingQuality = 'high';
  if (filtro) ctx.filter = filtro; // etapa 8: color derivado (p. ej. la estrella dorada pasada a magenta), documentado en el README de la hoja
  if (rotar180) { ctx.translate(tam, tam); ctx.rotate(Math.PI); } // enemigos: la lámina los trae con la nariz hacia arriba
  ctx.drawImage(c, Math.round((tam - w) / 2), Math.round((tam - h) / 2), w, h);
  const im = ctx.getImageData(0, 0, tam, tam);
  // Bordes nítidos (alfa 0 o 255) o, para humo y brillos (`alfaEscalonado`), el alfa en pocos escalones (gradiente escalonado de pixel art).
  if (escalones) for (let i = 3; i < im.data.length; i += 4) { const a = im.data[i]; im.data[i] = a < 48 ? 0 : Math.round(Math.round((a / 255) * escalones) * (255 / escalones)); }
  else for (let i = 3; i < im.data.length; i += 4) im.data[i] = im.data[i] < 128 ? 0 : 255;
  if (matiz) cambiarMatiz(im.data, matiz);
  ctx.putImageData(im, 0, 0);
  return { c: t, w, h, recorta: w > tam || h > tam };
}
/**
 * Etapa 8: cambia el matiz solo de los píxeles saturados cuyo matiz está entre `desde` y `hasta` (grados), llevándolos a `a` y conservando su luz.
 * Sirve para recolorear un símbolo (la estrella dorada → magenta) sin tocar el marco metálico, que un filtro de toda la imagen también cambiaría.
 */
function cambiarMatiz(d, { desde, hasta, a, saturacion = 0.3 }) {
  for (let i = 0; i < d.length; i += 4) {
    if (!d[i + 3]) continue;
    const r = d[i] / 255, g = d[i + 1] / 255, b = d[i + 2] / 255, max = Math.max(r, g, b), min = Math.min(r, g, b), l = (max + min) / 2, dd = max - min;
    if (!dd) continue;
    const s = dd / (1 - Math.abs(2 * l - 1));
    let h = max === r ? ((g - b) / dd) % 6 : max === g ? (b - r) / dd + 2 : (r - g) / dd + 4;
    h = (h * 60 + 360) % 360;
    if (s < saturacion || h < desde || h > hasta) continue;
    const c = (1 - Math.abs(2 * l - 1)) * s, x = c * (1 - Math.abs(((a / 60) % 2) - 1)), m = l - c / 2, k = Math.floor(a / 60) % 6;
    const [r1, g1, b1] = [[c, x, 0], [x, c, 0], [0, c, x], [0, x, c], [x, 0, c], [c, 0, x]][k];
    d[i] = Math.round((r1 + m) * 255); d[i + 1] = Math.round((g1 + m) * 255); d[i + 2] = Math.round((b1 + m) * 255);
  }
}
/** Cuadros de una fila de salida: el nombre de una zona, o { nombre, zona, cuadros: [índices] } para armarla con cuadros sueltos de una zona. */
const cuadrosDe = f => (typeof f === 'string' ? resultado[f] : f.partes ? f.partes.flatMap(p => p.cuadros.map(i => resultado[p.zona][i])) : f.cuadros.map(i => resultado[f.zona][i]));
const nombreDe = f => (typeof f === 'string' ? f : f.nombre);
for (const S of config.salidas ?? (config.salida ? [config.salida] : [])) {
  const ref = typeof S.referencia === 'string' ? resultado[S.referencia][0] : resultado[S.referencia.zona][S.referencia.cuadro];
  const escala = S.anchoAvion / ref.width;
  // Una o varias hojas (atlas): cada una con su tamaño de celda y sus filas; todas con la misma escala, así las proporciones se mantienen.
  const hojas = S.atlas ?? [{ archivo: 'aircraft.png', celda: S.celda, filas: S.filas }];
  const animaciones = {};
  for (const H of hojas) {
    const columnas = Math.max(...H.filas.map(f => cuadrosDe(f).length));
    const atlas = document.createElement('canvas'); atlas.width = columnas * H.celda; atlas.height = H.filas.length * H.celda;
    const actx = atlas.getContext('2d');
    for (const [fila, f] of H.filas.entries()) {
      const nombre = nombreDe(f), cuadros = cuadrosDe(f);
      // igualarAlto: la lámina dibuja esa fila más chica (daño, giros): se escala para que su cuadro más alto mida lo mismo que la referencia.
      const factor = (f.igualarAlto ? ref.height / Math.max(...cuadros.map(c => c.height)) : f.igualarAncho ? ref.width / Math.max(...cuadros.map(c => c.width)) : 1) * (f.ajuste ?? 1);
      for (const [i, c] of cuadros.entries()) {
        const r = celdaDe(c, H.celda, escala * factor, S.rotar180, H.alfaEscalonado ?? S.alfaEscalonado ?? 0, f.filtro ?? '', f.matiz ?? null);
        if (r.recorta) informe.push(`FALLA ${nombre}[${i}] no entra en la celda: ${r.w}×${r.h} > ${H.celda}`);
        actx.drawImage(r.c, i * H.celda, fila * H.celda);
      }
      animaciones[nombre] = { ...(hojas.length > 1 ? { archivo: H.archivo, celda: H.celda } : {}), fila, cuadros: cuadros.length, ...(S.animaciones[nombre] ?? {}) };
    }
    archivos[S.carpeta + '/' + H.archivo] = atlas.toDataURL('image/png');
    const ctl = document.createElement('canvas'); ctl.width = atlas.width * 3; ctl.height = atlas.height * 3;
    const cc = ctl.getContext('2d'); cc.fillStyle = '#3a6ea5'; cc.fillRect(0, 0, ctl.width, ctl.height); cc.imageSmoothingEnabled = false; cc.drawImage(atlas, 0, 0, ctl.width, ctl.height);
    capturas['atlas-' + S.carpeta.split('/').pop() + '-' + H.archivo.replace('.png', '').replaceAll('/', '-')] = ctl.toDataURL();
    if (H.vistaPrevia) archivos[S.carpeta + '/' + H.vistaPrevia] = ctl.toDataURL('image/png');
    informe.push(`${H.archivo}: ${atlas.width}×${atlas.height} (celdas ${H.celda}×${H.celda}, escala desde la fuente ${escala.toFixed(3)})`);
  }
  const hel = S.helice ? resultado[S.helice] ?? [] : resultado.helice ?? [];
  if (hel.length) {
    const helice = document.createElement('canvas'); helice.width = hel.length * 32; helice.height = 32;
    for (const [i, c] of hel.entries()) helice.getContext('2d').drawImage(celdaDe(c, 32, escala).c, i * 32, 0);
    archivos[S.carpeta + '/propeller.png'] = helice.toDataURL('image/png');
  }
  const definicion = {
    version: 1, fuente: config.fuente ?? config.fuentes, generadoPor: 'herramientas/recortar.js con herramientas/' + (new URLSearchParams(location.search).get('config') ?? 'etapa1.json'),
    celda: hojas[0].celda, escalaDesdeFuente: Number(escala.toFixed(4)), ancla: [hojas[0].celda / 2, hojas[0].celda / 2], escalaDibujo: S.escalaDibujo ?? 1,
    animaciones, ...(hel.length ? { helice: { archivo: 'propeller.png', celda: 32, cuadros: hel.length } } : {}), notas: S.notas,
  };
  archivos[S.carpeta + '/animations.json'] = JSON.stringify(definicion, null, 2) + '\n';
}
await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe: informe.join('\n'), capturas, archivos }) });
