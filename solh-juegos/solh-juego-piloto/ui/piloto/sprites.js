// LH Piloto: sistema de sprites del modo mejorado. Carga hojas (PNG + definición JSON) con caché, recorta cuadros y los dibuja con ancla, escala,
// rotación y transparencia. Si una hoja no se puede cargar, `cargarHoja` devuelve null y el juego usa el arte procedural (nunca se rompe).
import { MINIJEFES13 } from './minijefes.js';
// Etapa 14: los cuatro jefes principales tienen la misma estructura de hoja que los minijefes; se cargan solo si se activa la opción experimental.
import { JEFES14 } from './jefes.js';
// Etapa 15: las seis hojas de aeronaves; Classic se carga igual que en la etapa 1, las demás solo cuando se seleccionan.
import { IDS_AVIONES } from './aviones.js';

const hojas = new Map();

function imagen(url) {
  return new Promise((resolver, rechazar) => { const i = new Image(); i.onload = () => resolver(i); i.onerror = () => rechazar(new Error('No se pudo cargar ' + url)); i.src = url; });
}

/** Hoja de la carpeta `url` (con `animations.json` y la imagen que nombra la definición, por omisión `aircraft.png`). Se carga una sola vez. */
export function cargarHoja(url, archivo = 'aircraft.png', manifiesto = 'animations.json') {
  const clave = url + '|' + archivo + '|' + manifiesto;
  if (!hojas.has(clave)) {
    hojas.set(clave, (async () => {
      try {
        const def = await (await fetch(new URL(manifiesto, url))).json();
        // Una hoja puede repartir sus animaciones en varias imágenes (cada animación dice su `archivo` y su `celda`).
        const nombres = [...new Set(Object.values(def.animaciones).map(a => a.archivo ?? archivo))];
        const imgs = Object.fromEntries(await Promise.all(nombres.map(async n => [n, await imagen(new URL(n, url).href)])));
        return crearHoja(imgs, def, archivo);
      } catch (e) {
        console.warn('LH Piloto: se usa el arte procedural.', e.message);
        return null;
      }
    })());
  }
  return hojas.get(clave);
}

/** Hoja a partir de las imágenes ya cargadas (una imagen, o { archivo: imagen }) y su definición (también lo usan las pruebas). */
export function crearHoja(imgs, def, archivo = 'aircraft.png') {
  const porArchivo = imgs instanceof Image || imgs?.width ? { [archivo]: imgs } : imgs;
  const cuadros = new Map();
  return {
    def, celda: def.celda,
    /** El cuadro `i` de la animación `anim` como lienzo propio (cacheado): para derivar sombras y destellos. */
    lienzo(anim, i) {
      const clave = anim + ':' + i;
      let c = cuadros.get(clave);
      if (!c) {
        const A = def.animaciones[anim], celda = A.celda ?? def.celda, img = porArchivo[A.archivo ?? archivo];
        c = document.createElement('canvas');
        c.width = c.height = celda;
        const columnas = Math.floor(img.width / celda);
        // Las hojas tradicionales asignan una fila por estado. Las compactas empiezan
        // en una celda lineal y pueden continuar en la fila siguiente.
        const celdaLineal = A.inicio + i;
        const columna = A.inicio === undefined ? i : celdaLineal % columnas;
        const fila = A.inicio === undefined ? A.fila : Math.floor(celdaLineal / columnas);
        const x = columna * celda, y = fila * celda;
        c.getContext('2d').drawImage(img, x, y, celda, celda, 0, 0, celda, celda);
        cuadros.set(clave, c);
      }
      return c;
    },
  };
}

/** Las 8 hojas de cazas enemigos (etapa 3), por clave de modelo; las que no carguen quedan en null (se usa el arte procedural). */
export async function cargarCazas(base) {
  const claves = ['light', 'red', 'heavy', 'interceptor', 'assault', 'elite', 'experimental', 'nocturnal'];
  const hojas = await Promise.all(claves.map(k => cargarHoja(new URL(k + '/', base))));
  return Object.fromEntries(claves.map((k, i) => [k, hojas[i]]));
}
/**
 * Etapa 13: las hojas de los dieciséis minijefes. Cada carpeta tiene un PNG por estado y su `animations.json`; se cargan solo con la configuración
 * experimental (`?minijefes` en la URL del juego), para que la campaña original no pague dieciséis hojas nuevas.
 */
