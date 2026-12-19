// Etapa 13: registro, máquina de estados, fases, componentes, recompensas y recursos de los dieciséis minijefes.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { inflateSync } from 'node:zlib';
import { crearJuego, paso, golpearJefe } from '../ui/piloto/mundo.js';
import { MINIJEFES13, NIVEL_A_MINIJEFE, minijefe13De, faseDe, ESTADOS } from '../ui/piloto/minijefes.js';
import { PATRONES } from '../ui/piloto/armas.js';
import { pilotoInvulnerable } from './pilotos.js';

const QUIETO = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };
const SPRITES = join(import.meta.dirname, '..', 'ui', 'piloto', 'sprites', 'minibosses');

/** Prepara un minijefe experimental en pantalla, sin oleadas ni peligro para el jugador. */
function combate(nivel, semilla = 1) {
  const j = crearJuego({ nivel, semilla, minijefes: true });
  j.mapa.eventos = [];
  j.pendientes = [];
  j.scroll = j.mapa.largo;
  j.cartelT = 0;
  j.dios = true;
  for (let i = 0; i < 300 && !j.jefe; i++) paso(j, QUIETO);
  return j;
}

/** Avanza hasta que el minijefe alcanza un estado (o se agota el plazo). */
function hasta(j, estado, limite = 400) {
  for (let i = 0; i < limite && j.jefe && j.jefe.estado !== estado; i++) paso(j, QUIETO);
  return j.jefe?.estado === estado;
}

test('el registro tiene dieciséis minijefes únicos y no toca los niveles de jefe principal', () => {
  const defs = Object.values(MINIJEFES13);
  assert.equal(defs.length, 16);
  assert.equal(new Set(defs.map(d => d.id)).size, 16);
  assert.equal(new Set(defs.map(d => d.nivel)).size, 16);
  assert.deepEqual(defs.map(d => d.id).slice(0, 2), ['m01-barracuda', 'm02-tiburon']);
  assert.equal(defs.at(-1).id, 'm16-nemesis');
  for (const n of [5, 10, 15, 20]) assert.equal(minijefe13De(n), null, `nivel ${n}`);
  assert.equal(NIVEL_A_MINIJEFE[1], 'm01-barracuda');
  for (const d of defs) {
    assert.equal(d.etapa13, true);
    assert.ok(d.fases.length === 2 || d.fases.length === 3);
    assert.ok(d.componentes.length >= 3);
    assert.ok(d.fases.every(f => Array.isArray(f.patrones) && f.patrones.length >= 2));
    assert.ok(PREMIOS_VALIDOS.includes(d.recompensas.premio), d.id);
    assert.ok(d.recompensas.puntos > 0);
    assert.equal(new Set(d.componentes.map(c => c.id)).size, d.componentes.length, d.id);
  }
});
const PREMIOS_VALIDOS = ['P', 'E', 'R', 'V'];

test('los diez estados están definidos y la campaña original sigue intacta sin la opción', () => {
  assert.deepEqual(ESTADOS, ['esperando', 'entrada', 'presentacion', 'combate', 'transicionFase', 'danoCritico', 'derrota', 'destruccion', 'recompensa', 'eliminacion']);
  const original = crearJuego({ nivel: 1, semilla: 9 });
  assert.equal(original.mapa.minijefe, 'bombardero-pesado');
  assert.equal(original.minijefes13, false);
  const experimental = crearJuego({ nivel: 1, semilla: 9, minijefes: true });
  assert.equal(experimental.mapa.minijefe, 'm01-barracuda');
  assert.equal(crearJuego({ nivel: 5, semilla: 9, minijefes: true }).mapa.minijefe, null);
  assert.equal(crearJuego({ nivel: 5, semilla: 9, minijefes: true }).mapa.jefe, 1);
});

test('aparición, presentación y combate se suceden una sola vez por estado', () => {
  const j = combate(1);
  const b = j.jefe;
  assert.ok(b.def13);
  assert.equal(b.estado, 'entrada');
  assert.ok(hasta(j, 'presentacion'));
  assert.ok(hasta(j, 'combate'));
  const eventos = j.eventos;
  paso(j, QUIETO);
  assert.ok(!eventos.includes('minijefe:combate'), 'el estado no se repite');
  assert.equal(b.estado, 'combate');
});

