// Etapa 11: procesa las láminas del ZIP en fondos y baldosas del capítulo desértico. Se ejecuta con
//   node pruebas/navegador.mjs herramienta:etapa11
// El navegador sirve /recursos/originales/ y escribe solo en ui/piloto/sprites/ y docs/.
import { ESCENARIOS, TIPOS_DE } from '/apps/piloto/piloto/escenarios.js';
import { generarNivel, C } from '/apps/piloto/piloto/niveles.js';
import { ANCHO, ALTO } from '/apps/piloto/piloto/constantes.js';

const RAIZ = 'ui/piloto/sprites/scenarios/desert/';
const FUENTES = {
  11: 'etapa11-dunas.png',
  12: 'etapa11-oasis.png',
  13: 'etapa11-canones.png',
  15: 'etapa11-fortaleza.png',
};
const EXTRA = 'etapa11-ruinas.png';
const archivos = {}, capturas = {}, informe = [];
const h = (a, b = 0, c = 0) => { let v = (a * 374761393 + b * 668265263 + c * 1442695041) | 0; v = (v ^ (v >>> 13)) * 1274126177; return ((v ^ (v >>> 16)) >>> 0) / 4294967296; };
const lienzo = (w, h2) => { const c = document.createElement('canvas'); c.width = w; c.height = h2; return c; };
const pix = (g, x, y, w, h2, color) => { g.fillStyle = color; g.fillRect(x, y, w, h2); };
const imagen = ruta => new Promise((res, rej) => { const i = new Image(); i.onload = () => res(i); i.onerror = () => rej(new Error('No se pudo cargar ' + ruta)); i.src = ruta; });
const datos = blob => new Promise(res => { const l = new FileReader(); l.onload = () => res(l.result); l.readAsDataURL(blob); });
const nombreNivel = n => 'level-' + String(n).padStart(2, '0');

/** Escala la tira original (294×839) a 480×1370 sin deformar y sin suavizado en el dibujo final. */
function escalarTira(img) {
  const c = lienzo(480, 1370), g = c.getContext('2d');
  g.imageSmoothingEnabled = true;
  g.imageSmoothingQuality = 'high';
  g.drawImage(img, 0, 0, 480, 1370);
  return c;
}

/** Variante de reserva para la tormenta del nivel 14: dunas oscurecidas y polvo procedural (no arte definitivo). */
function tormentaDe(dunas) {
  const c = lienzo(480, 1370), g = c.getContext('2d');
  g.drawImage(dunas, 0, 0);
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
  return c;
}

/** Segmentos de referencia pedidos en el árbol de recursos: se repite la tira espejando para evitar cortes bruscos. */
function fondoLargo(fondo, altura) {
  const c = lienzo(480, altura), g = c.getContext('2d');
  g.imageSmoothingEnabled = false;
  for (let y = 0, i = 0; y < altura; y += 1370, i++) {
    if (i % 2) { g.save(); g.translate(0, y + 1370); g.scale(1, -1); g.drawImage(fondo, 0, 0); g.restore(); }
    else g.drawImage(fondo, 0, y);
  }
  return c;
}

function guardarFondo(n, fondo) {
  const carpeta = RAIZ + nombreNivel(n) + '/';
  archivos[carpeta + 'background.png'] = fondo.toDataURL('image/png');
  for (const altura of [640, 1280, 2560]) archivos[carpeta + 'background-' + altura + '.png'] = fondoLargo(fondo, altura).toDataURL('image/png');
  const ctl = lienzo(480, 640), cg = ctl.getContext('2d');
  cg.imageSmoothingEnabled = false;
  cg.drawImage(fondo, 0, 0, 480, 640);
  capturas['etapa11-fondo-' + String(n).padStart(2, '0')] = ctl.toDataURL();
}

async function original(archivo, destino) {
  const url = '/recursos/originales/' + archivo;
  const respuesta = await fetch(url);
  archivos[RAIZ + 'originals/' + destino] = await datos(await respuesta.blob());
  const img = await imagen(url);
  if (img.width !== 294 && img.width !== 295) informe.push('AVISO ' + archivo + ': ' + img.width + '×' + img.height + ' (se esperaba ~294×839)');
  return img;
}