export async function cargarMinijefes(base, ids = Object.keys(MINIJEFES13)) {
  const cargadas = await Promise.all(ids.map(id => cargarHoja(new URL(id + '/', base))));
  return Object.fromEntries(ids.map((id, i) => [id, cargadas[i]]));
}

/**
 * Etapa 15: seis hojas de aeronaves indexadas por id. Se cargan todas al montar el juego para que la selección provisional sea inmediata;
 * si alguna falta, su entrada queda en null y el dibujo usa el arte procedural de la etapa 1.
 */
export async function cargarAviones(base, ids = IDS_AVIONES) {
  const cargadas = await Promise.all(ids.map(id => cargarHoja(new URL(id + '/', base))));
  return Object.fromEntries(ids.map((id, i) => [id, cargadas[i]]));
}

/** Piezas compartidas (etapa 13): cuerpo, torretas, motores y módulos para los componentes destructibles. */
export function cargarComponentesMinijefe(base) {
  return cargarHoja(new URL('shared/', base), 'body.png');
}

/**
 * Etapa 14: las hojas de los cuatro jefes principales. Cada carpeta trae un PNG por estado y seis capas (casco, torretas, motores, núcleo,
 * escudo y daños). Se cargan solo con `?jefes`; sin la opción, el juego no pide estos archivos.
 */
export async function cargarJefes(base, ids = Object.keys(JEFES14)) {
  const cargadas = await Promise.all(ids.map(id => cargarHoja(new URL(id + '/', base))));
  return Object.fromEntries(ids.map((id, i) => [id, cargadas[i]]));
}

/** Piezas compartidas (etapa 14): atlas propio para los componentes de los cuatro jefes. */
export function cargarComponentesJefe(base) {
  return cargarHoja(new URL('shared/', base), 'body.png');
}