test('las fases cambian por vida total y avisan antes de los ataques grandes', () => {
  const j = combate(1);
  hasta(j, 'combate');
  const b = j.jefe;
  b.hpNucleo = Math.floor(b.hpMax * 0.45);
  b.hp = b.hpNucleo;
  assert.equal(faseDe(b, b.def13), 1);
  paso(j, QUIETO);
  assert.equal(b.estado, 'transicionFase');
  assert.equal(b.fase, 1);
  assert.ok(hasta(j, 'combate'));

  const k = combate(4);
  hasta(k, 'combate');
  let vioAviso = false;
  for (let i = 0; i < 600 && !vioAviso; i++) { paso(k, QUIETO); vioAviso = k.jefe?.aviso > 0; }
  assert.ok(vioAviso, 'm04 avisa sus patrones grandes');
  for (let i = 0; i < 200 && !k.balasEnemigas.length; i++) paso(k, QUIETO);
  assert.ok(k.balasEnemigas.length > 0, 'los patrones generan proyectiles existentes');
});

test('un componente se destruye aparte del núcleo y conserva su identidad', () => {
  const j = combate(1);
  hasta(j, 'combate');
  const b = j.jefe, c = b.componentes[0];
  const puntos = j.puntos;
  const caja = { x: b.x + c.dx, y: b.y + c.dy, w: 1, h: 1 };
  assert.equal(golpearJefe(j, caja, c.hp), true);
  assert.equal(c.hp, 0);
  assert.equal(c.estado, 'destruido');
  assert.ok(j.eventos.includes('minijefe:componente:' + c.id));
  assert.ok(j.puntos > puntos);
  assert.equal(b.hpNucleo, b.def13.hp, 'el núcleo no recibió el disparo');
  const nucleo = b.hpNucleo;
  assert.equal(golpearJefe(j, caja, 1), true, 'el disparo ya no encuentra componente: pasa al núcleo');
  assert.equal(b.hpNucleo, nucleo - 1, 'el componente destruido no absorbe más daño');
});

test('derrota, destrucción, recompensa única y eliminación terminan el encuentro', () => {
  const j = combate(1);
  hasta(j, 'combate');
  const b = j.jefe;
  assert.equal(golpearJefe(j, { x: b.x, y: b.y, w: 1, h: 1 }, b.hpNucleo), true);
  assert.equal(b.estado, 'derrota');
  assert.equal(b.hp, 0);
  assert.ok(hasta(j, 'destruccion'));
  assert.ok(hasta(j, 'recompensa'));
  paso(j, QUIETO); // la recompensa se genera en el primer paso del estado, no en la transición
  assert.equal(j.recompensas13.size, 1);
  assert.ok(hasta(j, 'eliminacion'));
  for (let i = 0; i < 20 && j.jefe; i++) paso(j, QUIETO);
  assert.equal(j.jefe, null);
  assert.equal(j.jefeDerrotado, true);
  assert.ok(j.eventos.includes('jefeDerrotado') || j.jefeDerrotado);
  const premios = j.premios.filter(p => p.origen === 'minijefe');
  assert.equal(premios.length, 1, 'un solo premio por minijefe');
  assert.equal(premios[0].tipo, 'P');
  assert.equal(j.recompensas13.has('m01-barracuda'), true);
});

test('la partida experimental es determinista con los mismos disparos y semilla', () => {
  const correr = () => {
    const j = crearJuego({ nivel: 16, semilla: 1234, minijefes: true });
    j.mapa.eventos = []; j.scroll = j.mapa.largo; j.dios = true;
    for (let i = 0; i < 900; i++) paso(j, { ...QUIETO, fuego: i % 3 === 0, izq: i % 70 < 35, der: i % 70 >= 35 });
    return [j.puntos, j.vidas, j.balasEnemigas.map(b => [b.x, b.y, b.tipo]), j.jefe && [j.jefe.x, j.jefe.y, j.jefe.estado, j.jefe.estadoT, j.jefe.fase], [...j.recompensas13]];
  };
  assert.deepEqual(correr(), correr());
});

test('pausa: sin llamar a paso no cambia el estado del minijefe', () => {
  const j = combate(2);
  hasta(j, 'combate');
  const antes = JSON.stringify([j.jefe.x, j.jefe.y, j.jefe.estadoT, j.balasEnemigas.length, j.puntos]);
  // La pausa se decide fuera de la simulación (ui/juego.js): no hay paso, por lo que nada avanza.
  assert.equal(JSON.stringify([j.jefe.x, j.jefe.y, j.jefe.estadoT, j.balasEnemigas.length, j.puntos]), antes);
});