const fuentes = {};
for (const [n, archivo] of Object.entries(FUENTES)) fuentes[n] = escalarTira(await original(archivo, nombreNivel(Number(n)) + '.png'));
await original(EXTRA, 'extra-ruinas.png');
informe.push(EXTRA + ' conservado como original/extra-ruinas.png; no se integra al fondo final por ser una lámina opaca y opcional');
// El nivel 14 NO se regenera aquí: desde la corrección de la etapa 11 usa la lámina AI integrada por
// herramientas/etapa11-correccion.js. La variante procedural de reserva sigue guardada en
// originals/level-14-reserva.png y level-14/background-reserva.png. No ejecutar esta herramienta sola
// para el nivel 14 porque sobrescribiría el fondo definitivo.
informe.push('fondos 11, 12, 13 y 15 generados; el nivel 14 se integra con herramientas/etapa11-correccion.js y conserva su reserva');
for (const [n, fondo] of Object.entries(fuentes)) guardarFondo(Number(n), fondo);
informe.push('fondos: background.png 480×1370 (proporción conservada), referencias 480×640, 480×1280 y 480×2560');

function baldosas() {
  const salida = {};
  const arena = lienzo(64, 64), ga = arena.getContext('2d');
  pix(ga, 0, 0, 64, 64, '#e0bd7d');
  for (let i = 0; i < 90; i++) pix(ga, Math.floor(h(i, 81) * 62), Math.floor(h(i, 82) * 62), 2, 1, h(i, 83) > 0.5 ? '#f2d69a' : '#b98d53');
  salida.sand = arena;
  const dunas = lienzo(64, 64), gd = dunas.getContext('2d');
  pix(gd, 0, 40, 64, 24, 'rgba(180,132,70,0.35)');
  for (let y = 0; y < 64; y += 16) {
    const x = Math.floor(Math.sin(y / 9) * 8) + 8;
    pix(gd, x, y, 46, 5, '#d8ae6c');
    pix(gd, x + 3, y + 5, 34, 2, '#9c7442');
  }
  salida.dunes = dunas;
  const rocas = lienzo(32, 32), gr = rocas.getContext('2d');
  pix(gr, 6, 13, 18, 9, '#8a6a4a'); pix(gr, 9, 9, 12, 6, '#b08a5c'); pix(gr, 8, 23, 16, 2, 'rgba(70,40,20,0.4)');
  salida.rocks = rocas;
  const acantilados = lienzo(64, 64), gc = acantilados.getContext('2d');
  pix(gc, 0, 0, 64, 64, 'rgba(90,32,16,0.5)'); pix(gc, 8, 14, 48, 34, '#9c4a26'); pix(gc, 12, 10, 40, 8, '#c57240'); pix(gc, 12, 48, 40, 4, '#5a1f10');
  salida.cliffs = acantilados;
  const caminos = lienzo(64, 64), gcam = caminos.getContext('2d');
  pix(gcam, 0, 20, 64, 24, '#b79a68');
  for (let i = 0; i < 18; i++) pix(gcam, Math.floor(h(i, 91) * 62), 22 + Math.floor(h(i, 92) * 20), 2, 1, '#816a48');
  salida.roads = caminos;
  const palmeras = lienzo(32, 32), gp = palmeras.getContext('2d');
  pix(gp, 15, 12, 3, 15, '#6b4b2a'); pix(gp, 7, 8, 19, 3, '#3f8a3a'); pix(gp, 9, 5, 7, 3, '#6cae4a'); pix(gp, 18, 5, 6, 3, '#6cae4a'); pix(gp, 13, 25, 9, 2, '#6b4b2a');
  salida.palms = palmeras;
  const oasis = lienzo(64, 64), go = oasis.getContext('2d');
  pix(go, 4, 10, 56, 44, '#2f9fa8'); pix(go, 8, 14, 48, 36, '#59c8c4');
  for (let i = 0; i < 12; i++) pix(go, Math.floor(h(i, 93) * 56) + 4, Math.floor(h(i, 94) * 40) + 12, 6 + Math.floor(h(i, 95) * 6), 1, '#c8fff0');
  pix(go, 0, 8, 64, 2, '#d8b97a'); pix(go, 0, 54, 64, 2, '#d8b97a');
  salida.oasis = oasis;
  const ruinas = lienzo(32, 32), gru = ruinas.getContext('2d');
  pix(gru, 5, 12, 22, 14, '#a08a62'); pix(gru, 8, 7, 7, 6, '#c2aa78'); pix(gru, 19, 9, 6, 5, '#7b6849'); pix(gru, 5, 26, 22, 2, 'rgba(60,36,16,0.4)');
  salida.ruins = ruinas;
  const puentes = lienzo(64, 32), gpu = puentes.getContext('2d');
  pix(gpu, 2, 12, 60, 6, '#6b5a3a'); pix(gpu, 6, 18, 5, 10, '#3c301c'); pix(gpu, 53, 18, 5, 10, '#3c301c');
  for (let x = 10; x < 58; x += 8) pix(gpu, x, 13, 1, 4, '#a28a5a');
  salida.bridges = puentes;
  const edificios = lienzo(64, 64), ge = edificios.getContext('2d');
  pix(ge, 8, 22, 48, 32, '#66655c'); pix(ge, 12, 14, 18, 10, '#8e8c78'); pix(ge, 36, 10, 4, 44, '#42423c');
  pix(ge, 32, 10, 12, 3, '#42423c'); pix(ge, 42, 30, 6, 3, '#ffcc7a'); pix(ge, 14, 36, 12, 3, '#2a2a26');
  salida.buildings = edificios;
  const polvo = lienzo(64, 64), gpo = polvo.getContext('2d');
  for (let i = 0; i < 40; i++) pix(gpo, Math.floor(h(i, 96) * 62), Math.floor(h(i, 97) * 62), 2 + Math.floor(h(i, 98) * 5), 1, 'rgba(232,194,122,0.5)');
  salida.dust = polvo;
  const tormenta = lienzo(128, 128), gto = tormenta.getContext('2d');
  for (let i = 0; i < 260; i++) pix(gto, Math.floor(h(i, 99) * 126), Math.floor(h(i, 100) * 126), 4 + Math.floor(h(i, 101) * 14), 1, h(i, 102) > 0.5 ? 'rgba(240,206,138,0.5)' : 'rgba(80,48,24,0.45)');
  salida.storm = tormenta;
  const decor = lienzo(128, 128), gde = decor.getContext('2d');
  pix(gde, 20, 26, 6, 12, '#ffd27a'); pix(gde, 22, 22, 3, 4, '#fff2b0');
  pix(gde, 44, 78, 40, 5, '#4a4a42'); pix(gde, 62, 46, 4, 36, '#4a4a42'); pix(gde, 56, 46, 16, 3, '#4a4a42');
  pix(gde, 96, 70, 6, 20, '#6b4b2a'); pix(gde, 88, 64, 22, 5, '#3f8a3a');
  salida.decorations = decor;
  return salida;
}

