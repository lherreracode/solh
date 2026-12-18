import { ESCENARIOS, TIPOS_DE } from '/apps/piloto/piloto/escenarios.js';
import { generarNivel, C } from '/apps/piloto/piloto/niveles.js';
import { ANCHO, ALTO } from '/apps/piloto/piloto/constantes.js';

const RAIZ = 'ui/piloto/sprites/scenarios/jungle/';
const FUENTES = { 7: '101.png', 8: '102.png', 9: '103.png', extra: '10.png' };
const GENERADOS = { 6: 'level-06.png', 10: 'level-10.png' };
const archivos = {}, capturas = {}, informe = [];
const h = (a, b = 0, c = 0) => { let v = (a * 374761393 + b * 668265263 + c * 1442695041) | 0; v = (v ^ (v >>> 13)) * 1274126177; return ((v ^ (v >>> 16)) >>> 0) / 4294967296; };
const lienzo = (w, h2) => { const c = document.createElement('canvas'); c.width = w; c.height = h2; return c; };
const pix = (g, x, y, w, h2, color) => { g.fillStyle = color; g.fillRect(x, y, w, h2); };
const imagen = ruta => new Promise((res, rej) => { const i = new Image(); i.onload = () => res(i); i.onerror = () => rej(new Error('No se pudo cargar ' + ruta)); i.src = ruta; });
const datos = blob => new Promise(res => { const l = new FileReader(); l.onload = () => res(l.result); l.readAsDataURL(blob); });
const nombreNivel = n => 'level-' + String(n).padStart(2, '0');
function fondoLargo(fondo, altura) {
  const c = lienzo(480, altura), g = c.getContext('2d');
  g.imageSmoothingEnabled = false;
  for (let y = 0, i = 0; y < altura; y += 640, i++) {
    if (i % 2) { g.save(); g.translate(0, y + 640); g.scale(1, -1); g.drawImage(fondo, 0, 0); g.restore(); }
    else g.drawImage(fondo, 0, y);
  }
  return c;
}
function guardarFondo(n, fondo) {
  const carpeta = RAIZ + nombreNivel(n) + '/';
  archivos[carpeta + 'background.png'] = fondo.toDataURL('image/png');
  for (const altura of [1280, 2560]) archivos[carpeta + 'background-' + altura + '.png'] = fondoLargo(fondo, altura).toDataURL('image/png');
  const ctl = lienzo(480, 640), cg = ctl.getContext('2d');
  cg.imageSmoothingEnabled = false; cg.drawImage(fondo, 0, 0);
  capturas['etapa10-fondo-' + String(n).padStart(2, '0')] = ctl.toDataURL();
}

async function original(n, archivo) {
  const url = '/recursos/originales/' + archivo;
  const respuesta = await fetch(url);
  archivos[RAIZ + 'originals/' + (n === 'extra' ? 'extra-cascadas.png' : nombreNivel(Number(n)) + '.png')] = await datos(await respuesta.blob());
  const img = await imagen(url);
  if (img.width !== 1086 || img.height !== 1448) informe.push('AVISO ' + archivo + ': ' + img.width + '×' + img.height + ' (se esperaba 1086×1448)');
  return img;
}

for (const [n, archivo] of Object.entries(FUENTES)) {
  const img = await original(n, archivo);
  if (n === 'extra') {
    informe.push(archivo + ' conservado como originales/extra-cascadas.png; no se integra al fondo final por ser opaco');
    continue;
  }
  const pequeno = lienzo(240, 320), q = pequeno.getContext('2d');
  q.imageSmoothingEnabled = true; q.imageSmoothingQuality = 'high';
  q.drawImage(img, 0, 0, 240, 320);
  const fondo = lienzo(480, 640), g = fondo.getContext('2d');
  g.imageSmoothingEnabled = false;
  g.drawImage(pequeno, 0, 0, 480, 640);
  guardarFondo(Number(n), fondo);
  informe.push(archivo + ' → background.png 480×640 (pixelado a 240×320 y ampliado ×2, proporción conservada)');
}