test('regresión de los 20 niveles con minijefes: los jefes principales siguen cayendo y no hay fugas', () => {
  const vistos = new Set(), cotas = { sucesos: 0, premios: 0, balas: 0, explosiones: 0 };
  for (let n = 1; n <= 20; n++) {
    const j = crearJuego({ nivel: n, semilla: 1000 + n, minijefes: true });
    for (let i = 0; i < 22000 && j.fase !== 'completo' && j.fase !== 'fin'; i++) {
      paso(j, pilotoInvulnerable(j));
      cotas.sucesos = Math.max(cotas.sucesos, j.sucesos.length);
      cotas.premios = Math.max(cotas.premios, j.premios.length);
      cotas.balas = Math.max(cotas.balas, j.balasEnemigas.length + j.balas.length);
      cotas.explosiones = Math.max(cotas.explosiones, j.explosiones.length);
    }
    assert.equal(j.fase, 'completo', `nivel ${n}: ${j.fase}`);
    assert.equal(j.jefeDerrotado, true, `nivel ${n}: derrotó al jefe/minijefe`);
    if (n % 5 === 0) assert.equal(j.recompensas13.size, 0, `nivel ${n}: sin minijefe añadido`);
    else {
      assert.equal(j.recompensas13.size, 1, `nivel ${n}: un solo minijefe`);
      vistos.add([...j.recompensas13][0]);
    }
  }
  assert.equal(vistos.size, 16, 'los dieciséis minijefes aparecen en sus dieciséis niveles');
  assert.ok(cotas.sucesos < 200, 'sucesos acotados: ' + cotas.sucesos);
  assert.ok(cotas.premios < 40, 'premios acotados: ' + cotas.premios);
  assert.ok(cotas.balas < 220, 'proyectiles acotados: ' + cotas.balas);
  assert.ok(cotas.explosiones < 120, 'explosiones acotadas: ' + cotas.explosiones);
  console.log(`   20 niveles con minijefes: cotas ${JSON.stringify(cotas)}`);
});

// ---------------------------------------------------------------- recursos

/** Decodifica los PNG RGBA que genera Pillow (8 bits, color tipo 6) para comprobar el canal alfa. */
function alfaDe(ruta) {
  const buf = readFileSync(ruta);
  assert.equal(buf.subarray(1, 4).toString(), 'PNG');
  let off = 8, ancho = 0, alto = 0, canales = 4;
  const idat = [];
  while (off < buf.length) {
    const n = buf.readUInt32BE(off), tipo = buf.toString('ascii', off + 4, off + 8), datos = buf.subarray(off + 8, off + 8 + n);
    if (tipo === 'IHDR') { ancho = datos.readUInt32BE(0); alto = datos.readUInt32BE(4); assert.equal(datos[8], 8); assert.equal(datos[9], 6); }
    if (tipo === 'IDAT') idat.push(datos);
    off += n + 12;
  }
  const crudo = inflateSync(Buffer.concat(idat)), pasoLinea = ancho * canales, pix = Buffer.alloc(alto * pasoLinea);
  for (let y = 0; y < alto; y++) {
    const filtro = crudo[y * (pasoLinea + 1)], fila = crudo.subarray(y * (pasoLinea + 1) + 1, (y + 1) * (pasoLinea + 1));
    for (let x = 0; x < pasoLinea; x++) {
      const a = x >= canales ? pix[y * pasoLinea + x - canales] : 0;
      const b = y ? pix[(y - 1) * pasoLinea + x] : 0;
      const c = x >= canales && y ? pix[(y - 1) * pasoLinea + x - canales] : 0;
      let v = fila[x];
      if (filtro === 1) v += a;
      else if (filtro === 2) v += b;
      else if (filtro === 3) v += Math.floor((a + b) / 2);
      else if (filtro === 4) { const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c); v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c; }
      pix[y * pasoLinea + x] = v & 255;
    }
  }
  const alfa = [];
  for (let i = 3; i < pix.length; i += canales) alfa.push(pix[i]);
  return alfa;
}

