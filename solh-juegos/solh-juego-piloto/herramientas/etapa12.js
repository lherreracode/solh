// Etapa 12: procesa los recortes nocturnos del ZIP en fondos, baldosas y configuraciones del capítulo 4. Se ejecuta con
//   node pruebas/navegador.mjs herramienta:etapa12
// El navegador sirve /recursos/originales/ y escribe solo en ui/piloto/sprites/ y docs/.
// No importa ESCENARIOS[16..20]: la herramienta define sus propios datos para poder ejecutarse mientras se edita escenarios.js.
import { generarNivel, C, NOMBRES } from '/apps/piloto/piloto/niveles.js';
import { ANCHO, ALTO } from '/apps/piloto/piloto/constantes.js';

const RAIZ = 'ui/piloto/sprites/scenarios/night/';
const FUENTES = {
  16: 'etapa12-mar-nocturno.png',
  17: 'etapa12-tormenta.png',
  18: 'etapa12-rayos.png',
  19: 'etapa12-ultimo-frente.png',
  20: 'etapa12-gran-escuadra.png',
};
const COMPOSICION = 'etapa12-composicion.png';
const IDS = { 16: 'mar-nocturno', 17: 'tormenta', 18: 'rayos', 19: 'ultimo-frente', 20: 'gran-escuadra' };
const ESTILOS = { 16: 'mar-nocturno', 17: 'tormenta', 18: 'rayos', 19: 'ultimo-frente', 20: 'jefe' };
const CAPAS_NOCHE = ['terreno', 'agua', 'estructuras', 'decoraciones', 'sombras', 'enemigos', 'aeronaves', 'iluminacion', 'reflectores', 'nubes', 'lluvia', 'particulas', 'proyectiles', 'criticos', 'interfaz'];
const SPRITES_DE = {
  [C.HONDO]: ['roca', 'boya'],
  [C.BAJO]: ['boya', 'plataforma'],
  [C.ARENA]: ['pista', 'luz'],
  [C.TIERRA]: ['edificio', 'hangar', 'radar'],
  [C.DENSO]: ['torre', 'plataforma', 'antena'],
};
const PALETAS = {
  16: { profundo: '#050a24', medio: '#101f47', superficial: '#28406e', espuma: '#9fc6e8', arena: '#3d4a63', vegetacion: '#264054', sombra: '#020610', luz: '#cfe4ff' },
  17: { profundo: '#060a1c', medio: '#142337', superficial: '#30465a', espuma: '#b6cad6', arena: '#39424c', vegetacion: '#203040', sombra: '#01040c', luz: '#dbe8f0' },
  18: { profundo: '#070620', medio: '#1a1b46', superficial: '#37315f', espuma: '#c4b8f0', arena: '#3b3a55', vegetacion: '#232546', sombra: '#02020e', luz: '#d6ccff' },
  19: { profundo: '#080b1c', medio: '#182034', superficial: '#354054', espuma: '#b7c4d4', arena: '#444a55', vegetacion: '#27303c', sombra: '#02040a', luz: '#ffd9a0' },
  20: { profundo: '#050718', medio: '#141a38', superficial: '#2e3a63', espuma: '#c0cdf0', arena: '#3d4560', vegetacion: '#222c48', sombra: '#010309', luz: '#bcd4ff' },
};
const ZONAS_NOCHE = [
  [{ hasta: 650, nombre: 'Entrada al océano nocturno' }, { hasta: 1500, nombre: 'Mar abierto' }, { hasta: 2400, nombre: 'Islas y faros' }, { hasta: 3300, nombre: 'Instalaciones costeras' }, { hasta: 4200, nombre: 'Formación de nubes' }],
  [{ hasta: 650, nombre: 'Calma antes de la tormenta' }, { hasta: 1500, nombre: 'Lluvia ligera' }, { hasta: 2400, nombre: 'Oleaje y lluvia moderada' }, { hasta: 3300, nombre: 'Tormenta intensa' }, { hasta: 4200, nombre: 'Disminución progresiva' }],
  [{ hasta: 650, nombre: 'Océano en calma' }, { hasta: 1500, nombre: 'Torres e instalaciones' }, { hasta: 2400, nombre: 'Actividad eléctrica' }, { hasta: 3300, nombre: 'Plataformas iluminadas' }, { hasta: 4200, nombre: 'Hacia el último frente' }],
  [{ hasta: 650, nombre: 'Instalaciones periféricas' }, { hasta: 1500, nombre: 'Complejo industrial' }, { hasta: 2400, nombre: 'Base aérea' }, { hasta: 3300, nombre: 'Zona defensiva' }, { hasta: 4200, nombre: 'Acceso a la fortaleza final' }],
  [{ hasta: 650, nombre: 'Aproximación marítima' }, { hasta: 1500, nombre: 'Defensas exteriores' }, { hasta: 2400, nombre: 'Plataformas militares' }, { hasta: 3300, nombre: 'Complejo central' }, { hasta: 4200, nombre: 'Arena del jefe final' }],
];
const FUENTES_LUZ = {
  faro: [
    { tipo: 'faro', cantidad: 2, radio: 68, color: '#ffe0a0', intensidad: 0.5, animacion: 'pulso' },
    { tipo: 'navegacion', cantidad: 3, radio: 30, color: '#7ad7ff', intensidad: 0.34, animacion: 'parpadeo' },
    { tipo: 'edificio', cantidad: 2, radio: 44, color: '#ffb46a', intensidad: 0.32, animacion: 'fijo' },
  ],
  rayos: [
    { tipo: 'torre', cantidad: 3, radio: 52, color: '#9a8cff', intensidad: 0.44, animacion: 'pulso' },
    { tipo: 'plataforma', cantidad: 2, radio: 40, color: '#7ad7ff', intensidad: 0.3, animacion: 'fijo' },
    { tipo: 'rayo', cantidad: 1, radio: 120, color: '#c7c2ff', intensidad: 0.22, animacion: 'destello' },
  ],
  frente: [
    { tipo: 'pista', cantidad: 2, radio: 54, color: '#ffd48a', intensidad: 0.45, animacion: 'fijo' },
    { tipo: 'hangar', cantidad: 2, radio: 46, color: '#ffb46a', intensidad: 0.34, animacion: 'pulso' },
    { tipo: 'advertencia', cantidad: 3, radio: 34, color: '#ff5a58', intensidad: 0.5, animacion: 'parpadeo' },
  ],
  escuadra: [
    { tipo: 'plataforma', cantidad: 3, radio: 58, color: '#7ad7ff', intensidad: 0.46, animacion: 'pulso' },
    { tipo: 'hangar', cantidad: 2, radio: 52, color: '#ffb46a', intensidad: 0.38, animacion: 'fijo' },
    { tipo: 'advertencia', cantidad: 3, radio: 36, color: '#ff5a58', intensidad: 0.52, animacion: 'parpadeo' },
  ],
};

