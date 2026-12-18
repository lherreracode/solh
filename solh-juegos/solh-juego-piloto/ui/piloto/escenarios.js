import { ALTO, ANCHO, CELDA } from './constantes.js';
import { IMAGEN_DE, IMAGEN_DESIERTO, IMAGEN_NOCHE, TIPOS_DE, escenarioDe, mascaraDe, puntoValido } from './escenariosDatos.js';
import { estadoClima, estadoTormenta } from './escenariosClima.js';
export { CAPAS_DESIERTO, CAPAS_NOCHE, ESTADOS_LLUVIA, ESTADOS_TORMENTA, estadoClima, estadoTormenta } from './escenariosClima.js';
export { ESCENARIOS, TIPOS_DE, escenarioDe, mascaraDe, puntoValido } from './escenariosDatos.js';

export const hash = (a, b = 0, c = 0) => {
  let h = (a * 374761393 + b * 668265263 + c * 1442695041) | 0;
  h = (h ^ (h >>> 13)) * 1274126177;
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};

const texturasLuz = new Map();
/**
 * Textura luminosa de 64×64 precalculada. Se dibuja escalada en cada fuente: así no se crea un degradado nuevo
 * en cada fotograma y el estado del contexto se restaura con `save()`/`restore()` en el llamador.
 */
function texturaLuz(color, cono = false) {
  const clave = (cono ? 'cono:' : 'luz:') + color;
  if (texturasLuz.has(clave)) return texturasLuz.get(clave);
  const lienzo = document.createElement('canvas');
  lienzo.width = lienzo.height = 64;
  const g = lienzo.getContext('2d');
  if (cono) {
    const degradado = g.createLinearGradient(0, 0, 64, 0);
    degradado.addColorStop(0, color);
    degradado.addColorStop(1, 'rgba(0,0,0,0)');
    g.fillStyle = degradado;
    g.beginPath(); g.moveTo(0, 32); g.lineTo(64, 6); g.lineTo(64, 58); g.closePath(); g.fill();
  } else {
    const degradado = g.createRadialGradient(32, 32, 0, 32, 32, 32);
    degradado.addColorStop(0, color);
    degradado.addColorStop(0.4, color + '88');
    degradado.addColorStop(1, 'rgba(0,0,0,0)');
    g.fillStyle = degradado;
    g.fillRect(0, 0, 64, 64);
  }
  texturasLuz.set(clave, lienzo);
  return lienzo;
}