const comunes = baldosas();
for (const [nombre, c] of Object.entries(comunes)) archivos[RAIZ + 'shared/' + nombre + '.png'] = c.toDataURL('image/png');
informe.push('baldosas compartidas: ' + Object.keys(comunes).length + ' PNG (sand, dunes, rocks, cliffs, roads, palms, oasis, ruins, bridges, buildings, dust, storm, decorations)');

for (let n = 11; n <= 15; n++) {
  const def = ESCENARIOS[n], carpeta = RAIZ + nombreNivel(n) + '/', mapa = generarNivel(n);
  const arriba = mapa.filas * 4 - 320;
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
    notas: 'Las celdas de ui/piloto/niveles.js siguen siendo la máscara lógica; este archivo la documenta. La paleta del tema sigue siendo acuática en niveles.js y no se modifica.',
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
        capa: sprite === 'polvo' ? 'polvo' : sprite === 'torre' ? 'estructuras' : 'decoraciones',
        animacion: ['palmera', 'oasis', 'polvo'].includes(sprite) ? 'vaiven' : null,
        semilla: semillaVisual % 100000,
        sombra: ['palmera', 'edificio', 'torre', 'hangar', 'muro'].includes(sprite),
      });
    }
  }
  archivos[carpeta + 'decorations.json'] = JSON.stringify({ version: 1, cantidad: decoraciones.length, elementos: decoraciones }, null, 2) + '\n';
  informe.push('nivel ' + n + ' (' + def.id + '): ' + zonas.length + ' zonas, ' + decoraciones.length + ' decoraciones, salida ' + (def.transiciones.siguiente ?? 'jefe'));
}