const archivos = {}, capturas = {}, informe = [];
/** Misma función hash determinista que etapa11: la aleatoriedad ambiental nunca toca el generador de la partida. */
const h = (a, b = 0, c = 0) => { let v = (a * 374761393 + b * 668265263 + c * 1442695041) | 0; v = (v ^ (v >>> 13)) * 1274126177; return ((v ^ (v >>> 16)) >>> 0) / 4294967296; };
const lienzo = (w, h2) => { const c = document.createElement('canvas'); c.width = w; c.height = h2; return c; };
const pix = (g, x, y, w, h2, color) => { g.fillStyle = color; g.fillRect(x, y, w, h2); };
const imagen = ruta => new Promise((res, rej) => { const i = new Image(); i.onload = () => res(i); i.onerror = () => rej(new Error('No se pudo cargar ' + ruta)); i.src = ruta; });
const datos = blob => new Promise(res => { const l = new FileReader(); l.onload = () => res(l.result); l.readAsDataURL(blob); });
const nombreNivel = n => 'level-' + String(n).padStart(2, '0');
const climaDe = n => ({
  activa: n >= 17, duracion: generarNivel(n).largo, direccion: -1,
  maxGotas: n === 17 ? 160 : n === 18 ? 130 : n === 19 ? 90 : 70,
  frecuenciaRayos: 300,
  reflejos: n === 16 ? 0.9 : n === 17 ? 0.35 : n === 18 ? 0.6 : n === 19 ? 0.5 : 0.75,
  rayos: { activos: n === 18, intensidad: 0.24, ramificaciones: 3, reflejo: 0.3 },
  fuentes: FUENTES_LUZ[n <= 17 ? 'faro' : n === 18 ? 'rayos' : n === 19 ? 'frente' : 'escuadra'],
  reflectores: n <= 16 ? 0 : n === 17 ? 1 : n === 18 ? 1 : n === 19 ? 3 : 4,
});
const transicionDe = n => ({ siguiente: n < 20 ? n + 1 : null, estilo: ESTILOS[n], duracion: 90 });