export function crearEscenarios({ ctx, E = 1, pixeles = () => {}, logico = () => {}, perfil = 'medio', reducidos = false, capas = null, hojas = null } = {}) {
  const fondos = hojas?.fondos ?? {};
  const comunes = hojas?.comunes ?? {};
  // Atlas del complemento de la etapa 11: 45 recortes con transparencia real. Solo se dibuja; nunca crea entidades ni colisiones.
  const atlas = hojas?.atlas ?? null;
  const marcosAtlas = new Map((atlas?.manifest?.objetos ?? []).map(o => [o.id, o]));
  const patrones = new Map();
  const patron = img => {
    if (!img) return null;
    if (!patrones.has(img)) patrones.set(img, ctx.createPattern(img, 'repeat'));
    return patrones.get(img);
  };
  const activa = nombre => !capas || capas[nombre] !== false;
  const detalle = perfil === 'bajo' ? 0.45 : perfil === 'medio' ? 0.75 : 1;
  const dibujarFondo = (def, mapa, scroll, t) => {
    pixeles();
    // En el nivel 1, la lámina contiene barcos que parecen objetivos. Se conserva
    // para la portada, pero en combate solo se dibujan sobre el agua las entidades reales.
    const img = mapa.n === 1 ? null : fondos[mapa.n];
    // En 6 y 10, el agua ilustrada es suave: la costa y el relieve los dibuja el terreno.
    const aguaSelvaSuave = mapa.n === 6 || mapa.n === 10;
    if (img) {
      const ancho = ANCHO * E;
      const alto = Math.round(img.height * ancho / img.width);
      const avance = scroll * 0.55 + (reducidos ? 0 : t * 0.04);
      const inicio = Math.floor(avance / alto);
      const desplazamiento = avance - inicio * alto;
      for (let y = -Math.round(desplazamiento), indice = inicio; y < ALTO * E; y += alto, indice++) {
        // Alterna el reflejo vertical para que ambos tramos compartan la misma fila en la unión.
        if (indice % 2) {
          ctx.save();
          ctx.translate(0, y + alto);
          ctx.scale(1, -1);
          ctx.drawImage(img, 0, 0, ancho, alto);
          ctx.restore();
        } else ctx.drawImage(img, 0, y, ancho, alto);
      }
    } else {
      const g = ctx.createLinearGradient(0, 0, 0, ALTO * E);
      g.addColorStop(0, def.paleta.profundo);
      g.addColorStop(0.55, def.paleta.medio);
      g.addColorStop(1, def.paleta.superficial);
      ctx.fillStyle = g;
      ctx.fillRect(0, 0, ANCHO * E, ALTO * E);
    }
    // Un fondo pintado ya trae sus olas y su espuma: las baldosas de agua encima solo agregan ruido y dejan ver la repetición de 64 px.
    const sobrePintado = img ? 0.35 : 1;
    const agua = patron(comunes.water);
    if (agua && activa('fondoMarino')) {
      ctx.save();
      ctx.globalAlpha = 0.22 * detalle * sobrePintado;
      ctx.translate(Math.round(scroll * 0.28 * E) % 64, Math.round(t * 0.12 * E) % 64);
      ctx.fillStyle = agua;
      ctx.fillRect(-64, -64, ANCHO * E + 128, ALTO * E + 128);
      ctx.restore();
    }
    const olas = patron(comunes.waves);
    if (olas && activa('aguaSuperficial')) {
      ctx.save();
      ctx.globalAlpha = 0.3 * detalle * sobrePintado;
      ctx.translate(Math.round((scroll + t * 0.35) * E) % 64, Math.round((scroll * 0.7 - t * 0.2) * E) % 64);
      ctx.fillStyle = olas;
      ctx.fillRect(-64, -64, ANCHO * E + 128, ALTO * E + 128);
      ctx.restore();
    }
    if (def.capitulo === 2 && activa('aguaSuperficial')) {
      const rio = patron(comunes.river);
      if (rio) {
        ctx.save();
        ctx.globalAlpha = (aguaSelvaSuave ? 0.12 : 0.24) * detalle;
        ctx.translate(Math.round((scroll * 0.42 + t * 0.28) * E) % 64, Math.round(scroll * 0.18 * E) % 64);
        ctx.fillStyle = rio;
        ctx.fillRect(-64, -64, ANCHO * E + 128, ALTO * E + 128);
        ctx.restore();
      }
      const cascada = patron(comunes.waterfalls);
      if (cascada && def.decoraciones.includes('cascada')) {
        ctx.save();
        ctx.globalAlpha = 0.3 * detalle;
        ctx.translate(0, Math.round((scroll * 0.9 + t * 0.9) * E) % 64);
        ctx.fillStyle = cascada;
        ctx.fillRect(Math.round(ANCHO * E * 0.18), -64, Math.round(ANCHO * E * 0.14), ALTO * E + 128);
        ctx.fillRect(Math.round(ANCHO * E * 0.66), -64, Math.round(ANCHO * E * 0.1), ALTO * E + 128);
        ctx.restore();
      }
    }
    if (def.capitulo === 3) {
      // Capas del pedido de la etapa 11: arena, dunas, rocas, caminos y agua. Se aplican con baja opacidad sobre la lámina para no tapar proyectiles.
      const capasTextura = [
        ['arena', 'desierto_sand', 0.16, 0.26, 0.06],
        ['dunas', 'desierto_dunes', 0.12, 0.38, -0.1],
        ['rocas', 'desierto_rocks', 0.1, 0.46, 0.12],
        ['caminos', 'desierto_roads', 0.14, 0.6, 0],
        ['agua', 'desierto_oasis', 0.18, 0.7, 0.18],
      ];
      for (const [nombre, clave, alfa, factor, deriva] of capasTextura) {
        if (!activa(nombre)) continue;
        const patronTextura = patron(comunes[clave]);
        if (!patronTextura) continue;
        ctx.save();
        ctx.globalAlpha = alfa * detalle;
        ctx.translate(Math.round((scroll * factor + t * deriva) * E) % 64, Math.round(scroll * factor * 0.3 * E) % 64);
        ctx.fillStyle = patronTextura;
        ctx.fillRect(-64, -64, ANCHO * E + 128, ALTO * E + 128);
        ctx.restore();
      }
    }
    if (def.capitulo === 4) {
      // Atenúa las crestas claras que ya vienen pintadas en las láminas nocturnas.
      ctx.fillStyle = 'rgba(6, 15, 33, 0.16)';
      ctx.fillRect(0, 0, ANCHO * E, ALTO * E);
      // Agua nocturna: dos capas de oleaje y reflejos fríos. Todo con baja opacidad para no tapar proyectiles.
      const capasTextura = [
        ['fondoMarino', 'noche_water', 0.2, 0.26, 0.05],
        ['aguaSuperficial', 'noche_waves', 0.22, 0.5, -0.08],
        ['criticos', 'noche_reflections', 0.12, 0.68, 0.12],
      ];
      for (const [nombre, clave, alfa, factor, deriva] of capasTextura) {
        if (!activa(nombre)) continue;
        const patronTextura = patron(comunes[clave]);
        if (!patronTextura) continue;
        ctx.save();
        ctx.globalAlpha = alfa * detalle;
        ctx.translate(Math.round((scroll * factor + t * deriva) * E) % 64, Math.round(scroll * factor * 0.3 * E) % 64);
        ctx.fillStyle = patronTextura;
        ctx.fillRect(-64, -64, ANCHO * E + 128, ALTO * E + 128);
        ctx.restore();
      }
      const espuma = patron(comunes.noche_foam);
      if (espuma && activa('aguaSuperficial')) {
        ctx.save();
        ctx.globalAlpha = 0.09 * detalle;
        ctx.translate(0, Math.round((scroll * 0.9 + t * 0.3) * E) % 64);
        ctx.fillStyle = espuma;
        ctx.fillRect(Math.round(ANCHO * E * 0.22), -64, Math.round(ANCHO * E * 0.08), ALTO * E + 128);
        ctx.fillRect(Math.round(ANCHO * E * 0.74), -64, Math.round(ANCHO * E * 0.06), ALTO * E + 128);
        ctx.restore();
      }
    }
    if (activa('nubes') && !reducidos) {
      ctx.fillStyle = def.paleta.luz;
      for (let i = 0; i < Math.round(8 * detalle); i++) {
        const x = Math.floor(hash(def.semilla, i, 1) * ANCHO * E);
        const y = Math.floor((hash(def.semilla, i, 2) * (ALTO + 240) * E + scroll * 0.82 + t * 0.06) % ((ALTO + 240) * E)) - 120 * E;
        ctx.globalAlpha = 0.08 + hash(def.semilla, i, 3) * 0.08;
        ctx.fillRect(x, y, (14 + Math.floor(hash(i, def.semilla, 4) * 18)) * E, Math.max(E, E >> 1));
      }
      ctx.globalAlpha = 1;
    }
    logico();
  };
  const forma = (tipo, x, y, def) => {
    const p = def.paleta;
    switch (tipo) {
      case 'palmera':
        ctx.fillStyle = p.sombra; ctx.fillRect(x + 3, y + 1, 3, 2); ctx.fillStyle = '#6b4b2a'; ctx.fillRect(x, y - 5, 2, 7);
        ctx.fillStyle = p.vegetacion; ctx.fillRect(x - 3, y - 7, 8, 2); ctx.fillRect(x - 2, y - 9, 3, 2); ctx.fillRect(x + 3, y - 9, 3, 2); break;
      case 'roca': case 'coral': case 'resto':
        ctx.fillStyle = p.sombra; ctx.fillRect(x + 1, y + 1, 5, 2); ctx.fillStyle = tipo === 'coral' ? '#d07f93' : '#7b8b90';
        ctx.fillRect(x, y - 2, 5, 4); ctx.fillRect(x + 1, y - 3, 3, 1); break;
      case 'boya':
        ctx.fillStyle = p.sombra; ctx.fillRect(x, y + 2, 5, 1); ctx.fillStyle = '#f2b43c'; ctx.fillRect(x + 1, y - 2, 3, 4); break;
      case 'estela': case 'arena':
        ctx.fillStyle = p.espuma; ctx.globalAlpha = 0.55; ctx.fillRect(x, y, 8, 1); ctx.fillRect(x + 2, y + 2, 5, 1); ctx.globalAlpha = 1; break;
      case 'muelle': case 'puente':
        ctx.fillStyle = '#5a432c'; ctx.fillRect(x - 4, y - 1, 14, 3); ctx.fillStyle = '#382a1c'; ctx.fillRect(x - 3, y + 2, 2, 3); ctx.fillRect(x + 7, y + 2, 2, 3); break;
      case 'grua': case 'plataforma':
        ctx.fillStyle = '#3d4b57'; ctx.fillRect(x, y - 8, 2, 10); ctx.fillRect(x - 5, y - 8, 11, 2); ctx.fillRect(x + 4, y - 6, 5, 1); break;
      case 'deposito': case 'bunker': case 'pista':
        ctx.fillStyle = '#66717a'; ctx.fillRect(x - 4, y - 4, 12, 6); ctx.fillStyle = p.sombra; ctx.fillRect(x - 4, y + 2, 12, 1); break;
      case 'contenedor':
        ctx.fillStyle = '#b4553d'; ctx.fillRect(x - 3, y - 3, 9, 4); ctx.fillStyle = '#dfa15d'; ctx.fillRect(x - 1, y - 3, 2, 4); break;
      case 'faro': case 'luz':
        ctx.fillStyle = '#e9e4d2'; ctx.fillRect(x, y - 6, 3, 8); ctx.fillStyle = '#ffd35a'; ctx.fillRect(x - 1, y - 8, 5, 2); break;
      case 'muro':
        ctx.fillStyle = '#545c63'; ctx.fillRect(x - 5, y - 2, 14, 3); ctx.fillStyle = p.sombra; ctx.fillRect(x - 5, y + 1, 14, 1); break;
      case 'arbol':
        ctx.fillStyle = p.sombra; ctx.fillRect(x + 2, y, 3, 3); ctx.fillStyle = '#5b432c'; ctx.fillRect(x + 3, y - 4, 2, 5);
        ctx.fillStyle = p.vegetacion; ctx.fillRect(x - 2, y - 8, 10, 5); ctx.fillRect(x, y - 10, 6, 3); break;
      case 'vegetacion':
        ctx.fillStyle = p.vegetacion; ctx.fillRect(x - 3, y - 2, 3, 3); ctx.fillRect(x + 1, y - 4, 3, 5); ctx.fillRect(x + 4, y - 1, 2, 2); break;
      case 'camino':
        ctx.fillStyle = p.arena; ctx.globalAlpha = 0.6; ctx.fillRect(x - 4, y - 2, 12, 5); ctx.globalAlpha = 1; break;
      case 'ruina':
        ctx.fillStyle = '#8d9477'; ctx.fillRect(x - 3, y - 4, 8, 5); ctx.fillStyle = p.sombra; ctx.fillRect(x - 1, y - 6, 4, 2); break;
      case 'edificio':
        ctx.fillStyle = '#5c6758'; ctx.fillRect(x - 5, y - 6, 12, 8); ctx.fillStyle = '#8fa07c'; ctx.fillRect(x - 5, y - 6, 12, 2); ctx.fillStyle = p.luz; ctx.fillRect(x + 1, y - 3, 2, 1); break;
      case 'manglar':
        ctx.fillStyle = '#59452c'; ctx.fillRect(x, y - 5, 2, 7); ctx.fillRect(x - 3, y, 8, 1); ctx.fillRect(x - 2, y + 2, 6, 1);
        ctx.fillStyle = p.vegetacion; ctx.fillRect(x - 3, y - 7, 9, 3); break;
      case 'cascada':
        ctx.fillStyle = p.espuma; ctx.globalAlpha = 0.7; ctx.fillRect(x, y - 5, 3, 10); ctx.fillRect(x + 3, y - 3, 2, 7); ctx.globalAlpha = 1; break;
      case 'duna':
        ctx.fillStyle = p.sombra; ctx.globalAlpha = 0.5; ctx.fillRect(x - 5, y + 3, 14, 2);
        ctx.fillStyle = p.arena; ctx.fillRect(x - 4, y, 11, 4); ctx.fillRect(x - 1, y - 3, 7, 3); ctx.globalAlpha = 1; break;
      case 'puesto':
        ctx.fillStyle = '#8a6a44'; ctx.fillRect(x - 4, y - 4, 11, 7); ctx.fillStyle = p.sombra; ctx.fillRect(x - 4, y + 3, 11, 1);
        ctx.fillStyle = p.luz; ctx.fillRect(x, y - 2, 2, 1); break;
      case 'oasis': case 'pozo':
        ctx.fillStyle = p.sombra; ctx.fillRect(x - 4, y, 12, 5); ctx.fillStyle = p.superficial; ctx.fillRect(x - 3, y - 1, 10, 4);
        ctx.fillStyle = p.espuma; ctx.fillRect(x - 1, y, 4, 1); break;
      case 'acantilado': case 'meseta':
        ctx.fillStyle = p.sombra; ctx.fillRect(x - 6, y, 16, 4); ctx.fillStyle = '#a8532a'; ctx.fillRect(x - 5, y - 5, 12, 6);
        ctx.fillStyle = p.arena; ctx.fillRect(x - 5, y - 6, 12, 2); break;
      case 'instalacion': case 'hangar':
        ctx.fillStyle = '#6b6a60'; ctx.fillRect(x - 6, y - 6, 14, 9); ctx.fillStyle = '#9a9884'; ctx.fillRect(x - 6, y - 7, 14, 2);
        ctx.fillStyle = p.sombra; ctx.fillRect(x - 2, y + 3, 6, 1); break;
      case 'torre': case 'radar':
        ctx.fillStyle = '#5c6058'; ctx.fillRect(x - 1, y - 8, 3, 10); ctx.fillRect(x - 5, y - 10, 10, 2);
        ctx.fillStyle = p.luz; ctx.fillRect(x - 1, y - 11, 2, 2); break;
      case 'polvo':
        ctx.fillStyle = p.arena; ctx.globalAlpha = 0.45; ctx.fillRect(x, y, 5, 2); ctx.fillRect(x + 5, y + 2, 3, 1); ctx.globalAlpha = 1; break;
      case 'reflector':
        ctx.fillStyle = '#3b4352'; ctx.fillRect(x - 2, y - 2, 5, 5);
        ctx.fillStyle = p.luz; ctx.fillRect(x - 1, y - 3, 3, 2); break;
      case 'antena':
        ctx.fillStyle = '#485162'; ctx.fillRect(x, y - 10, 2, 12); ctx.fillRect(x - 3, y - 6, 8, 1);
        ctx.fillStyle = '#ff5a58'; ctx.fillRect(x - 1, y - 12, 3, 2); break;
      default:
        ctx.fillStyle = p.espuma; ctx.fillRect(x, y, 3, 1);
    }
  };
  function detalleJungla(tipo, x, y, def) {
    // Piezas cenitales a escala lógica, alineadas con las máscaras del terreno.
    if (def.nivel === 6 && tipo === 'manglar') {
      ctx.fillStyle = '#263d2c';
      ctx.fillRect(x - 4, y + 2, 10, 2);
      ctx.fillRect(x - 2, y + 3, 2, 3);
      ctx.fillRect(x + 3, y + 3, 2, 3);
      ctx.fillStyle = '#204e39';
      ctx.fillRect(x - 6, y - 4, 13, 6);
      ctx.fillRect(x - 4, y - 7, 9, 10);
      ctx.fillStyle = '#367a51';
      ctx.fillRect(x - 4, y - 5, 7, 4);
      ctx.fillRect(x - 5, y - 2, 4, 2);
      return true;
    }
    if (def.nivel !== 10) return false;
    if (tipo === 'pista') {
      ctx.fillStyle = '#252e32';
      ctx.fillRect(x - 5, y - 9, 10, 18);
      ctx.fillStyle = '#71847d';
      ctx.fillRect(x - 5, y - 9, 1, 18);
      ctx.fillRect(x + 4, y - 9, 1, 18);
      ctx.fillStyle = '#b6ba9d';
      for (let dy = -6; dy <= 6; dy += 6) ctx.fillRect(x, y + dy, 1, 3);
      return true;
    }
    if (tipo === 'hangar') {
      ctx.fillStyle = '#283234';
      ctx.fillRect(x - 6, y - 4, 14, 12);
      ctx.fillStyle = '#617477';
      ctx.fillRect(x - 7, y - 7, 14, 10);
      ctx.fillStyle = '#829290';
      ctx.fillRect(x - 7, y - 7, 14, 2);
      ctx.fillStyle = '#38484d';
      ctx.fillRect(x - 5, y + 3, 10, 3);
      return true;
    }
    return false;
  }

  // Cada atlas contiene cuatro celdas de 64 px en orden de lectura.
  const ornamentosPorCapitulo = [
    { roca: 0, palmera: 1, muelle: 2, deposito: 3 },
    { arbol: 0, vegetacion: 0, manglar: 1, cascada: 2, ruina: 3 },
    { palmera: 0, puente: 1, deposito: 2, radar: 3 },
    { faro: 0, hangar: 1, radar: 2, plataforma: 3 },
  ];

  const decoraciones = (mapa, arriba, t) => {
    const def = escenarioDe(mapa.n);
    if (!def || !activa('decoraciones')) return false;
    logico();
    const tipos = TIPOS_DE[mapa.n];
    const ornamentos = comunes['ornamentos_' + def.capitulo];
    const recortes = ornamentosPorCapitulo[def.capitulo - 1];
    const f0 = Math.max(0, Math.floor(arriba / CELDA)), f1 = Math.min(mapa.filas, Math.ceil((arriba + ALTO) / CELDA));
    const decoracionAlineada = def.nivel === 6 || def.nivel === 10;
    const max = def.rendimiento.maxDecoraciones * detalle;
    let puestos = 0;
    for (let f = f0; f < f1 && puestos < max; f++) {
      for (let col = 0; col < mapa.columnas && puestos < max; col += 2) {
        const h = hash(def.semilla, f, col);
        if (h > 0.085 * detalle) continue;
        const clase = mapa.celdas[f * mapa.columnas + col], opciones = tipos[clase];
        if (!opciones?.length) continue;
        const tipo = opciones[Math.floor(hash(col, f, def.semilla) * opciones.length) % opciones.length];
        const x = decoracionAlineada ? (col + 0.5) * CELDA : Math.min(ANCHO - 4, col * CELDA + 6 + Math.floor(hash(f, col, 5) * 10));
        const y = decoracionAlineada ? (f + 0.5) * CELDA - arriba : Math.min(ALTO - 4, f * CELDA - arriba + 8);
        const mapaImagen = def.capitulo === 4 ? IMAGEN_NOCHE : def.capitulo === 3 ? IMAGEN_DESIERTO : IMAGEN_DE;
        const clave = mapaImagen[tipo] ?? (def.capitulo === 4 ? 'noche_decorations' : def.capitulo === 3 ? 'desierto_decorations' : 'decorations');
        // Las láminas `decorations.png` juntan varios objetos sueltos (boya, viga, poste…): dibujadas enteras aparecían como grandes
        // estructuras grises en el mar. Para esos tipos se usa la forma procedural, del tamaño de la celda.
        const img = clave.endsWith('decorations') ? null : comunes[clave];
        ctx.globalAlpha = 0.82;
        const recorte = recortes[tipo];
        if (ornamentos && recorte !== undefined) {
          ctx.drawImage(ornamentos, (recorte % 2) * 64, Math.floor(recorte / 2) * 64, 64, 64, x - 16, y - 16, 32, 32);
        } else if (!detalleJungla(tipo, x, y, def)) {
          if (img && tipo !== 'nube') ctx.drawImage(img, x - img.width / (E * 2), y - img.height / (E * 2), img.width / E, img.height / E);
          else forma(tipo, x, y, def);
        }
        ctx.globalAlpha = 1;
        puestos++;
      }
    }
    // Objetos del atlas del complemento: posiciones generadas con semilla visual y validadas contra la máscara,
    // guardadas en el manifiesto. Son decorativos: no entran en `j.enemigos`, `j.superficie` ni en colisiones.
    if (def.capitulo === 3 && atlas?.img && marcosAtlas.size && activa('decoraciones')) {
      const colocados = atlas.manifest.distribucion?.[mapa.n] ?? [];
      ctx.globalAlpha = mapa.n === 14 ? 0.72 : 0.86;
      for (const p of colocados) {
        const f = marcosAtlas.get(p.id);
        if (!f) continue;
        const y = p.y - arriba;
        if (y < -140 || y > ALTO + 140) continue;
        const esc = p.escala / E;
        ctx.drawImage(atlas.img, f.x, f.y, f.w, f.h,
          Math.round(p.x - f.ancla[0] * esc), Math.round(y - f.ancla[1] * esc),
          Math.max(1, Math.round(f.w * esc)), Math.max(1, Math.round(f.h * esc)));
      }
      ctx.globalAlpha = 1;
    }
    return true;
  };
  /** Fuentes de luz del capítulo 4: posiciones y estados derivados de la semilla, sin tocar `j.rng`. */
  const fuentesDeLuz = (def, j, arriba, cl) => {
    const salida = [];
    const altoMundo = (j.mapa?.filas ?? 1000) * CELDA;
    for (const plantilla of def.clima.fuentes) {
      for (let i = 0; i < plantilla.cantidad && salida.length < def.rendimiento.maxLuces; i++) {
        const yMundo = hash(def.semilla, i + 3, plantilla.tipo.length) * altoMundo;
        const y = yMundo - arriba;
        if (y < -80 || y > ALTO + 80) continue;
        salida.push({
          tipo: plantilla.tipo, x: (0.07 + hash(def.semilla, i, 47) * 0.86) * ANCHO, y,
          radio: plantilla.radio, color: plantilla.color, intensidad: plantilla.intensidad,
          opacidad: 0.85, animacion: plantilla.animacion, direccion: -1,
          capa: 'iluminacion', mezcla: 'lighter', estado: 'activa', semilla: hash(def.semilla, i, 48) * 100 | 0,
        });
      }
    }
    if (cl.rayo && activa('iluminacion')) salida.push({
      tipo: 'rayo', x: hash(def.semilla, Math.floor(j.t / 300), 81) * ANCHO, y: ALTO * 0.35,
      radio: 120, color: def.paleta.luz, intensidad: cl.destello * 4, opacidad: 1, animacion: 'destello',
      direccion: -1, capa: 'iluminacion', mezcla: 'lighter', estado: 'activa', semilla: 0,
    });
    for (const ex of (j.explosiones ?? []).slice(0, 3)) salida.push({
      tipo: 'explosion', x: ex.x, y: ex.y, radio: 26, color: '#ffb46a', intensidad: 0.4,
      opacidad: Math.max(0, 1 - (ex.t ?? 0) / 40), animacion: 'fijo', direccion: 0,
      capa: 'iluminacion', mezcla: 'lighter', estado: 'activa', semilla: 0,
    });
    return salida.slice(0, def.rendimiento.maxLuces);
  };

  /**
   * Capas atmosféricas nocturnas, dibujadas antes de los proyectiles para que estos sigan siendo visibles.
   * Lluvia, rayos, reflectores e iluminación son decorativos: no cambian colisiones, precisión ni dificultad.
   */
  const clima = (j, arriba) => {
    const def = escenarioDe(j.nivel);
    if (!def || def.capitulo !== 4) return false;
    pixeles();
    const cl = estadoClima(def, j.scroll ?? 0, j.t, reducidos, perfil);
    const altoMundo = (j.mapa?.filas ?? 1000) * CELDA;

    if (activa('iluminacion') && perfil !== 'bajo') {
      ctx.save();
      ctx.globalCompositeOperation = 'lighter';
      for (const f of fuentesDeLuz(def, j, arriba, cl)) {
        let alpha = f.intensidad * f.opacidad * detalle;
        if (f.animacion === 'pulso') alpha *= 0.72 + 0.28 * Math.sin(j.t * 0.05 + f.semilla);
        if (f.animacion === 'parpadeo') alpha *= Math.sin(j.t * 0.14 + f.semilla) > 0 ? 1 : 0.25;
        if (f.animacion === 'destello') alpha *= cl.destello * 4;
        if (alpha <= 0.01) continue;
        ctx.globalAlpha = Math.min(0.5, alpha);
        const img = texturaLuz(f.color);
        const tam = f.radio * 2 * E;
        ctx.drawImage(img, Math.round(f.x * E - tam / 2), Math.round(f.y * E - tam / 2), Math.round(tam), Math.round(tam));
      }
      ctx.restore();
    }

    if (activa('reflectores') && perfil !== 'bajo') {
      for (let i = 0; i < def.clima.reflectores; i++) {
        const yMundo = hash(def.semilla, i, 52) * altoMundo, y = yMundo - arriba;
        if (y < -48 || y > ALTO + 48) continue;
        const x = (0.12 + hash(def.semilla, i, 51) * 0.76) * ANCHO;
        const angulo = hash(def.semilla, i, 53) * Math.PI * 2 + j.t * 0.006 * (i % 2 ? 1 : -1) + Math.sin(j.t * 0.02 + i) * 0.5;
        ctx.save();
        ctx.globalCompositeOperation = 'lighter';
        ctx.globalAlpha = Math.min(0.3, (0.07 + 0.05 * Math.sin(j.t * 0.03 + i)) * detalle * (reducidos ? 0.5 : 1) * (perfil === 'ultra' ? 1.4 : 1));
        ctx.translate(Math.round(x * E), Math.round(y * E));
        ctx.rotate(angulo);
        const ancho = 54 * E, largo = 150 * E;
        ctx.drawImage(texturaLuz('#bfe4ff', true), 0, Math.round(-ancho / 2), Math.round(largo), Math.round(ancho));
        ctx.restore();
      }
    }

    const gotas = Math.min(cl.gotas, def.rendimiento.maxGotas);
    if (gotas > 0 && activa('lluvia')) {
      ctx.save();
      ctx.strokeStyle = def.paleta.espuma;
      ctx.lineWidth = Math.max(1, E >> 1);
      for (let capa = 0; capa < 2; capa++) {
        const n = Math.round(gotas * (capa ? 0.45 : 0.55));
        const vel = (6 + capa * 4) * (1 + cl.lluvia * 0.8);
        ctx.globalAlpha = (capa ? 0.12 : 0.2) * (reducidos ? 0.6 : 1);
        ctx.beginPath();
        for (let i = 0; i < n; i++) {
          const x = (hash(def.semilla, i, 61 + capa) * (ANCHO + 80) + cl.viento * vel * (j.t % 40)) % (ANCHO + 80) - 40;
          const y = (hash(def.semilla, i, 62 + capa) * (ALTO + 80) + j.t * vel + (j.scroll ?? 0) * 0.4) % (ALTO + 80) - 40;
          ctx.moveTo(Math.round(x * E), Math.round(y * E));
          ctx.lineTo(Math.round((x + cl.viento * 3) * E), Math.round((y + 6 + capa * 3) * E));
        }
        ctx.stroke();
      }
      ctx.restore();
    }

    if (cl.rayo && activa('particulas')) {
      ctx.save();
      ctx.globalCompositeOperation = 'lighter';
      ctx.strokeStyle = def.paleta.luz;
      ctx.globalAlpha = reducidos ? 0.2 : 0.62;
      ctx.lineWidth = Math.max(1, E);
      ctx.beginPath();
      const x0 = hash(def.semilla, Math.floor(j.t / 300), 81) * ANCHO;
      const ramas = reducidos ? 1 : (def.clima.rayos.ramificaciones ?? 3);
      let x = x0, y = 0;
      ctx.moveTo(Math.round(x * E), -4);
      for (let i = 0; i < 6; i++) {
        x += (hash(def.semilla, i, 82) - 0.5) * 26;
        y += ALTO / 6;
        ctx.lineTo(Math.round(x * E), Math.round(y * E));
        if (i > 0 && i < ramas) {
          ctx.moveTo(Math.round(x * E), Math.round(y * E));
          ctx.lineTo(Math.round((x + (hash(def.semilla, i, 83) - 0.5) * 34) * E), Math.round((y + 18) * E));
          ctx.moveTo(Math.round(x * E), Math.round(y * E));
        }
      }
      ctx.stroke();
      const reflejo = (def.clima.rayos.reflejo ?? 0.3) * cl.destello;
      if (reflejo > 0.01) {
        ctx.globalAlpha = Math.min(0.4, reflejo * 2);
        ctx.fillStyle = def.paleta.luz;
        ctx.fillRect(Math.round((x0 - 6) * E), 0, Math.round(12 * E), ALTO * E);
      }
      ctx.restore();
    }

    if (cl.destello > 0 && activa('iluminacion')) {
      ctx.save();
      ctx.globalAlpha = cl.destello * (reducidos ? 0.2 : 1);
      ctx.fillStyle = def.paleta.luz;
      ctx.fillRect(0, 0, ANCHO * E, ALTO * E);
      ctx.restore();
    }
    logico();
    return true;
  };

  const cielo = (j, arriba) => {
    const def = escenarioDe(j.nivel);
    if (!def) return false;
    if (def.capitulo === 4) {
      if (!activa('nubes')) return false;
      pixeles();
      const nube = comunes.noche_clouds;
      const cantidad = reducidos ? 2 : Math.round((perfil === 'bajo' ? 2 : perfil === 'medio' ? 3 : 5) * detalle);
      for (let i = 0; i < cantidad; i++) {
        const x = hash(def.semilla, i, 11) * (ANCHO - 50) * E;
        const y = ((hash(def.semilla, i, 12) * (ALTO + 160) * E + arriba * 0.72 + j.t * 0.045) % ((ALTO + 160) * E)) - 80 * E;
        ctx.globalAlpha = reducidos ? 0.12 : 0.26;
        if (nube) ctx.drawImage(nube, Math.round(x), Math.round(y));
        else { ctx.fillStyle = '#141a30'; ctx.fillRect(Math.round(x), Math.round(y + 6 * E), 44 * E, 10 * E); }
      }
      ctx.globalAlpha = 1;
      logico();
      return true;
    }
    if (def.capitulo === 3) {
      if (!activa('polvo') && !activa('particulas')) return false;
      pixeles();
      const tor = estadoTormenta(def, j.scroll ?? arriba, j.t, reducidos);
      if (tor.activo && activa('polvo')) {
        ctx.save();
        ctx.globalAlpha = tor.opacidad * 0.38;
        ctx.fillStyle = def.paleta.arena;
        ctx.fillRect(0, 0, ANCHO * E, ALTO * E);
        const img = comunes.desierto_storm;
        const polvo = patron(img);
        if (polvo) {
          ctx.globalAlpha = tor.opacidad * 0.48;
          const dx = Math.round(((j.scroll ?? arriba) * 1.4 + j.t * 2.2) * E) % img.width;
          ctx.translate(dx, 0);
          ctx.fillStyle = polvo;
          ctx.fillRect(-dx, 0, ANCHO * E, ALTO * E);
        }
        ctx.restore();
      }
      // El polvo y las ráfagas son puramente visuales: se derivan de la semilla del escenario, nunca del generador aleatorio de la partida.
      const cantidad = Math.round((tor.activo ? tor.particulas : 12 * detalle) * (activa('particulas') ? 1 : 0.5));
      ctx.fillStyle = tor.activo ? def.paleta.sombra : def.paleta.arena;
      for (let i = 0; i < Math.min(cantidad, 120); i++) {
        const vel = tor.activo ? 1.4 + tor.intensidad * 2.6 : 0.35;
        const x = (hash(def.semilla, i, 71) * (ANCHO + 160) * E - ((j.t * vel + (j.scroll ?? arriba) * 0.2) * E) % ((ANCHO + 160) * E) + (ANCHO + 160) * E) % ((ANCHO + 160) * E) - 80 * E;
        const y = (hash(def.semilla, i, 72) * (ALTO + 80) * E + ((j.scroll ?? arriba) * 0.18 + j.t * 0.12) * E) % ((ALTO + 80) * E) - 40 * E;
        ctx.globalAlpha = (tor.activo ? (0.12 + tor.intensidad * 0.28) * (tor.polvo / 0.28) : 0.1) * (reducidos ? 0.5 : 1);
        ctx.fillRect(Math.round(x), Math.round(y), Math.round((tor.activo ? 5 + tor.intensidad * 12 : 3) * E), Math.max(E, Math.round(E * 0.5)));
      }
      if (!reducidos && activa('dunas')) { // espejismo térmico suave, por encima del terreno pero debajo de los proyectiles
        ctx.globalAlpha = 0.05;
        ctx.fillStyle = def.paleta.luz;
        for (let i = 0; i < 5; i++) {
          const y = (hash(def.semilla, i, 73) * ALTO * E + (j.t * 0.3) * E) % (ALTO * E);
          ctx.fillRect(0, Math.round(y), ANCHO * E, Math.max(E, 2 * E));
        }
      }
      ctx.globalAlpha = 1;
      logico();
      return true;
    }
    if (!activa('nubes')) return false;
    pixeles();
    if (def.capitulo === 2) {
      const viento = Math.sin(j.t * 0.02) * 6;
      ctx.fillStyle = def.paleta.luz;
      for (let i = 0; i < 4; i++) {
        const y = ((hash(def.semilla, i, 31) * (ALTO + 120) * E + arriba * 0.62 + j.t * 0.03) % ((ALTO + 120) * E)) - 60 * E;
        ctx.globalAlpha = reducidos ? 0.06 : 0.12;
        ctx.fillRect(0, Math.round(y), ANCHO * E, Math.max(E, 3 * E));
      }
      ctx.fillStyle = def.paleta.vegetacion;
      for (let i = 0; i < Math.round(10 * detalle); i++) {
        const x = ((hash(def.semilla, i, 41) * ANCHO * E + viento * E + j.t * 0.12 * E) % (ANCHO * E + 20 * E)) - 10 * E;
        const y = ((hash(def.semilla, i, 42) * (ALTO + 80) * E + arriba * 0.7 + j.t * 0.09) % ((ALTO + 80) * E)) - 40 * E;
        ctx.globalAlpha = reducidos ? 0.18 : 0.36;
        ctx.fillRect(Math.round(x), Math.round(y), 2 * E, E);
      }
      ctx.globalAlpha = 1;
      logico();
      return true;
    }
    const nube = comunes.clouds;
    for (let i = 0; i < 3; i++) {
      const x = hash(def.semilla, i, 11) * (ANCHO - 50) * E;
      const y = ((hash(def.semilla, i, 12) * (ALTO + 160) * E + arriba * 0.72 + j.t * 0.045) % ((ALTO + 160) * E)) - 80 * E;
      ctx.globalAlpha = reducidos ? 0.18 : 0.4;
      if (nube) ctx.drawImage(nube, Math.round(x), Math.round(y));
      else { ctx.fillStyle = '#ffffff'; ctx.fillRect(Math.round(x), Math.round(y + 6 * E), 44 * E, 10 * E); ctx.fillRect(Math.round(x + 8 * E), Math.round(y), 24 * E, 10 * E); }
    }
    if (def.decoraciones.includes('gaviota')) {
      ctx.fillStyle = 'rgba(255,255,255,0.75)';
      for (let i = 0; i < 4; i++) {
        const x = hash(def.semilla, i, 21) * ANCHO * E;
        const y = ((hash(def.semilla, i, 22) * (ALTO + 100) * E + arriba * 0.78 + j.t * 0.08) % ((ALTO + 100) * E)) - 50 * E;
        const ala = Math.sin(j.t * 0.08 + i) > 0 ? 1 : -1;
        ctx.fillRect(Math.round(x), Math.round(y), 3 * E, E); ctx.fillRect(Math.round(x + 3 * E), Math.round(y + ala * 2 * E), 3 * E, E);
      }
    }
    ctx.globalAlpha = 1;
    logico();
    return true;
  };
  const sombras = (j, arriba) => {
    const def = escenarioDe(j.nivel);
    if (!def || !activa('sombras')) return false;
    pixeles();
    ctx.fillStyle = def.paleta.sombra;
    for (let i = 0; i < 3; i++) {
      const x = hash(def.semilla, i, 11) * (ANCHO - 50) * E + 18 * E;
      const y = ((hash(def.semilla, i, 12) * (ALTO + 160) * E + arriba * 0.72 + j.t * 0.045) % ((ALTO + 160) * E)) - 70 * E;
      ctx.globalAlpha = 0.16;
      ctx.fillRect(Math.round(x), Math.round(y), 38 * E, 9 * E);
    }
    ctx.globalAlpha = 1;
    logico();
    return true;
  };
  const transicion = j => {
    const def = escenarioDe(j.nivel);
    if (!def || j.fase !== 'completo') return false;
    const k = Math.max(0, Math.min(1, 1 - (j.cartelT ?? 0) / 160));
    logico();
    const g = ctx.createLinearGradient(0, ALTO - 48, 0, ALTO);
    g.addColorStop(0, 'rgba(255,255,255,0)');
    g.addColorStop(1, def.paleta.luz);
    ctx.globalAlpha = 0.14 * (1 - k);
    ctx.fillStyle = g;
    ctx.fillRect(0, ALTO - 48, ANCHO, 48);
    ctx.globalAlpha = 1;
    return true;
  };
  const fondo = (mapa, arriba, t) => {
    const def = escenarioDe(mapa.n);
    if (!def) return false;
    dibujarFondo(def, mapa, arriba, t);
    return true;
  };
  return {
    fondo, decoraciones, cielo, sombras, transicion, clima,
    definicion: escenarioDe, mascara: mascaraDe, puntoValido,
    tormenta: (n, scroll = 0, t = 0) => estadoTormenta(escenarioDe(n), scroll, t, reducidos),
    climaDe: (n, scroll = 0, t = 0) => estadoClima(escenarioDe(n), scroll, t, reducidos, perfil),
    fuentesDeLuz, estadoTormenta, estadoClima,
  };
}