archivos[RAIZ + 'animations.json'] = JSON.stringify({
  version: 1, generadoPor: 'herramientas/etapa11.js', celda: 64,
  animaciones: {
    sand: { ciclo: 180, desplazamiento: [0.26, 0.06] },
    dunes: { ciclo: 240, desplazamiento: [0.38, -0.1] },
    dust: { ciclo: 48, vaiven: false },
    storm: { ciclo: 36, desplazamiento: [1.4, 0], estados: ['tranquilo', 'viento', 'moderada', 'intensa', 'disminucion'] },
    palms: { ciclo: 132, vaiven: true },
    oasis: { ciclo: 96, reflejo: true },
    light: { ciclo: 96, intermitente: true },
  },
  transiciones: Object.fromEntries([10, 11, 12, 13, 14, 15].map(n => [n, ESCENARIOS[n].transiciones])),
}, null, 2) + '\n';

const filas = [11, 12, 13, 14, 15].map(n => '| ' + n + ' | ' + ESCENARIOS[n].nombre + ' | ' + (n === 14 ? 'level-14.png (complemento AI, integrado por la corrección)' : FUENTES[n]) + ' | ' + ESCENARIOS[n].paleta.profundo + ' → ' + ESCENARIOS[n].paleta.superficial + ' |').join('\n');
archivos[RAIZ + 'README.md'] = [
  '# Escenarios desérticos (etapa 11)',
  '',
  'Fondos de los niveles 11, 12, 13 y 15 derivados de las tiras del ZIP de la etapa 11; el nivel 14 usa la lámina AI del complemento integrada por la corrección (480×1027), con su reserva histórica conservada como alternativa. Las láminas originales se conservan sin cambios en `originals/`. Cada `level-N/` tiene su fondo, referencias de 480×640/1280/2560, su definición, su máscara documentada y sus decoraciones. Las baldosas transparentes están en `shared/` y el atlas decorativo en `atlas/`.',
  '',
  '| Nivel | Escenario | Lámina | Paleta |',
  '|---|---|---|---|',
  filas,
  '',
  'La dirección artística es pixel art de 16 bits en vista cenital; no hay horizonte, textos ni enemigos en los fondos. Las texturas de arena, dunas, rocas, caminos y agua se animan por código; la tormenta del nivel 14 es decorativa y usa una semilla visual separada de la simulación. Las baldosas se cargan con el prefijo `desierto_` para no reemplazar a las de los capítulos marítimo y selvático.',
  '',
  'El nivel 14 ya no se genera aquí: usa la lámina AI del complemento integrada por `herramientas/etapa11-correccion.js`; su reserva histórica está en `originals/level-14-reserva.png` y `level-14/background-reserva.png`. `extra-ruinas.png` se conserva como lámina opcional y no se integra al fondo final por ser opaca. Las celdas lógicas de `ui/piloto/niveles.js` siguen siendo la máscara de juego (su tema para el tramo desértico todavía tiene tonos acuáticos); los archivos `terrain.json` solo documentan las máscaras del capítulo. La intensidad de la tormenta se normaliza al final real del nivel (`mapa.largo`, 2930 px), no a 4200, para que la fase «intensa» sí aparezca en partida. La continuidad vertical se suaviza con empalme espejo y dos pasadas de filtrado en el fondo del nivel 14.',
].join('\n') + '\n';

archivos['docs/etapa11-recursos.json'] = JSON.stringify({
  generadoPor: 'node pruebas/navegador.mjs herramienta:etapa11 (solo niveles 11, 12, 13 y 15)',
  fuentes: FUENTES, extra: EXTRA, generados: {},
  faltantes: [],
  imagenes: Object.keys(comunes).length + Object.keys(fuentes).length + 1,
  niveles: Object.fromEntries([11, 12, 13, 14, 15].map(n => [n, {
    id: ESCENARIOS[n].id, nombre: ESCENARIOS[n].nombre, semilla: ESCENARIOS[n].semilla,
    zonas: ESCENARIOS[n].zonas.length, transicion: ESCENARIOS[n].transiciones, tormenta: ESCENARIOS[n].tormenta,
  }])),
  informe,
}, null, 2) + '\n';

await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe: informe.join('\n'), capturas, archivos }) });
