import { ESCENARIOS, TIPOS_DE } from '/apps/piloto/piloto/escenarios.js';
import { generarNivel, C } from '/apps/piloto/piloto/niveles.js';
import { ANCHO, ALTO } from '/apps/piloto/piloto/constantes.js';

const RAIZ = 'ui/piloto/sprites/scenarios/maritime/';
const FUENTES = { 1: 'etapa9-94.png', 2: 'etapa9-91.png', 3: 'etapa9-95.png', 4: 'etapa9-92.png', 5: 'etapa9-93.png' };
const archivos = {}, capturas = {}, informe = [];
const h = (a, b = 0, c = 0) => { let v = (a * 374761393 + b * 668265263 + c * 1442695041) | 0; v = (v ^ (v >>> 13)) * 1274126177; return ((v ^ (v >>> 16)) >>> 0) / 4294967296; };
const lienzo = (w, h2) => { const c = document.createElement('canvas'); c.width = w; c.height = h2; return c; };
const pix = (g, x, y, w, h2, color) => { g.fillStyle = color; g.fillRect(x, y, w, h2); };
const imagen = ruta => new Promise((res, rej) => { const i = new Image(); i.onload = () => res(i); i.onerror = () => rej(new Error('No se pudo cargar ' + ruta)); i.src = ruta; });
const datos = blob => new Promise(res => { const l = new FileReader(); l.onload = () => res(l.result); l.readAsDataURL(blob); });

for (const [n, archivo] of Object.entries(FUENTES)) {
  const url = '/recursos/originales/' + archivo;
  const original = await fetch(url);
  archivos[RAIZ + 'originals/' + archivo] = await datos(await original.blob());
  const img = await imagen(url);
  if (img.width !== 1086 || img.height !== 1448) informe.push(`AVISO ${archivo}: ${img.width}×${img.height} (se esperaba 1086×1448)`);
  const pequeno = lienzo(240, 320), q = pequeno.getContext('2d');
  q.imageSmoothingEnabled = true; q.imageSmoothingQuality = 'high';
  q.drawImage(img, 0, 0, 240, 320);
  const fondo = lienzo(480, 640), g = fondo.getContext('2d');
  g.imageSmoothingEnabled = false;
  g.drawImage(pequeno, 0, 0, 480, 640);
  archivos[RAIZ + 'level-' + String(n).padStart(2, '0') + '/background.png'] = fondo.toDataURL('image/png');
  const ctl = lienzo(480, 640), cg = ctl.getContext('2d');
  cg.imageSmoothingEnabled = false; cg.drawImage(fondo, 0, 0);
  capturas['etapa9-fondo-' + String(n).padStart(2, '0')] = ctl.toDataURL();
  informe.push(`${archivo} → background.png 480×640 (pixelado a 240×320 y ampliado ×2, proporción conservada)`);
}