function fondoProcedural(n) {
  const pequeno = lienzo(240, 320), g = pequeno.getContext('2d');
  const pal = ESCENARIOS[n].paleta;
  pix(g, 0, 0, 240, 320, pal.medio);
  for (let y = 0; y < 320; y += 8) pix(g, 0, y, 240, 8, y % 32 === 0 ? pal.profundo : pal.superficial);
  for (let i = 0; i < 420; i++) {
    const x = Math.floor(h(n, i, 1) * 240), y = Math.floor(h(n, i, 2) * 320);
    pix(g, x, y, 2 + Math.floor(h(i, n, 3) * 3), 1, h(i, 7) > 0.5 ? pal.vegetacion : pal.sombra);
  }
  if (n === 6) {
    pix(g, 0, 0, 82, 320, pal.superficial);
    for (let y = 0; y < 320; y += 16) pix(g, 78 + Math.floor(h(n, y, 4) * 12), y, 26, 6, pal.arena);
    for (let i = 0; i < 16; i++) {
      const x = 92 + Math.floor(h(i, 11) * 130), y = Math.floor(h(i, 12) * 310);
      pix(g, x + 1, y, 2, 9, '#6b4b2a');
      pix(g, x - 4, y - 5, 11, 3, pal.vegetacion);
    }
  } else if (n === 7) {
    for (let i = 0; i < 26; i++) {
      const x = Math.floor(h(i, 21) * 230), y = Math.floor(h(i, 22) * 310), r = 8 + Math.floor(h(i, 23) * 7);
      pix(g, x - r, y - r, r * 2, r * 2, h(i, 24) > 0.5 ? pal.vegetacion : pal.sombra);
      pix(g, x - r + 3, y - r + 2, r, 3, pal.superficial);
    }
    pix(g, 104, 0, 24, 320, pal.arena);
    pix(g, 130, 190, 34, 20, '#8d9477');
  } else if (n === 8) {
    for (let y = 0; y < 320; y += 4) {
      const x = 62 + Math.floor(Math.sin(y / 28) * 24);
      pix(g, x, y, 82, 4, pal.superficial);
      pix(g, x - 8, y, 8, 4, pal.arena);
      pix(g, x + 82, y, 8, 4, pal.arena);
    }
    for (let i = 0; i < 12; i++) pix(g, 66 + Math.floor(h(i, 31) * 70), 130 + i * 5, 26, 2, pal.espuma);
    pix(g, 52, 84, 104, 8, '#6b4f32');
  } else if (n === 9) {
    for (let y = 0; y < 320; y += 10) {
      const x = 30 + Math.floor(h(n, y, 5) * 40);
      pix(g, x, y, 54, 7, pal.superficial);
      pix(g, x + 100, y + 4, 36, 6, pal.profundo);
    }
    for (let i = 0; i < 22; i++) {
      const x = Math.floor(h(i, 41) * 230), y = Math.floor(h(i, 42) * 310);
      pix(g, x, y - 6, 3, 12, '#59452c');
      pix(g, x - 4, y - 9, 11, 4, pal.vegetacion);
    }
  } else {
    pix(g, 20, 0, 16, 320, pal.arena);
    pix(g, 190, 0, 16, 320, pal.arena);
    for (let y = 40; y < 320; y += 70) pix(g, 36, y, 154, 8, pal.arena);
    for (let i = 0; i < 8; i++) {
      const x = 50 + (i % 3) * 50, y = 30 + Math.floor(i / 3) * 80;
      pix(g, x, y, 38, 26, '#5c6758');
      pix(g, x + 3, y + 3, 14, 4, pal.luz);
    }
    for (let i = 0; i < 10; i++) pix(g, 40 + Math.floor(h(i, 51) * 160), Math.floor(h(i, 52) * 310), 2, 2, '#ffcc7a');
  }
  const fondo = lienzo(480, 640), g2 = fondo.getContext('2d');
  g2.imageSmoothingEnabled = false;
  g2.drawImage(pequeno, 0, 0, 480, 640);
  return fondo;
}