/**
 * Nivelación suave antes de escalar: LUT por canal con gamma 0.72, contraste 1.06 alrededor de 128,
 * realce de sombras +5 y compresión de altos (>200) a 0.72. No invierte ni recorta contenido.
 * Además sustituye la franja horizontal muy brillante del final del recorte (fila ~896 de 909)
 * por filas vecinas reflejadas, para que no quede una línea de horizonte al empalmar el fondo.
 */
function nivelar(img) {
  const w = img.width, h2 = img.height;
  const c = lienzo(w, h2), g = c.getContext('2d', { willReadFrequently: true });
  g.drawImage(img, 0, 0);
  const d = g.getImageData(0, 0, w, h2), p = d.data;
  const media = new Float64Array(h2);
  for (let y = 0; y < h2; y++) {
    let s = 0;
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      s += 0.2126 * p[i] + 0.7152 * p[i + 1] + 0.0722 * p[i + 2];
    }
    media[y] = s / w;
  }
  let banda = -1;
  const desde = Math.floor(h2 * 0.94);
  for (let y = desde; y < h2 - 2 && banda < 0; y++) {
    let base = 0;
    for (let k = 1; k <= 24; k++) base += media[Math.max(0, y - k)];
    base /= 24;
    if (media[y] > base * 1.5 && media[y] > 95) banda = y;
  }
  if (banda >= 0) {
    const trozo = Math.max(1, h2 - banda);
    for (let y = banda; y < h2; y++) {
      const src = Math.max(0, banda - 1 - ((y - banda) % trozo));
      p.copyWithin(y * w * 4, src * w * 4, (src + 1) * w * 4);
      media[y] = media[src];
    }
  }
  const lut = new Uint8Array(256);
  for (let v = 0; v < 256; v++) {
    let x = Math.pow(v / 255, 0.72) * 255;
    x = (x - 128) * 1.06 + 128 + 5;
    if (x > 200) x = 200 + (x - 200) * 0.72;
    lut[v] = Math.max(0, Math.min(255, Math.round(x)));
  }
  for (let i = 0; i < p.length; i += 4) {
    p[i] = lut[p[i]]; p[i + 1] = lut[p[i + 1]]; p[i + 2] = lut[p[i + 2]]; p[i + 3] = 255;
  }
  g.putImageData(d, 0, 0);
  return { imagen: c, banda };
}