function baldosas() {
  const salida = {};
  const agua = lienzo(64, 64), ga = agua.getContext('2d');
  pix(ga, 0, 0, 64, 64, '#1b6f9c');
  for (let i = 0; i < 22; i++) pix(ga, Math.floor(h(i, 1) * 64), Math.floor(h(i, 2) * 64), 5 + Math.floor(h(i, 3) * 5), 1, i % 3 ? '#175f89' : '#2787ae');
  salida.water = agua;
  const olas = lienzo(64, 64), go = olas.getContext('2d');
  for (let i = 0; i < 12; i++) { const x = Math.floor(h(i, 4) * 60), y = Math.floor(h(i, 5) * 62); pix(go, x, y, 4 + Math.floor(h(i, 6) * 5), 1, 'rgba(230,250,255,0.75)'); pix(go, x + 1, y + 1, 3, 1, 'rgba(8,50,80,0.35)'); }
  salida.waves = olas;
  const espuma = lienzo(32, 32), ge = espuma.getContext('2d');
  for (let i = 0; i < 8; i++) pix(ge, Math.floor(h(i, 7) * 30), Math.floor(h(i, 8) * 30), 3, 1, 'rgba(255,255,255,0.9)');
  salida.foam = espuma;
  const nubes = lienzo(64, 32), gn = nubes.getContext('2d');
  for (let i = 0; i < 7; i++) { const x = 8 + Math.floor(h(i, 9) * 44), y = 9 + Math.floor(h(i, 10) * 10), r = 5 + Math.floor(h(i, 11) * 5); gn.fillStyle = 'rgba(240,248,255,0.92)'; gn.fillRect(x - r, y, r * 2, 4); gn.fillRect(x - r + 2, y - 3, r * 2 - 4, 4); }
  salida.clouds = nubes;
  const rocas = lienzo(32, 32), gr = rocas.getContext('2d');
  pix(gr, 7, 14, 16, 8, '#6f838a'); pix(gr, 10, 10, 10, 5, '#8da1a5'); pix(gr, 9, 22, 15, 2, 'rgba(5,25,40,0.3)');
  salida.rocks = rocas;
  const palmeras = lienzo(32, 32), gp = palmeras.getContext('2d');
  pix(gp, 15, 12, 3, 14, '#6b4b2a'); pix(gp, 8, 8, 17, 3, '#2f8a45'); pix(gp, 10, 5, 6, 3, '#49a851'); pix(gp, 19, 5, 5, 3, '#49a851'); pix(gp, 16, 24, 7, 2, 'rgba(0,0,0,0.25)');
  salida.palms = palmeras;
  const costa = lienzo(64, 64), gc = costa.getContext('2d');
  pix(gc, 0, 0, 64, 18, '#e8d6a0'); pix(gc, 0, 18, 64, 3, '#f5f0d8'); pix(gc, 0, 21, 64, 43, 'rgba(31,135,180,0.3)');
  salida.coast = costa;
  const arena = lienzo(64, 64), garena = arena.getContext('2d');
  pix(garena, 0, 0, 64, 64, '#e8d6a0');
  for (let i = 0; i < 18; i++) pix(garena, Math.floor(h(i, 12) * 62), Math.floor(h(i, 13) * 62), 2, 1, i % 2 ? '#d7c187' : '#f4e6b7');
  salida.sand = arena;
  const muelles = lienzo(64, 32), gd = muelles.getContext('2d');
  pix(gd, 4, 12, 56, 6, '#6b4f32'); pix(gd, 7, 18, 5, 12, '#3c2c1c'); pix(gd, 52, 18, 5, 12, '#3c2c1c');
  for (let x = 10; x < 58; x += 8) pix(gd, x, 13, 1, 4, '#8c6a44');
  salida.docks = muelles;
  const edificios = lienzo(64, 64), ge2 = edificios.getContext('2d');
  pix(ge2, 8, 26, 48, 28, '#65727c'); pix(ge2, 12, 20, 16, 8, '#7c8992'); pix(ge2, 34, 14, 4, 42, '#39464f'); pix(ge2, 30, 14, 14, 3, '#39464f'); pix(ge2, 42, 14, 14, 2, '#a9b4ba');
  salida.buildings = edificios;
  const decor = lienzo(128, 128), gdec = decor.getContext('2d');
  pix(gdec, 20, 28, 8, 12, '#f2b43c'); pix(gdec, 22, 24, 4, 4, '#fff0a8');
  pix(gdec, 76, 20, 3, 8, '#ffffff'); pix(gdec, 79, 22, 8, 2, '#ffffff'); pix(gdec, 86, 20, 3, 8, '#ffffff');
  pix(gdec, 40, 76, 40, 5, '#3d4b57'); pix(gdec, 58, 44, 4, 36, '#3d4b57'); pix(gdec, 52, 44, 20, 3, '#3d4b57');
  salida.decorations = decor;
  return salida;
}
const comunes = baldosas();
for (const [nombre, c] of Object.entries(comunes)) archivos[RAIZ + 'shared/' + nombre + '.png'] = c.toDataURL('image/png');
informe.push(`baldosas compartidas: ${Object.keys(comunes).length} PNG (water, waves, foam, clouds, rocks, palms, coast, sand, docks, buildings, decorations)`);