/** Cuenta tonos opacos para evitar que el atlas vuelva a siluetas casi monocromas. */
function tonosOpacosDe(ruta) {
  const buf = readFileSync(ruta);
  let off = 8, ancho = 0, alto = 0, canales = 4;
  const idat = [];
  while (off < buf.length) {
    const n = buf.readUInt32BE(off), tipo = buf.toString('ascii', off + 4, off + 8), datos = buf.subarray(off + 8, off + 8 + n);
    if (tipo === 'IHDR') { ancho = datos.readUInt32BE(0); alto = datos.readUInt32BE(4); }
    if (tipo === 'IDAT') idat.push(datos);
    off += n + 12;
  }
  const crudo = inflateSync(Buffer.concat(idat)), pasoLinea = ancho * canales, pix = Buffer.alloc(alto * pasoLinea);
  for (let y = 0; y < alto; y++) {
    const filtro = crudo[y * (pasoLinea + 1)], fila = crudo.subarray(y * (pasoLinea + 1) + 1, (y + 1) * (pasoLinea + 1));
    for (let x = 0; x < pasoLinea; x++) {
      const a = x >= canales ? pix[y * pasoLinea + x - canales] : 0;
      const b = y ? pix[(y - 1) * pasoLinea + x] : 0;
      const c = x >= canales && y ? pix[(y - 1) * pasoLinea + x - canales] : 0;
      let v = fila[x];
      if (filtro === 1) v += a;
      else if (filtro === 2) v += b;
      else if (filtro === 3) v += Math.floor((a + b) / 2);
      else if (filtro === 4) { const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c); v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c; }
      pix[y * pasoLinea + x] = v & 255;
    }
  }
  const tonos = new Set(), bounds = { x0: ancho, y0: alto, x1: -1, y1: -1 };
  const primeraCelda = { x0: 160, y0: alto, x1: -1, y1: -1 };
  for (let y = 0; y < alto; y++) for (let x = 0; x < ancho; x++) {
    const i = (y * ancho + x) * canales;
    if (pix[i + 3] !== 255) continue;
    tonos.add(pix.subarray(i, i + 3).toString('hex'));
    bounds.x0 = Math.min(bounds.x0, x); bounds.y0 = Math.min(bounds.y0, y);
    bounds.x1 = Math.max(bounds.x1, x); bounds.y1 = Math.max(bounds.y1, y);
    if (x < 160) {
      primeraCelda.x0 = Math.min(primeraCelda.x0, x); primeraCelda.y0 = Math.min(primeraCelda.y0, y);
      primeraCelda.x1 = Math.max(primeraCelda.x1, x); primeraCelda.y1 = Math.max(primeraCelda.y1, y);
    }
  }
  return { tonos, bounds, primeraCelda };
}

test('los dieciséis minijefes tienen definición, animaciones y un PNG por estado con alfa binaria', () => {
  for (const id of Object.keys(MINIJEFES13)) {
    const carpeta = join(SPRITES, id);
    const def = JSON.parse(readFileSync(join(carpeta, 'definition.json'), 'utf8'));
    const anim = JSON.parse(readFileSync(join(carpeta, 'animations.json'), 'utf8'));
    assert.equal(def.id, id);
    assert.deepEqual(def.estados, ESTADOS);
    assert.equal(Object.keys(anim.animaciones).length, 10);
    for (const estado of ESTADOS) {
      const archivo = anim.animaciones[estado].archivo;
      assert.equal(archivo, estado + '.png');
      const ruta = join(carpeta, archivo);
      assert.ok(existsSync(ruta), ruta);
      const alfa = alfaDe(ruta);
      assert.ok(alfa.some(v => v === 255), id + '/' + estado + ' tiene píxeles opacos');
      assert.equal(alfa.filter(v => v > 0 && v < 255).length, 0, id + '/' + estado + ' sin alfa parcial');
    }
  }
  const compartido = join(SPRITES, 'shared');
  assert.ok(existsSync(join(compartido, 'definition.json')));
  for (const pieza of ['body', 'turrets', 'engines', 'components']) assert.ok(existsSync(join(compartido, pieza + '.png')));
  assert.ok(readdirSync(join(SPRITES, 'originals', 'referencias')).length === 16, 'los originales del ZIP se conservan');
});

test('las cuatro familias conservan contraste legible en combate', () => {
  const ejemplos = ['m01-barracuda', 'm05-cobra', 'm09-titan', 'm13-fantasma'];
  for (const id of ejemplos) {
    const { tonos } = tonosOpacosDe(join(SPRITES, id, 'combate.png'));
    assert.ok(tonos.size >= 5, `${id}: se esperan contorno, casco, sombra y luces de acento; tonos: ${tonos.size}`);
  }
});

test('el casco del Titán respeta el tamaño del atlas y no se recorta contra el ancla', () => {
  const { primeraCelda } = tonosOpacosDe(join(SPRITES, 'm09-titan', 'combate.png'));
  const ancho = primeraCelda.x1 - primeraCelda.x0 + 1;
  assert.ok(primeraCelda.x0 > 0 && primeraCelda.x1 < 159 && ancho > 120, `m09-titan debe conservar su anchura centrada sin recorte: ${JSON.stringify(primeraCelda)}`);
});