for (const [n, archivo] of Object.entries(GENERADOS)) {
  const fondo = fondoProcedural(Number(n));
  archivos[RAIZ + 'originals/' + archivo] = fondo.toDataURL('image/png');
  guardarFondo(Number(n), fondo);
  informe.push('Falta la lámina AI de ' + ESCENARIOS[Number(n)].id + '; ' + archivo + ' es un fondo de reserva generado por código (480×640)');
}

function baldosas() {
  const salida = {};
  const arbol = lienzo(32, 32), ga = arbol.getContext('2d');
  pix(ga, 14, 14, 3, 12, '#5b432c'); pix(ga, 6, 4, 20, 12, '#2f6b38'); pix(ga, 9, 2, 14, 6, '#49a851'); pix(ga, 11, 17, 12, 3, 'rgba(4,29,23,0.3)');
  salida.trees = arbol;
  const palmeras = lienzo(32, 32), gp = palmeras.getContext('2d');
  pix(gp, 15, 11, 3, 14, '#6b4b2a'); pix(gp, 7, 7, 18, 3, '#2f8a45'); pix(gp, 9, 4, 7, 3, '#49a851'); pix(gp, 18, 4, 6, 3, '#49a851');
  salida.palms = palmeras;
  const vegetacion = lienzo(32, 32), gv = vegetacion.getContext('2d');
  for (let i = 0; i < 9; i++) pix(gv, 3 + Math.floor(h(i, 61) * 24), 5 + Math.floor(h(i, 62) * 20), 3 + Math.floor(h(i, 63) * 4), 3, i % 2 ? '#397d38' : '#53a85f');
  salida.vegetation = vegetacion;
  const rocas = lienzo(32, 32), gr = rocas.getContext('2d');
  pix(gr, 7, 14, 16, 8, '#6f7d72'); pix(gr, 10, 10, 10, 5, '#93a08c'); pix(gr, 9, 22, 15, 2, 'rgba(5,25,20,0.3)');
  salida.rocks = rocas;
  const rio = lienzo(64, 64), gi = rio.getContext('2d');
  pix(gi, 0, 0, 64, 64, 'rgba(36,140,174,0.45)');
  for (let i = 0; i < 14; i++) pix(gi, Math.floor(h(i, 71) * 60), Math.floor(h(i, 72) * 62), 6 + Math.floor(h(i, 73) * 6), 1, 'rgba(230,255,255,0.75)');
  salida.river = rio;
  const cascadas = lienzo(64, 64), gc = cascadas.getContext('2d');
  for (let i = 0; i < 5; i++) pix(gc, 6 + i * 12, 0, 4, 64, 'rgba(224,255,250,0.8)');
  for (let y = 0; y < 64; y += 8) pix(gc, 0, y, 64, 1, 'rgba(31,110,140,0.4)');
  salida.waterfalls = cascadas;
  const puentes = lienzo(64, 32), gb = puentes.getContext('2d');
  pix(gb, 2, 12, 60, 6, '#6b4f32'); pix(gb, 6, 18, 5, 10, '#3c2c1c'); pix(gb, 53, 18, 5, 10, '#3c2c1c');
  for (let x = 10; x < 58; x += 8) pix(gb, x, 13, 1, 4, '#8c6a44');
  salida.bridges = puentes;
  const caminos = lienzo(64, 64), gcam = caminos.getContext('2d');
  pix(gcam, 0, 22, 64, 20, '#b8a070');
  for (let i = 0; i < 16; i++) pix(gcam, Math.floor(h(i, 81) * 62), 24 + Math.floor(h(i, 82) * 16), 2, 1, '#8c7a56');
  salida.roads = caminos;
  const ruinas = lienzo(32, 32), gu = ruinas.getContext('2d');
  pix(gu, 5, 12, 22, 14, '#8d9477'); pix(gu, 8, 7, 7, 6, '#a5aa8b'); pix(gu, 19, 9, 6, 5, '#6f7764');
  salida.ruins = ruinas;
  const edificios = lienzo(64, 64), ge = edificios.getContext('2d');
  pix(ge, 8, 24, 48, 30, '#5c6758'); pix(ge, 12, 17, 18, 8, '#8fa07c'); pix(ge, 34, 12, 4, 42, '#3a463c'); pix(ge, 30, 12, 14, 3, '#3a463c'); pix(ge, 42, 30, 5, 3, '#ffcc7a');
  salida.buildings = edificios;
  const manglar = lienzo(32, 32), gm = manglar.getContext('2d');
  pix(gm, 14, 10, 4, 15, '#59452c'); pix(gm, 8, 24, 18, 2, '#59452c'); pix(gm, 10, 27, 14, 2, '#59452c'); pix(gm, 6, 5, 21, 6, '#2e6d4a');
  salida.mangrove = manglar;
  const decor = lienzo(128, 128), gd = decor.getContext('2d');
  pix(gd, 20, 26, 6, 12, '#ffcc7a'); pix(gd, 22, 22, 3, 4, '#fff0a8');
  pix(gd, 76, 18, 3, 10, '#ffffff'); pix(gd, 79, 20, 8, 2, '#ffffff'); pix(gd, 86, 18, 3, 10, '#ffffff');
  pix(gd, 40, 76, 40, 5, '#5c6758'); pix(gd, 58, 44, 4, 36, '#5c6758'); pix(gd, 52, 44, 20, 3, '#5c6758');
  salida.decorations = decor;
  return salida;
}