/** Las seis hojas de bombarderos, incluidas las láminas independientes de Fortaleza y Titán. */
export async function cargarBombarderos(base) {
  const claves = ['classic', 'heavy', 'naval', 'phantom', 'fortress', 'titan'];
  const hojas = await Promise.all(claves.map(k => cargarHoja(new URL(k + '/', base))));
  return Object.fromEntries(claves.map((k, i) => [k, hojas[i]]));
}
/** Hojas de superficie. Los modelos sin hoja disponible conservan su dibujo de reserva. */
export async function cargarSuperficie(base) {
  const rutas = { 'light-tank': 'ground/light-tank/', 'heavy-tank': 'ground/heavy-tank/', 'missile-launcher': 'ground/missile-launcher/', destroyer: 'naval/destroyer/', 'patrol-boat': 'naval/patrol-boat/',
    'torpedo-boat': 'naval/torpedo-boat/', corvette: 'naval/corvette/',
    submarine: 'naval/submarine/', cruiser: 'naval/cruiser/' };
  const cargarModelo = async ([id, ruta]) => {
    const url = new URL(ruta, base);
    const original = cargarHoja(url, 'body.png');
    if (!ruta.startsWith('naval/')) return [id, await original];
    const anexos = [cargarHoja(url, 'body.png', `ampliacion-${id}.json`)];
    if (id === 'submarine') anexos.push(cargarHoja(url, 'body.png', 'ampliacion-transiciones.json'));
    const [hoja, ...ampliaciones] = await Promise.all([original, ...anexos]);
    if (!hoja) return [id, null];
    const proveedores = Object.fromEntries(ampliaciones.filter(Boolean).flatMap(a =>
      Object.keys(a.def.animaciones).map(estado => [estado, a])));
    return [id, {
      ...hoja,
      def: { ...hoja.def, animaciones: { ...hoja.def.animaciones,
        ...Object.fromEntries(Object.entries(proveedores).map(([estado, a]) => [estado, a.def.animaciones[estado]])) } },
      lienzo(estado, i) { return (proveedores[estado] ?? hoja).lienzo(estado, i); },
    }];
  };
  const efectos = cargarHoja(new URL('naval/effects/', base), 'body.png', 'ampliacion-efectos.json');
  const modelos = await Promise.all(Object.entries(rutas).map(cargarModelo));
  return Object.fromEntries([...modelos, ['efectosMaritimos', await efectos]]);
}
// Hojas de premios por id del registro y animación compartida de recogida.
export async function cargarPremios(base, registro) {
  const ids = Object.keys(registro);
  const hojas = await Promise.all([...ids.map(id => cargarHoja(new URL(registro[id].sprite + '/', base), 'icon.png')), cargarHoja(new URL('effects/', base), 'pickup.png')]);
  const out = Object.fromEntries(ids.map((id, i) => [id, hojas[i]]));
  out.efectos = hojas[ids.length];
  return out;
}
export async function cargarEscenarios(base, nivelesObjetivo = [1, 2, 3, 4, 5], nombres = ['water', 'waves', 'foam', 'clouds', 'rocks', 'palms', 'coast', 'sand', 'docks', 'buildings', 'decorations'], prefijo = '') {
  const json = async ruta => { try { return await (await fetch(new URL(ruta, base))).json(); } catch { return null; } };
  const img = async ruta => { try { return await imagen(new URL(ruta, base).href); } catch { return null; } };
  const [comunesListos, animaciones, ornamentos] = await Promise.all([
    Promise.all(nombres.map(n => img('shared/' + n + '.png'))),
    json('animations.json'),
    img('shared/ornamentos.png'),
  ]);
  const comunes = Object.fromEntries(nombres.map((n, i) => [prefijo + n, comunesListos[i]]));
  if (ornamentos) comunes['ornamentos_' + Math.ceil(nivelesObjetivo[0] / 5)] = ornamentos;
  const niveles = await Promise.all(nivelesObjetivo.map(async n => {
    const carpeta = 'level-' + String(n).padStart(2, '0') + '/';
    const [fondo, scenario, terrain, decorations] = await Promise.all([
      img(carpeta + 'background.png'), json(carpeta + 'scenario.json'), json(carpeta + 'terrain.json'), json(carpeta + 'decorations.json'),
    ]);
    return [n, { fondo, scenario, terrain, decorations }];
  }));
  return {
    fondos: Object.fromEntries(niveles.map(([n, v]) => [n, v.fondo])),
    definiciones: Object.fromEntries(niveles.filter(([, v]) => v.scenario).map(([n, v]) => [n, v.scenario])),
    terrenos: Object.fromEntries(niveles.filter(([, v]) => v.terrain).map(([n, v]) => [n, v.terrain])),
    decoraciones: Object.fromEntries(niveles.filter(([, v]) => v.decorations).map(([n, v]) => [n, v.decorations])),
    animaciones, comunes,
  };
}
/**
 * Atlas decorativo del complemento de la etapa 11. Carga `atlas/objects.png` y `atlas/manifest.json`; el manifiesto trae
 * los recortes, sus anclas y la distribución determinista por nivel. Si falta, el capítulo desértico sigue con la baldosas procedurales.
 */
export async function cargarAtlasDesierto(base) {
  try {
    const [manifest, img] = await Promise.all([
      (await fetch(new URL('manifest.json', base))).json(),
      imagen(new URL('objects.png', base).href),
    ]);
    return { img, manifest };
  } catch (e) {
    console.warn('LH Piloto: atlas desértico no disponible, se usan las baldosas procedurales.', e.message);
    return null;
  }
}

/** Qué hoja usa cada tipo de enemigo de la simulación. */
export const HOJA_DE = { caza: 'light', rojo: 'red', pesado: 'heavy', interceptor: 'interceptor', ataque: 'assault', elite: 'elite', experimental: 'experimental', nocturno: 'nocturnal' };

/** Dibuja un lienzo con su ancla en (x, y) píxeles, con escala (o escala x/y), rotación (radianes) y transparencia. */
export function dibujarAnclado(ctx, lienzo, x, y, { escala = 1, escalaY = escala, rotacion = 0, alfa = 1, ancla = [lienzo.width / 2, lienzo.height / 2] } = {}) {
  ctx.save();
  ctx.globalAlpha = alfa;
  ctx.translate(Math.round(x), Math.round(y));
  if (rotacion) ctx.rotate(rotacion);
  if (escala !== 1 || escalaY !== 1) ctx.scale(escala, escalaY);
  ctx.drawImage(lienzo, -ancla[0], -ancla[1]);
  ctx.restore();
}