/** Segmentos de referencia: se repite la tira espejando para evitar cortes bruscos, como en etapa11. */
function fondoLargo(fondo, altura) {
  const c = lienzo(480, altura), g = c.getContext('2d');
  g.imageSmoothingEnabled = false;
  for (let y = 0, i = 0; y < altura; y += fondo.height, i++) {
    if (i % 2) { g.save(); g.translate(0, y + fondo.height); g.scale(1, -1); g.drawImage(fondo, 0, 0); g.restore(); }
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
  cg.drawImage(fondo, 0, 0, 480, 640, 0, 0, 480, 640);
  capturas['etapa12-fondo-' + String(n).padStart(2, '0')] = ctl.toDataURL();
}

/** Trece baldosas transparentes, procedurales y deterministas. No son arte definitivo: se usan con baja opacidad en el motor. */
function baldosas() {
  const salida = {};
  const agua = lienzo(64, 64), ga = agua.getContext('2d');
  pix(ga, 0, 0, 64, 64, 'rgba(12,24,56,0.55)');
  for (let i = 0; i < 120; i++) pix(ga, Math.floor(h(i, 121) * 64), Math.floor(h(i, 122) * 64), 2, 1, h(i, 123) > 0.72 ? 'rgba(96,158,214,0.5)' : 'rgba(28,52,104,0.55)');
  salida.water = agua;
  const olas = lienzo(64, 64), go = olas.getContext('2d');
  for (let y = 4; y < 64; y += 12) for (let x = 0; x < 64; x += 16) {
    const d = Math.floor(h(x, y, 124) * 6);
    pix(go, x + d, y, 10, 1, 'rgba(122,183,224,0.55)');
    pix(go, x + d + 2, y + 1, 6, 1, 'rgba(52,92,150,0.5)');
  }
  salida.waves = olas;
  const espuma = lienzo(64, 64), ge = espuma.getContext('2d');
  for (let i = 0; i < 62; i++) pix(ge, Math.floor(h(i, 131) * 62), Math.floor(h(i, 132) * 62), 2 + Math.floor(h(i, 133) * 3), 1, h(i, 134) > 0.5 ? 'rgba(198,230,250,0.62)' : 'rgba(130,178,214,0.45)');
  salida.foam = espuma;
  const nubes = lienzo(128, 128), gn = nubes.getContext('2d');
  for (let i = 0; i < 26; i++) {
    const x = Math.floor(h(i, 141) * 112), y = Math.floor(h(i, 142) * 116);
    gn.globalAlpha = 0.06 + h(i, 143) * 0.12;
    gn.fillStyle = h(i, 144) > 0.62 ? '#8a82b4' : '#394462';
    gn.beginPath(); gn.ellipse(x, y, 9 + h(i, 145) * 16, 4 + h(i, 146) * 8, 0, 0, Math.PI * 2); gn.fill();
  }
  gn.globalAlpha = 1;
  salida.clouds = nubes;
  const lluvia = lienzo(32, 32), gr = lluvia.getContext('2d');
  for (let i = 0; i < 16; i++) {
    const x = Math.floor(h(i, 151) * 30), y = Math.floor(h(i, 152) * 28);
    pix(gr, x, y, 1, 3 + Math.floor(h(i, 153) * 4), 'rgba(166,204,232,0.5)');
    pix(gr, x - 1, y + 2, 1, 2, 'rgba(96,140,190,0.3)');
  }
  salida.rain = lluvia;
  const rayos = lienzo(128, 128), gy = rayos.getContext('2d');
  gy.lineWidth = 2; gy.strokeStyle = 'rgba(222,214,255,0.85)'; gy.beginPath(); gy.moveTo(66, 4);
  let rx = 66, ry = 4;
  for (let i = 1; i <= 10; i++) { rx += Math.floor(h(i, 161) * 19) - 9; ry = 4 + i * 11; gy.lineTo(rx, ry); }
  gy.stroke();
  gy.lineWidth = 1; gy.strokeStyle = 'rgba(148,126,244,0.6)';
  for (let r = 0; r < 3; r++) {
    const i = 3 + r * 3, x = 66 + Math.floor(h(i, 162) * 19) - 9, y = 4 + i * 11;
    gy.beginPath(); gy.moveTo(x, y); gy.lineTo(x + 12 + Math.floor(h(r, 163) * 10), y + 14); gy.lineTo(x + 8 + Math.floor(h(r, 164) * 16), y + 24); gy.stroke();
  }
  salida.lightning = rayos;
  const reflejos = lienzo(64, 64), gre = reflejos.getContext('2d');
  for (let i = 0; i < 30; i++) {
    const x = Math.floor(h(i, 171) * 62), y = Math.floor(h(i, 172) * 60);
    const color = h(i, 173) > 0.78 ? 'rgba(255,176,106,0.5)' : h(i, 173) > 0.62 ? 'rgba(255,90,88,0.42)' : 'rgba(122,215,255,0.5)';
    pix(gre, x, y, 1 + Math.floor(h(i, 174) * 2), 2 + Math.floor(h(i, 175) * 7), color);
  }
  salida.reflections = reflejos;
  const luces = lienzo(32, 32), gl = luces.getContext('2d');
  for (let r = 14; r >= 1; r--) {
    gl.globalAlpha = 0.02 + (14 - r) * 0.006;
    gl.fillStyle = r % 3 === 0 ? '#ffb46a' : r % 3 === 1 ? '#7ad7ff' : '#ff5a58';
    gl.beginPath(); gl.arc(16, 16, r, 0, Math.PI * 2); gl.fill();
  }
  gl.globalAlpha = 1;
  pix(gl, 14, 14, 4, 4, 'rgba(255,240,200,0.9)');
  salida.lights = luces;
  const edificios = lienzo(64, 64), gedi = edificios.getContext('2d');
  pix(gedi, 10, 20, 44, 34, 'rgba(30,38,58,0.85)');
  pix(gedi, 14, 14, 16, 8, 'rgba(52,62,84,0.85)');
  pix(gedi, 34, 12, 18, 10, 'rgba(44,52,74,0.85)');
  for (let i = 0; i < 18; i++) pix(gedi, 13 + Math.floor(h(i, 181) * 38), 24 + Math.floor(h(i, 182) * 26), 3, 2, 'rgba(255,190,110,0.62)');
  pix(gedi, 50, 12, 3, 3, 'rgba(255,90,88,0.75)');
  salida.buildings = edificios;
  const hangares = lienzo(64, 64), gh = hangares.getContext('2d');
  pix(gh, 6, 14, 52, 38, 'rgba(28,36,56,0.86)');
  pix(gh, 10, 10, 44, 6, 'rgba(58,70,92,0.86)');
  for (let x = 10; x < 58; x += 8) pix(gh, x, 20, 1, 30, 'rgba(96,116,146,0.35)');
  pix(gh, 28, 36, 10, 16, 'rgba(16,22,38,0.9)');
  pix(gh, 54, 10, 3, 3, 'rgba(255,90,88,0.8)');
  salida.hangars = hangares;
  const radar = lienzo(32, 32), gra = radar.getContext('2d');
  pix(gra, 14, 14, 3, 14, 'rgba(112,126,150,0.9)');
  pix(gra, 6, 8, 20, 4, 'rgba(148,164,188,0.85)');
  pix(gra, 10, 4, 12, 3, 'rgba(92,104,132,0.85)');
  pix(gra, 14, 3, 3, 3, 'rgba(255,90,88,0.85)');
  salida.radar = radar;
  const plataformas = lienzo(64, 64), gpl = plataformas.getContext('2d');
  pix(gpl, 4, 12, 56, 40, 'rgba(34,46,72,0.82)');
  pix(gpl, 8, 16, 48, 32, 'rgba(52,68,98,0.6)');
  for (let x = 8; x < 56; x += 10) pix(gpl, x, 12, 1, 40, 'rgba(110,132,168,0.4)');
  pix(gpl, 6, 10, 3, 3, 'rgba(122,215,255,0.75)');
  pix(gpl, 55, 50, 3, 3, 'rgba(255,90,88,0.75)');
  salida.platforms = plataformas;
  const decor = lienzo(128, 128), gde = decor.getContext('2d');
  pix(gde, 12, 90, 26, 8, 'rgba(86,98,122,0.7)'); pix(gde, 18, 84, 14, 6, 'rgba(112,126,150,0.65)');
  pix(gde, 52, 92, 4, 12, 'rgba(242,180,60,0.8)'); pix(gde, 50, 88, 8, 4, 'rgba(255,210,122,0.7)');
  pix(gde, 76, 62, 3, 34, 'rgba(120,134,158,0.8)'); pix(gde, 70, 58, 15, 4, 'rgba(164,152,224,0.7)');
  pix(gde, 106, 78, 12, 20, 'rgba(40,52,78,0.8)'); pix(gde, 109, 74, 6, 4, 'rgba(255,90,88,0.78)');
  for (let i = 0; i < 24; i++) pix(gde, Math.floor(h(i, 191) * 126), Math.floor(h(i, 192) * 126), 2, 1, 'rgba(120,178,226,0.35)');
  salida.decorations = decor;
  return salida;
}

function configuracion(n, alto) {
  const zonas = ZONAS_NOCHE[n - 16].map((z, i) => ({ desde: z.desde ?? ZONAS_NOCHE[n - 16][i - 1]?.hasta ?? 0, hasta: z.hasta, nombre: z.nombre, clases: ['agua', 'tierra', 'costa', 'caminos', 'estructuras'] }));
  const transiciones = transicionDe(n);
  const clima = climaDe(n);
  const texturas = {
    fondo: 'background.png', agua: 'shared/water.png', olas: 'shared/waves.png', espuma: 'shared/foam.png',
    nubes: 'shared/clouds.png', lluvia: 'shared/rain.png', rayos: 'shared/lightning.png',
    reflejos: 'shared/reflections.png', luces: 'shared/lights.png', edificios: 'shared/buildings.png',
    hangares: 'shared/hangars.png', radar: 'shared/radar.png', plataformas: 'shared/platforms.png',
    decoraciones: 'shared/decorations.png',
  };
  const mascas = {
    agua: [C.HONDO, C.BAJO], costa: [C.ARENA], tierra: [C.TIERRA, C.DENSO], caminos: [C.ARENA],
    puentes: [C.ARENA, C.TIERRA], muelles: [C.BAJO, C.ARENA], plataformas: [C.TIERRA],
    pistas: [C.ARENA, C.TIERRA], instalaciones: [C.TIERRA, C.DENSO], restringidas: [C.HONDO],
  };
  const puntos = { embarcaciones: [C.HONDO, C.BAJO], vehiculos: [C.TIERRA, C.DENSO, C.ARENA], torretas: [C.ARENA, C.TIERRA, C.DENSO] };
  return {
    scenario: {
      version: 1, id: IDS[n], nombre: NOMBRES[n - 1], capitulo: 4, nivel: n, semilla: 3000 + n,
      paleta: PALETAS[n], texturas, segmentos: [alto], altoSegmento: alto, velocidad: 1, capas: CAPAS_NOCHE,
      zonas, decoraciones: ['roca', 'boya', 'faro', 'plataforma', 'torre', 'radar', 'hangar', 'edificio', 'deposito', 'pista', 'muelle', 'puente', 'luz', 'reflector', 'antena', 'nube'],
      mascas, puntos,
      eventos: ['olas', 'espuma', 'reflejos', 'nubes', 'luces', ...(n >= 17 ? ['lluvia'] : []), ...(n === 18 ? ['rayos'] : [])],
      iluminacion: { sombra: 0.42, reflejo: 0.24, niebla: 0.14, ambiental: 0.38 },
      animaciones: { ola: 96, reflejo: 180, espuma: 72, nube: 240, lluvia: 12, rayo: 36, luz: 96, reflector: 180 },
      rendimiento: { maxDecoraciones: 40, maxOndas: 28, superficies: 3, precarga: [640, 1280, 2560], maxGotas: 160, maxLuces: 14, maxReflejos: 8 },
      clima, transiciones,
    },
    terrain: {
      version: 1, celda: 4, semilla: 3000 + n,
      clases: Object.fromEntries(Object.entries(C).map(([k, v]) => [v, k.toLowerCase()])),
      tipos: mascas, puntos, segmentos: [{ longitud: alto, zonas }],
      notas: 'Las celdas de ui/piloto/niveles.js siguen siendo la máscara lógica; este archivo la documenta. La altura del segmento es la del fondo escalado a 480 px sin deformar.',
    },
  };
}

function decoracionesDe(n, max) {
  const mapa = generarNivel(n), arriba = mapa.filas * 4 - ALTO, salida = [];
  const f0 = Math.max(0, Math.floor(arriba / 4)), f1 = Math.min(mapa.filas, Math.ceil((arriba + ALTO) / 4));
  const estructura = new Set(['faro', 'plataforma', 'torre', 'radar', 'hangar', 'edificio', 'deposito', 'pista', 'muelle', 'puente']);
  const luminaria = new Set(['luz', 'reflector']);
  let semillaVisual = (3000 + n) * 17;
  for (let f = f0; f < f1 && salida.length < max; f += 2) {
    for (let col = 0; col < mapa.columnas && salida.length < max; col += 2) {
      if (h(n, f, col) > 0.11) continue;
      const clase = mapa.celdas[f * mapa.columnas + col], opciones = SPRITES_DE[clase];
      if (!opciones?.length) continue;
      const sprite = opciones[Math.floor(h(col, f, n) * opciones.length) % opciones.length];
      semillaVisual = (semillaVisual * 1103515245 + 12345) >>> 0;
      salida.push({
        x: Math.min(ANCHO - 4, col * 4 + 6 + Math.floor(h(f, col, 5) * 8)),
        y: Math.min(ALTO - 4, f * 4 - arriba + 8),
        sprite, escala: 0.8 + h(semillaVisual, 1) * 0.5, rotacion: 0,
        capa: luminaria.has(sprite) ? 'iluminacion' : estructura.has(sprite) ? 'estructuras' : 'decoraciones',
        animacion: sprite === 'nube' ? 'deriva' : luminaria.has(sprite) || sprite === 'radar' ? 'pulso' : null,
        semilla: semillaVisual % 100000,
        sombra: estructura.has(sprite),
      });
    }
  }
  return salida;
}

try {
  const fuentes = {};
  const alturas = {};
  for (const [n, archivo] of Object.entries(FUENTES)) {
    const numero = Number(n), url = '/recursos/originales/' + archivo;
    const respuesta = await fetch(url);
    if (!respuesta.ok) throw new Error('No se pudo leer ' + url);
    const img = await imagen(url);
    const { imagen: nivelada, banda } = nivelar(img);
    const alto = Math.round(img.height * 480 / img.width);
    // Escalado final sin suavizado: la nivelación se aplicó a la resolución original, antes de escalar.
    const escalada = lienzo(480, alto), eg = escalada.getContext('2d');
    eg.imageSmoothingEnabled = false;
    eg.drawImage(nivelada, 0, 0, 480, alto);
    alturas[numero] = alto;
    fuentes[numero] = escalada;
    guardarFondo(numero, escalada);
    informe.push(archivo + ': original ' + img.width + '×' + img.height + ' → fondo 480×' + alto + ' (gamma 0.72, sin deformar)' + (banda >= 0 ? '; franja de horizonte en fila ' + banda + ' sustituida por filas reflejadas' : '; sin franja horizontal detectable'));
  }
  const comp = await imagen('/recursos/originales/' + COMPOSICION);
  informe.push(COMPOSICION + ': ' + comp.width + '×' + comp.height + ', conservada sin procesar (solo referencia de la composición)');

  const comunes = baldosas();
  for (const [nombre, c] of Object.entries(comunes)) archivos[RAIZ + 'shared/' + nombre + '.png'] = c.toDataURL('image/png');
  informe.push('baldosas compartidas: ' + Object.keys(comunes).length + ' PNG transparentes (water, waves, foam, clouds, rain, lightning, reflections, lights, buildings, hangars, radar, platforms, decorations)');

  for (const n of [16, 17, 18, 19, 20]) {
    const carpeta = RAIZ + nombreNivel(n) + '/';
    const cfg = configuracion(n, alturas[n]);
    const decor = decoracionesDe(n, cfg.scenario.rendimiento.maxDecoraciones);
    archivos[carpeta + 'scenario.json'] = JSON.stringify(cfg.scenario, null, 2) + '\n';
    archivos[carpeta + 'terrain.json'] = JSON.stringify(cfg.terrain, null, 2) + '\n';
    archivos[carpeta + 'decorations.json'] = JSON.stringify({ version: 1, cantidad: decor.length, elementos: decor }, null, 2) + '\n';
    informe.push('nivel ' + n + ' (' + IDS[n] + '): ' + cfg.scenario.zonas.length + ' zonas, ' + decor.length + ' decoraciones, fondo 480×' + alturas[n] + ', salida ' + (cfg.scenario.transiciones.siguiente ?? 'jefe'));
  }

  archivos[RAIZ + 'animations.json'] = JSON.stringify({
    version: 1, generadoPor: 'herramientas/etapa12.js', celda: 64,
    animaciones: {
      water: { ciclo: 180, desplazamiento: [0.22, 0.08] },
      waves: { ciclo: 96, desplazamiento: [0.38, -0.12] },
      foam: { ciclo: 72, desplazamiento: [0.4, 0] },
      rain: { ciclo: 12, direccion: [-0.6, 1], estados: ['seca', 'ligera', 'moderada', 'intensa', 'disminucion'], maximo: 160 },
      lightning: { ciclo: 36, intermitente: true, intensidad: 0.24, ramificaciones: 3, alternativa: 'intensidad-reducida', dano: false },
      clouds: { ciclo: 240, desplazamiento: [0.3, 0.05] },
      reflections: { ciclo: 180, reflejo: true, desplazamiento: [0, 0.14] },
      lights: { ciclo: 96, intermitente: true },
      reflector: { ciclo: 180, oscilacion: true, angulo: 38, alcance: 96, intensidad: 0.35, dano: false },
    },
    transiciones: Object.fromEntries([16, 17, 18, 19, 20].map(n => [n, transicionDe(n)])),
  }, null, 2) + '\n';

  const filas = [16, 17, 18, 19, 20].map(n => '| ' + n + ' | ' + IDS[n] + ' | ' + FUENTES[n] + ' | 480×' + alturas[n] + ' | ' + PALETAS[n].profundo + ' → ' + PALETAS[n].superficial + ' |').join('\n');
  archivos[RAIZ + 'README.md'] = [
    '# Escenarios nocturnos (etapa 12)',
    '',
    'Recursos de los niveles 16 a 20 derivados de los cinco recortes del ZIP de la etapa 12. Los originales se conservan sin modificaciones en `originals/` (y en `recursos/originales/` con nombres `etapa12-*`); `original-composicion.png` se guarda solo como referencia y no se integra. Cada `level-N/` tiene su fondo de 480×(alto exacto), referencias de 480×640/1280/2560, su configuración, su máscara documentada y sus decoraciones. Las baldosas transparentes están en `shared/`.',
    '',
    '| Nivel | Escenario | Recorte | Fondo | Paleta |',
    '|---|---|---|---|---|',
    filas,
    '',
    '## Procesado de los fondos',
    '',
    'Antes de escalar se aplica una LUT por canal: `x = 255·(v/255)^0.72`, `x = 1.06·(x−128)+128+5`, y compresión suave `x = 200+0.72·(x−200)` cuando `x > 200`. Es un realce de gamma 0.72 con contraste 1.06 y +5 de sombras: levanta las zonas casi negras sin invertir ni recortar contenido. El dibujo final a 480 px de ancho se hace con `imageSmoothingEnabled = false`; la altura se calcula como `round(909·480/anchoOriginal)`, sin deformar. Las referencias largas repiten la tira con empalme en espejo.',
    '',
    'Los recortes son fragmentos de una composición en perspectiva, **no tiles continuos ni cenitales puros**. No se han encontrado lunas dentro de los cinco recortes. Sí aparece una franja horizontal muy brillante junto al borde inferior (fila ~896 de 909); se sustituye por filas vecinas reflejadas para que no quede una línea de horizonte al empalmar. El resto de la perspectiva no puede eliminarse sin inventar arte nuevo: **no se garantiza la ausencia total de horizonte/perspectiva** en el fondo final. Es una limitación de las fuentes, no un arte definitivo.',
    '',
    '## Paleta y capas',
    '',
    'Azul oscuro, violeta y gris frío (`#050a24`, `#101f47`, `#28406e`; violeta en `rayos`) con luces cálidas (`#ffb46a`) y de advertencia rojas (`#ff5a58`). Las capas siguen el orden de referencia del pedido (15 capas, de `terreno` a `interfaz`), con `iluminacion`, `reflectores`, `lluvia` y `criticos` por encima de las entidades.',
    '',
    '## Efectos y baldosas',
    '',
    'Lluvia, rayos, reflejos y reflectores son **procedurales y decorativos**, generados por Canvas con la función hash determinista de etapa11 (semilla visual separada de la simulación). No causan daño, no alteran colisiones, IA ni trayectorias, y el motor debe aplicarlos con baja opacidad para no tapar proyectiles. Hay una alternativa de intensidad reducida (`lightning.alternativa`). Las 13 baldosas de `shared/` son dibujo procedural con transparencia real; son recursos de reserva, no arte definitivo. Los sprites de decoración (`roca`, `boya`, `faro`, `plataforma`, `torre`, `radar`, `hangar`, `edificio`, `deposito`, `pista`, `muelle`, `puente`, `luz`, `reflector`, `antena`, `nube`) se documentan en `decorations.json` y no añaden hitboxes.',
    '',
    'Las celdas lógicas de `ui/piloto/niveles.js` siguen siendo la máscara de juego; `terrain.json` solo documenta las clases, puntos y la altura exacta del segmento. La continuidad vertical se suaviza alternando el fondo en espejo.',
    '',
    '## Pendiente',
    '',
    'Faltan láminas cenitales definitivas y una composición continua para los cinco niveles; el horizonte/perspectiva de los recortes no se ha podido eliminar por completo. No se ha introducido luna, jefe ni enemigos en los fondos.',
  ].join('\n') + '\n';

  archivos['docs/etapa12-recursos.json'] = JSON.stringify({
    generadoPor: 'node pruebas/navegador.mjs herramienta:etapa12',
    fuentes: { ...FUENTES, composicion: COMPOSICION, pedido: 'etapa12-pedido.txt' },
    generados: { fondos: [16, 17, 18, 19, 20].map(n => ({ nivel: n, archivo: nombreNivel(n) + '/background.png', ancho: 480, alto: alturas[n] })), baldosas: Object.keys(comunes), configuraciones: [16, 17, 18, 19, 20].map(n => nombreNivel(n) + '/{scenario,terrain,decorations}.json'), animaciones: 'night/animations.json', documentacion: 'night/README.md' },
    faltantes: [
      'Láminas cenitales definitivas: las fuentes son recortes de una composición en perspectiva, no tiles continuos.',
      'No se garantiza la ausencia total de horizonte/perspectiva: solo se ha eliminado la franja horizontal brillante del borde inferior.',
      'No hay luna en los recortes; no se ha inventado una luna artificial.',
      'Lluvia, rayos, reflejos, reflectores y baldosas son procedurales de reserva, no arte definitivo.',
    ],
    inventario: {
      originales: Object.keys(FUENTES).length + 1,
      fondos: Object.keys(fuentes).length * 4,
      baldosas: Object.keys(comunes).length,
      jsonPorNivel: [16, 17, 18, 19, 20].map(n => nombreNivel(n) + '/scenario.json').length * 3 + 1,
      capturas: 5,
    },
    alturas,
    capturas: [16, 17, 18, 19, 20].map(n => 'etapa12-fondo-' + String(n).padStart(2, '0')),
    informe,
  }, null, 2) + '\n';

  await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe: informe.join('\n'), capturas, archivos }) });
} catch (e) {
  console.error(e);
  await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe: 'ERROR en etapa12: ' + (e?.message ?? e), capturas: {}, archivos: {} }) });
}