const comunes = baldosas();
for (const [nombre, c] of Object.entries(comunes)) archivos[RAIZ + 'shared/' + nombre + '.png'] = c.toDataURL('image/png');
informe.push('baldosas compartidas: ' + Object.keys(comunes).length + ' PNG (trees, palms, vegetation, rocks, river, waterfalls, bridges, roads, ruins, buildings, mangrove, decorations)');
informe.push('fondos de referencia por nivel: background.png 480×640, background-1280.png 480×1280 y background-2560.png 480×2560 (segmentos alternados en espejo)');

for (let n = 6; n <= 10; n++) {
  const def = ESCENARIOS[n], carpeta = RAIZ + nombreNivel(n) + '/', mapa = generarNivel(n);
  const arriba = mapa.filas * 4 - 320;
  const zonas = def.zonas.map(z => ({ ...z, clases: z.nombre.includes('Río') || z.nombre.includes('Canales') || z.nombre.includes('Costa') ? ['agua', 'costa', 'puentes'] : ['tierra', 'selva', 'caminos', 'plataformas', 'instalaciones'] }));
  archivos[carpeta + 'scenario.json'] = JSON.stringify({ version: 1, ...def, zonas }, null, 2) + '\n';
  archivos[carpeta + 'terrain.json'] = JSON.stringify({
    version: 1, celda: 4, semilla: def.semilla, clases: Object.fromEntries(Object.entries(C).map(([k, v]) => [v, k.toLowerCase()])),
    tipos: def.mascaras, puntos: def.puntos, segmentos: [{ longitud: 640, zonas }], notas: 'Las celdas de ui/piloto/niveles.js siguen siendo la máscara lógica; este archivo la documenta, no la sustituye.',
  }, null, 2) + '\n';
  const decoraciones = [];
  const f0 = Math.max(0, Math.floor(arriba / 4)), f1 = Math.min(mapa.filas, Math.ceil((arriba + 320) / 4));
  let semillaVisual = def.semilla * 17;
  for (let f = f0; f < f1 && decoraciones.length < def.rendimiento.maxDecoraciones; f += 2) {
    for (let col = 0; col < mapa.columnas && decoraciones.length < def.rendimiento.maxDecoraciones; col += 2) {
      if (h(n, f, col) > 0.11) continue;
      const clase = mapa.celdas[f * mapa.columnas + col], opciones = TIPOS_DE[n][clase];
      if (!opciones?.length) continue;
      const sprite = opciones[Math.floor(h(col, f, n) * opciones.length) % opciones.length];
      semillaVisual = (semillaVisual * 1103515245 + 12345) >>> 0;
      decoraciones.push({
        x: Math.min(ANCHO - 4, col * 4 + 6 + Math.floor(h(f, col, 5) * 8)),
        y: Math.min(ALTO - 4, f * 4 - arriba + 8),
        sprite, escala: 0.8 + h(semillaVisual, 1) * 0.5, rotacion: 0,
        capa: sprite === 'nube' ? 'nubes' : sprite === 'arbol' ? 'copas' : 'decoraciones',
        animacion: ['palmera', 'arbol', 'manglar', 'cascada'].includes(sprite) ? 'vaiven' : null,
        semilla: semillaVisual % 100000,
        sombra: ['palmera', 'arbol', 'edificio', 'manglar'].includes(sprite),
      });
    }
  }
  archivos[carpeta + 'decorations.json'] = JSON.stringify({ version: 1, cantidad: decoraciones.length, elementos: decoraciones }, null, 2) + '\n';
  informe.push('nivel ' + n + ' (' + def.id + '): ' + zonas.length + ' zonas, ' + decoraciones.length + ' decoraciones, salida ' + (def.transiciones.siguiente ?? 'jefe'));
}