for (let n = 1; n <= 5; n++) {
  const def = ESCENARIOS[n], carpeta = RAIZ + 'level-' + String(n).padStart(2, '0') + '/', mapa = generarNivel(n);
  const arriba = mapa.filas * 4 - 320;
  const zonas = def.zonas.map(z => ({ ...z, clases: z.nombre.includes('Mar abierto') || z.nombre.includes('Canal') || z.nombre.includes('Aguas') ? ['agua', 'costa'] : ['agua', 'costa', 'tierra', 'arrecife'] }));
  archivos[carpeta + 'scenario.json'] = JSON.stringify({ version: 1, ...def, capas: def.capas, zonas }, null, 2) + '\n';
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
      decoraciones.push({ x: Math.min(ANCHO - 4, col * 4 + 6 + Math.floor(h(f, col, 5) * 8)), y: Math.min(ALTO - 4, f * 4 - arriba + 8), sprite, escala: 0.8 + h(semillaVisual, 1) * 0.5, rotacion: 0, capa: sprite === 'nube' ? 'nubes' : 'decoraciones', animacion: sprite === 'boya' || sprite === 'gaviota' ? 'vaiven' : null, semilla: semillaVisual % 100000, sombra: ['palmera', 'grua', 'edificio', 'faro'].includes(sprite) });
    }
  }
  archivos[carpeta + 'decorations.json'] = JSON.stringify({ version: 1, cantidad: decoraciones.length, elementos: decoraciones }, null, 2) + '\n';
  informe.push(`nivel ${n} (${def.id}): ${zonas.length} zonas, ${decoraciones.length} decoraciones, salida ${def.transiciones.siguiente ?? 'jefe'}`);
}
archivos[RAIZ + 'animations.json'] = JSON.stringify({
  version: 1, generadoPor: 'herramientas/etapa9.js', celda: 64,
  animaciones: { water: { ciclo: 180, capas: 1 }, waves: { ciclo: 96, desplazamiento: [1, 0.35] }, foam: { ciclo: 72, intermitente: true }, clouds: { ciclo: 240, parallax: 0.72 } },
  transiciones: Object.fromEntries(Object.entries(ESCENARIOS).map(([n, d]) => [n, d.transiciones])),
}, null, 2) + '\n';
archivos[RAIZ + 'README.md'] = `# Escenarios marítimos (etapa 9)\n\nFondos derivados de las cinco láminas de hlpiloto/9/91.png…95.png, guardadas sin cambios en originals/. Cada level-0n/ tiene su fondo, su definición, su máscara y sus decoraciones. Las baldosas transparentes están en shared/.\n\n| Nivel | Escenario | Lámina | Paleta |\n|---|---|---|---|\n${[1, 2, 3, 4, 5].map(n => `| ${n} | ${ESCENARIOS[n].nombre} | ${FUENTES[n]} | ${ESCENARIOS[n].paleta.profundo} → ${ESCENARIOS[n].paleta.superficial} |`).join('\n')}\n\nLa dirección artística es pixel art de 16 bits en vista superior; no hay horizonte ni enemigos en los fondos. El agua, las nubes y los reflejos se animan por código sin tocar la simulación. Las máscaras lógicas siguen siendo las celdas de ui/piloto/niveles.js: los archivos terrain.json las documentan y los puntos de aparición se validan contra ellas sin mover enemigos.\n\nPendiente: las láminas AI son fondos opacos, no hojas de sprites con transparencia; por eso las decoraciones independientes se generan como baldosas procedurales. No hay cuadros de espuma por barco ni oleaje costero dedicado: se reutiliza el motor de efectos de la etapa 7. Tampoco hay arte definitivo para el primer jefe (etapa 9 no lo rediseña).\n`;
archivos['docs/etapa9-recursos.json'] = JSON.stringify({
  generadoPor: 'node pruebas/navegador.mjs herramienta:etapa9',
  fuentes: FUENTES, imagenes: Object.keys(comunes).length + 5,
  niveles: Object.fromEntries(Object.entries(ESCENARIOS).map(([n, d]) => [n, { id: d.id, nombre: d.nombre, semilla: d.semilla, zonas: d.zonas.length, transicion: d.transiciones }])),
  informe,
}, null, 2) + '\n';
await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe: informe.join('\n'), capturas, archivos }) });