archivos[RAIZ + 'animations.json'] = JSON.stringify({
  version: 1, generadoPor: 'herramientas/etapa10.js', celda: 64,
  animaciones: {
    river: { ciclo: 180, desplazamiento: [0.42, 0.18] },
    waterfalls: { ciclo: 48, desplazamiento: [0, 0.9] },
    vegetation: { ciclo: 132, vaiven: true },
    mangrove: { ciclo: 132, vaiven: true },
    mist: { ciclo: 240, parallax: 0.62 },
    light: { ciclo: 96, intermitente: true },
  },
  transiciones: Object.fromEntries([5, 6, 7, 8, 9, 10].map(n => [n, ESCENARIOS[n].transiciones])),
}, null, 2) + '\n';

const filas = [6, 7, 8, 9, 10].map(n => '| ' + n + ' | ' + ESCENARIOS[n].nombre + ' | ' + (GENERADOS[n] ? 'de reserva generada' : FUENTES[n]) + ' | ' + ESCENARIOS[n].paleta.profundo + ' → ' + ESCENARIOS[n].paleta.superficial + ' |').join('\n');
archivos[RAIZ + 'README.md'] = [
  '# Escenarios selváticos (etapa 10)',
  '',
  'Fondos de los niveles 6 a 10 derivados de las láminas disponibles en hlpiloto/10/, más dos fondos de reserva generados por código. Las láminas originales se conservan sin cambios en originals/. Cada level-N/ tiene su fondo de 480×640, referencias de 480×1280 y 480×2560, su definición, su máscara y sus decoraciones. Las baldosas transparentes están en shared/.',
  '',
  '| Nivel | Escenario | Lámina | Paleta |',
  '|---|---|---|---|',
  filas,
  '',
  'La dirección artística es pixel art de 16 bits en vista superior; no hay horizonte, textos ni enemigos en los fondos. El agua, las cascadas, las hojas y la niebla se animan por código sin tocar la simulación. Las máscaras lógicas siguen siendo las celdas de ui/piloto/niveles.js: los archivos terrain.json las documentan y los puntos de aparición se validan contra ellas sin mover enemigos.',
  '',
  'Pendiente: el ZIP de la etapa 10 no incluye las láminas AI de costa verde ni base militar. level-06.png y level-10.png son fondos de reserva procedurales, no arte definitivo. extra-cascadas.png se conserva como referencia, pero no se integra al fondo final por ser una imagen opaca; las cascadas visibles salen de shared/waterfalls.png. Las copas se dibujan antes de las entidades para que no tapen enemigos ni proyectiles.',
].join('\n') + '\n';

archivos['docs/etapa10-recursos.json'] = JSON.stringify({
  generadoPor: 'node pruebas/navegador.mjs herramienta:etapa10',
  fuentes: FUENTES,
  generados: GENERADOS,
  faltantes: ['level-06-costa-verde.png', 'level-10-base-militar.png'],
  imagenes: Object.keys(comunes).length + 7,
  niveles: Object.fromEntries([6, 7, 8, 9, 10].map(n => [n, { id: ESCENARIOS[n].id, nombre: ESCENARIOS[n].nombre, semilla: ESCENARIOS[n].semilla, zonas: ESCENARIOS[n].zonas.length, transicion: ESCENARIOS[n].transiciones }])),
  informe,
}, null, 2) + '\n';

await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe: informe.join('\n'), capturas, archivos }) });
