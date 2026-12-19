// Etapa 14: registro, máquina de estados, fases, componentes, escudos, recompensas y recursos de los cuatro jefes principales.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { inflateSync } from 'node:zlib';
import { crearJuego, paso, golpearJefe, aplicarPremio } from '../ui/piloto/mundo.js';
import { JEFES14, NIVEL_A_JEFE, jefe14De, fase14De, ESTADOS_JEFE } from '../ui/piloto/jefes.js';
import { PATRONES } from '../ui/piloto/armas.js';
import { crearEnemigos } from '../ui/piloto/dibujo-secciones/enemigos.js';

/** Patrones que `patron13` sabe ejecutar (los de armas.js más los alias de la etapa 13). */
const PATRONES13 = new Set([...Object.keys(PATRONES), 'frontal', 'apuntado', 'doble', 'abanico', 'circular', 'cruzado', 'onda', 'ondas', 'fragmentada', 'fragmentado', 'minas', 'misiles', 'laser', 'energia', 'plasma', 'pesado', 'coordinado', 'alternado', 'lateral', 'defensivo', 'secuencial', 'rafaga']);
import { pilotoInvulnerable } from './pilotos.js';

const QUIETO = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };
const SPRITES = join(import.meta.dirname, '..', 'ui', 'piloto', 'sprites', 'bosses');
const IDS = ['b01-poseidon', 'b02-coloso', 'b03-anubis', 'b04-omega'];
const FRACTURAS = { 'b02-coloso': [-40, 0], 'b03-anubis': [0, 26], 'b04-omega': [-48, 7] };
const CAPAS = ['casco', 'torretas', 'motores', 'nucleo', 'escudo', 'danos'];
const ALIAS = ['body', 'armor', 'components', 'turrets', 'engines', 'core', 'damaged', 'critical', 'transformation', 'destruction'];

/** Prepara un jefe experimental en pantalla, sin oleadas ni peligro para el jugador. */
function combate(nivel, semilla = 1) {
  const j = crearJuego({ nivel, semilla, jefes: true });
  j.mapa.eventos = [];
  j.pendientes = [];
  j.scroll = j.mapa.largo;
  j.cartelT = 0;
  j.dios = true;
  for (let i = 0; i < 300 && !j.jefe; i++) paso(j, QUIETO);
  return j;
}

/** Avanza hasta que el jefe alcanza un estado (o se agota el plazo). */
function hasta(j, estado, limite = 700) {
  for (let i = 0; i < limite && j.jefe && j.jefe.estado !== estado; i++) paso(j, QUIETO);
  return j.jefe?.estado === estado;
}

/** Fuerza una fase sin pasar por las anteriores: la simulación la detecta en el siguiente paso. */
function fijarFase(j, n) {
  const b = j.jefe, def = b.def14;
  const hasta = def.fases[n].hasta;
  // `hasta` es el límite superior de la fase: para estar en la fase n hay que quedar justo por encima de él.
  const fraccion = n === 0 ? Math.min(0.99, hasta + 0.05) : Math.max(0.01, hasta + 0.01);
  b.hp = Math.round(b.hpMax * fraccion);
  b.hpNucleo = Math.max(0, b.hp - b.componentes.reduce((a, c) => a + Math.max(0, c.hp), 0));
  // Se deja la fase anterior para que el siguiente `paso` detecte el cambio y ejecute la transición.
  b.fase = Math.max(0, n - 1);
  return b;
}

test('el registro tiene cuatro jefes únicos, dieciséis fases y no sustituye a ningún minijefe', () => {
  const defs = Object.values(JEFES14);
  assert.deepEqual(Object.keys(JEFES14), IDS);
  assert.equal(defs.length, 4);
  assert.deepEqual(defs.map(d => d.nivel), [5, 10, 15, 20]);
  assert.deepEqual(defs.map(d => d.fases.length), [3, 4, 4, 5]);
  assert.equal(defs.reduce((a, d) => a + d.fases.length, 0), 16);
  assert.deepEqual(NIVEL_A_JEFE, { 5: 'b01-poseidon', 10: 'b02-coloso', 15: 'b03-anubis', 20: 'b04-omega' });
  for (const d of defs) {
    assert.equal(d.etapa14, true);
    assert.equal(jefe14De(d.nivel), d.id);
    assert.equal(new Set(d.componentes.map(c => c.id)).size, d.componentes.length, d.id);
    assert.ok(d.componentes.length >= 8, d.id);
    assert.ok(d.fases.every(f => Array.isArray(f.patrones) && f.patrones.length >= 2), d.id);
    assert.ok(d.fases.every(f => f.patrones.every(p => PATRONES13.has(p))), d.id);
    assert.equal(d.recompensas.premio, 'V');
    assert.equal(d.recompensas.puntos, d.puntos);
    assert.equal(d.destruccion.pasos.length, 10);
    for (const p of d.puntosDebiles) {
      assert.ok(p.multiplicador > 1);
      assert.ok(p.desdeFase < d.fases.length);
      assert.ok(p.componente === null || d.componentes.some(c => c.id === p.componente), d.id + '/' + p.id);
    }
    for (const [fase, T] of Object.entries(d.transformaciones)) {
      assert.ok(Number(fase) < d.fases.length);
      assert.ok(T.duracion > 0 && T.w > d.w && T.h > d.h);
      assert.ok(T.patrones.every(p => PATRONES13.has(p)), d.id);
    }
    if (d.escudo) {
      assert.ok(d.componentes.some(c => c.id === d.escudo.generador));
      assert.ok(d.escudo.hastaFase < d.fases.length);
      assert.ok(d.escudo.periodo > d.escudo.ventana);
    }
  }
  assert.equal(jefe14De(1), null);
});

test('los catorce estados están definidos y la campaña original sigue intacta sin la opción', () => {
  assert.equal(ESTADOS_JEFE.length, 14);
  assert.deepEqual(ESTADOS_JEFE, [
    'esperando', 'advertencia', 'entrada', 'presentacion', 'preparacion', 'combate', 'transicionFase',
    'transformacion', 'danoCritico', 'derrota', 'destruccion', 'recompensa', 'finalizacionNivel', 'eliminacion',
  ]);
  const original = crearJuego({ nivel: 5, semilla: 9 });
  assert.equal(original.jefes14, false);
  assert.equal(original.jefe, null, 'el jefe original aparece al terminar el scroll, no al crear la partida');
  const experimental = crearJuego({ nivel: 5, semilla: 9, jefes: true });
  assert.equal(experimental.jefes14, true);
  assert.equal(experimental.recompensas14.size, 0);
  assert.equal(crearJuego({ nivel: 1, semilla: 9, jefes: true }).jefes14, true, 'los niveles sin jefe no cambian');
  assert.equal(crearJuego({ nivel: 5, semilla: 9, minijefes: true }).mapa.minijefe, null, 'no se añade minijefe encima del jefe');
});

test('aparición, presentación y combate se suceden una sola vez por estado', () => {
  const j = combate(5);
  assert.equal(j.jefe.id, 'b01-poseidon');
  assert.equal(j.jefe.estado, 'advertencia');
  assert.ok(hasta(j, 'entrada'));
  assert.ok(hasta(j, 'presentacion'));
  assert.ok(hasta(j, 'preparacion'));
  assert.ok(hasta(j, 'combate'));
  const eventos = j.eventos;
  paso(j, QUIETO);
  assert.ok(!eventos.includes('jefe14:combate'), 'el estado no se repite');
  assert.equal(j.jefe.estado, 'combate');
  assert.ok(j.jefe.hp > 0 && j.jefe.hpNucleo === JEFES14['b01-poseidon'].hp);
});

test('las fases cambian por vida total y cada transformación ocurre una sola vez', () => {
  for (const id of IDS) {
    const def = JEFES14[id], j = combate(def.nivel);
    assert.ok(hasta(j, 'combate'), id);
    const b = j.jefe;
    const fase = Number(Object.keys(def.transformaciones)[0]);
    fijarFase(j, fase);
    assert.equal(fase14De(b, def), fase);
    paso(j, QUIETO);
    assert.equal(b.estado, 'transicionFase', id);
    assert.equal(b.fase, fase, id);
    assert.ok(hasta(j, 'transformacion'), id);
    paso(j, QUIETO); // el cambio de tamaño se aplica en el primer paso del estado
    assert.equal(b.transformado, fase, id);
    const w = b.w;
    assert.equal(w, def.transformaciones[fase].w);
    assert.ok(hasta(j, 'combate'), id);
    for (let i = 0; i < 200; i++) paso(j, QUIETO);
    assert.equal(b.fase, fase, id + ' no salta de fase al transformarse');
    assert.equal(b.transformado, fase, id + ' la transformación es única');
  }
});

test('los componentes revelados por fase y su blindaje se destruyen por separado del núcleo', () => {
  const j = combate(10);
  assert.ok(hasta(j, 'combate'));
  const b = j.jefe;
  const oculto = b.componentes.find(c => c.apareceEnFase > 0);
  assert.equal(oculto.visible, false);
  fijarFase(j, oculto.apareceEnFase);
  paso(j, QUIETO);
  assert.equal(oculto.visible, true);
  // La fase nueva puede dejar el núcleo a 0 al recalcularlo; lo dejamos con vida para medir el daño.
  b.hpNucleo = 50;
  b.hp = b.hpNucleo + b.componentes.reduce((a, p) => a + Math.max(0, p.hp), 0);
  const c = b.componentes.find(p => p.blindaje > 0 && p.visible);
  const puntos = j.puntos, nucleo = b.hpNucleo;
  const caja = { x: b.x + c.dx, y: b.y + c.dy, w: 1, h: 1 };
  assert.equal(golpearJefe(j, caja, c.blindaje), true);
  assert.equal(c.blindaje, 0);
  assert.equal(b.hpNucleo, nucleo, 'el blindaje absorbe todo el golpe');
  assert.equal(golpearJefe(j, caja, c.hp), true);
  assert.equal(c.hp, 0);
  assert.equal(c.estado, 'destruido');
  assert.ok(j.eventos.includes('jefe:componente:' + c.id));
  assert.ok(j.puntos > puntos);
  assert.equal(b.hpNucleo, nucleo, 'el componente no traspasa daño al núcleo');
  assert.equal(golpearJefe(j, caja, 1), true);
  assert.equal(b.hpNucleo, nucleo - 1, 'el componente destruido deja de interceptar');
  assert.equal(b.hp, b.hpNucleo + b.componentes.reduce((a, p) => a + Math.max(0, p.hp), 0));
});

test('el escudo avisa, se abre, bloquea disparos y cae con su generador', () => {
  for (const id of ['b03-anubis', 'b04-omega']) {
    const def = JEFES14[id], j = combate(def.nivel), b0 = j.jefe;
    assert.ok(hasta(j, 'combate'), id);
    const b = j.jefe;
    b.fase = def.escudo.desdeFase;
    let aviso = false, activo = false;
    for (let i = 0; i < def.escudo.periodo + 5; i++) {
      paso(j, QUIETO);
      if (j.eventos.includes('jefe:escudo:aviso')) aviso = true;
      if (j.eventos.includes('jefe:escudo:activo')) activo = true;
    }
    assert.ok(aviso && activo, id + ' avisa y abre el escudo');
    assert.equal(b.escudo.activo, true);
    const hp = b.escudo.hp, nucleo = b.hpNucleo;
    assert.equal(golpearJefe(j, { x: b.x, y: b.y, w: 1, h: 1 }, 3), true);
    assert.equal(b.escudo.hp, hp - 3, id + ' el disparo va al escudo');
    assert.equal(b.hpNucleo, nucleo);
    const gen = b.componentes.find(c => c.id === def.escudo.generador);
    gen.hp = 0;
    paso(j, QUIETO);
    assert.equal(b.escudo.activo, false, id + ' el generador caído apaga el escudo');
    assert.equal(b0.escudo.hpMax, def.escudo.capacidad);
  }
});

test('derrota, secuencia de destrucción, recompensa única y eliminación terminan el encuentro', () => {
  for (const id of IDS) {
    const def = JEFES14[id], j = combate(def.nivel);
    assert.ok(hasta(j, 'combate'), id);
    const b = j.jefe;
    // Un impacto en la esquina de la caja: evita los componentes centrales y llega al núcleo.
    const esquina = { x: b.x + b.w / 2 - 1, y: b.y + b.h / 2 - 1, w: 1, h: 1 };
    assert.equal(golpearJefe(j, esquina, b.hpNucleo + 10), true);
    assert.equal(b.estado, 'derrota', id);
    assert.equal(b.hp, 0);
    assert.ok(hasta(j, 'destruccion'), id);
    assert.ok(hasta(j, 'recompensa'), id);
    paso(j, QUIETO);
    assert.equal(j.recompensas14.size, 1, id + ' premio único');
    assert.ok(hasta(j, 'finalizacionNivel'), id);
    assert.ok(hasta(j, 'eliminacion'), id);
    for (let i = 0; i < 30 && j.jefe; i++) paso(j, QUIETO);
    assert.equal(j.jefe, null, id);
    assert.equal(j.jefeDerrotado, true, id);
    const premios = j.premios.filter(p => p.origen === 'jefe' && p.tipo === 'V');
    assert.equal(premios.length, 1, id + ' un solo premio');
    assert.deepEqual([...j.recompensas14], [id]);
  }
});

test('la superbomba no mata al jefe experimental', () => {
  const j = combate(5);
  assert.ok(hasta(j, 'combate'));
  const b = j.jefe;
  const nucleo = b.hpNucleo;
  aplicarPremio(j, 'B');
  assert.equal(nucleo - b.hpNucleo, 12, 'mismo límite que el jefe original');
  assert.ok(b.hpNucleo >= 1);
  for (let i = 0; i < 60; i++) aplicarPremio(j, 'B');
  assert.ok(b.hpNucleo >= 1 && !b.muriendo, 'no muere a fuerza de bombas');
  assert.ok(!['derrota', 'destruccion'].includes(b.estado));
});

test('la campaña experimental es determinista con los mismos disparos y semilla', () => {
  const correr = () => {
    const j = crearJuego({ nivel: 15, semilla: 1234, minijefes: true, jefes: true });
    j.mapa.eventos = [];
    j.scroll = j.mapa.largo;
    j.dios = true;
    for (let i = 0; i < 900; i++) paso(j, { ...QUIETO, fuego: i % 3 === 0, izq: i % 70 < 35, der: i % 70 >= 35 });
    return [j.puntos, j.vidas, j.balasEnemigas.map(b => [b.x, b.y, b.tipo]), j.jefe && [j.jefe.x, j.jefe.y, j.jefe.estado, j.jefe.estadoT, j.jefe.fase], [...j.recompensas14]];
  };
  assert.deepEqual(correr(), correr());
});

test('regresión de los 20 niveles con minijefes y jefes: todo termina y no hay fugas', () => {
  const vistos = new Set(), cotas = { sucesos: 0, premios: 0, balas: 0, explosiones: 0 };
  for (let n = 1; n <= 20; n++) {
    const j = crearJuego({ nivel: n, semilla: 1000 + n, minijefes: true, jefes: true });
    for (let i = 0; i < 22000 && j.fase !== 'completo' && j.fase !== 'fin'; i++) {
      paso(j, pilotoInvulnerable(j));
      cotas.sucesos = Math.max(cotas.sucesos, j.sucesos.length);
      cotas.premios = Math.max(cotas.premios, j.premios.length);
      cotas.balas = Math.max(cotas.balas, j.balasEnemigas.length + j.balas.length);
      cotas.explosiones = Math.max(cotas.explosiones, j.explosiones.length);
    }
    assert.equal(j.fase, 'completo', `nivel ${n}: ${j.fase}`);
    assert.equal(j.jefeDerrotado, true, `nivel ${n}: derrotó al jefe`);
    if (n % 5 === 0) {
      assert.equal(j.recompensas13.size, 0, `nivel ${n}: sin minijefe añadido`);
      assert.equal(j.recompensas14.size, 1, `nivel ${n}: un jefe principal`);
      vistos.add([...j.recompensas14][0]);
    } else {
      assert.equal(j.recompensas13.size, 1, `nivel ${n}: un minijefe`);
      assert.equal(j.recompensas14.size, 0, `nivel ${n}: sin jefe principal nuevo`);
    }
  }
  assert.deepEqual([...vistos], IDS);
  assert.ok(cotas.sucesos < 200, 'sucesos acotados: ' + cotas.sucesos);
  assert.ok(cotas.premios < 40, 'premios acotados: ' + cotas.premios);
  assert.ok(cotas.balas < 220, 'proyectiles acotados: ' + cotas.balas);
  assert.ok(cotas.explosiones < 120, 'explosiones acotadas: ' + cotas.explosiones);
  console.log(`   20 niveles con jefes: cotas ${JSON.stringify(cotas)}`);
});

// ---------------------------------------------------------------- recursos

/** Decodifica los PNG RGBA que genera Pillow (8 bits, color tipo 6) para comprobar el canal alfa. */
function alfaDe(ruta) {
  const buf = readFileSync(ruta);
  assert.equal(buf.subarray(1, 4).toString(), 'PNG');
  let off = 8, ancho = 0, alto = 0;
  const idat = [];
  while (off < buf.length) {
    const n = buf.readUInt32BE(off), tipo = buf.toString('ascii', off + 4, off + 8), datos = buf.subarray(off + 8, off + 8 + n);
    if (tipo === 'IHDR') { ancho = datos.readUInt32BE(0); alto = datos.readUInt32BE(4); assert.equal(datos[8], 8); assert.equal(datos[9], 6); }
    if (tipo === 'IDAT') idat.push(datos);
    off += n + 12;
  }
  const crudo = inflateSync(Buffer.concat(idat)), pasoLinea = ancho * 4, pix = Buffer.alloc(alto * pasoLinea);
  for (let y = 0; y < alto; y++) {
    const filtro = crudo[y * (pasoLinea + 1)], fila = crudo.subarray(y * (pasoLinea + 1) + 1, (y + 1) * (pasoLinea + 1));
    for (let x = 0; x < pasoLinea; x++) {
      const a = x >= 4 ? pix[y * pasoLinea + x - 4] : 0;
      const b = y ? pix[(y - 1) * pasoLinea + x] : 0;
      const c = x >= 4 && y ? pix[(y - 1) * pasoLinea + x - 4] : 0;
      let v = fila[x];
      if (filtro === 1) v += a;
      else if (filtro === 2) v += b;
      else if (filtro === 3) v += Math.floor((a + b) / 2);
      else if (filtro === 4) { const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c); v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c; }
      pix[y * pasoLinea + x] = v & 255;
    }
  }
  const alfa = [];
  for (let i = 3; i < pix.length; i += 4) alfa.push(pix[i]);
  return alfa;
}

test('los cuatro jefes tienen definición, animaciones, alias del pedido y un PNG por estado y capa con alfa binaria', () => {
  for (const id of IDS) {
    const carpeta = join(SPRITES, id);
    const def = JSON.parse(readFileSync(join(carpeta, 'definition.json'), 'utf8'));
    const anim = JSON.parse(readFileSync(join(carpeta, 'animations.json'), 'utf8'));
    assert.equal(def.id, id);
    assert.deepEqual(def.estados, ESTADOS_JEFE);
    assert.equal(Object.keys(anim.animaciones).length, ESTADOS_JEFE.length + CAPAS.length);
    for (const estado of ESTADOS_JEFE) {
      const A = anim.animaciones[estado];
      assert.ok(A, id + '/' + estado + ' tiene animación');
      assert.equal(A.archivo, estado + '.png');
      const ruta = join(carpeta, A.archivo);
      assert.ok(existsSync(ruta), ruta);
      const alfa = alfaDe(ruta);
      assert.ok(alfa.some(v => v === 255), id + '/' + estado + ' tiene píxeles opacos');
      assert.equal(alfa.filter(v => v > 0 && v < 255).length, 0, id + '/' + estado + ' sin alfa parcial');
    }
    // Las capas pueden estar vacías cuando el jefe no tiene ese tipo de pieza (por ejemplo, Coloso y Anubis no tienen motores).
    for (const capa of CAPAS) {
      const nombre = 'capa' + capa[0].toUpperCase() + capa.slice(1);
      const A = anim.animaciones[nombre];
      assert.ok(A, id + '/' + nombre + ' tiene animación');
      const ruta = join(carpeta, A.archivo);
      assert.ok(existsSync(ruta), ruta);
      assert.equal(alfaDe(ruta).filter(v => v > 0 && v < 255).length, 0, id + '/' + nombre + ' sin alfa parcial');
    }
    // El pedido nombra capas y estados con otros nombres; se entregan como alias, no como animaciones duplicadas.
    for (const alias of ALIAS) {
      const ruta = join(carpeta, alias + '.png');
      assert.ok(existsSync(ruta), ruta);
      const alfa = alfaDe(ruta);
      assert.equal(alfa.filter(v => v > 0 && v < 255).length, 0, id + '/' + alias + ' sin alfa parcial');
      // Coloso y Anubis no tienen motores: el pedido pide la capa «cuando corresponda», así que su alias puede estar vacío.
      if (alias !== 'engines' || def.componentes.some(c => c.sprite === 'engines')) assert.ok(alfa.some(v => v === 255), id + '/' + alias + ' no vacío');
    }
  }
  const compartido = join(SPRITES, 'shared');
  const piezas = ['body', 'turrets', 'engines', 'components', 'core', 'shield', 'armor', 'warning', 'energy', 'debris'];
  const animShared = JSON.parse(readFileSync(join(compartido, 'animations.json'), 'utf8'));
  for (const pieza of piezas) {
    assert.ok(existsSync(join(compartido, pieza + '.png')), pieza);
    assert.ok(animShared.animaciones[pieza], pieza + ' está en el atlas compartido');
    assert.equal(alfaDe(join(compartido, pieza + '.png')).filter(v => v > 0 && v < 255).length, 0, pieza + ' sin alfa parcial');
  }
  assert.ok(existsSync(join(SPRITES, 'README.md')), 'README de la estructura de jefes');
  for (const original of ['poseidon.png', 'coloso.png', 'anubis.png', 'omega.png', 'composicion.png', 'README.txt']) assert.ok(existsSync(join(SPRITES, 'originals', original)), original);
  const ref13 = join(SPRITES, '..', 'minibosses', 'originals', 'referencias');
  assert.ok(existsSync(ref13) && readdirSync(ref13).length === 16, 'los originales de la etapa 13 siguen intactos');
});

test('Coloso, Anubis y Omega muestran brechas distintas en el estado de daño crítico', () => {
  for (const [id, [dx, dy]] of Object.entries(FRACTURAS)) {
    const carpeta = join(SPRITES, id);
    const anim = JSON.parse(readFileSync(join(carpeta, 'animations.json'), 'utf8')).animaciones;
    const ancho = 224 * anim.danoCritico.cuadros, celda = 224, x = celda / 2 + dx, y = celda / 2 + dy;
    const critica = alfaDe(join(carpeta, anim.danoCritico.archivo));
    const combate = alfaDe(join(carpeta, anim.combate.archivo));
    assert.equal(combate[y * ancho + x], 255, `${id}: la placa está intacta en combate`);
    assert.equal(critica[y * ancho + x], 0, `${id}: la brecha crítica atraviesa la placa`);
  }
});

test('la lámina de transformación de Poseidón no fija el cañón destructible en el casco', () => {
  const carpeta = join(SPRITES, 'b01-poseidon');
  const anim = JSON.parse(readFileSync(join(carpeta, 'animations.json'), 'utf8')).animaciones;
  const celda = JSON.parse(readFileSync(join(carpeta, 'animations.json'), 'utf8')).celda;
  const A = anim.transformacion, ancho = celda * A.cuadros;
  const alfa = alfaDe(join(carpeta, A.archivo));
  for (let cuadro = 0; cuadro < A.cuadros; cuadro++) {
    const cx = cuadro * celda + celda / 2;
    for (let y = 161; y < celda; y++) for (let x = cx - 10; x <= cx + 10; x++) {
      assert.equal(alfa[y * ancho + x], 0, `cuadro ${cuadro}: el cañón se dibuja desde el componente vivo`);
    }
  }
});

test('el cañón de Poseidón se extiende durante la transformación y desaparece si se destruye', () => {
  const j = combate(5), b = j.jefe;
  b.estado = 'transformacion'; b.estadoT = 12; b.transformado = 1; b.fase = 1;
  const canion = b.componentes.find(c => c.id === 'canionPrincipal');
  canion.visible = true;
  const trazos = [];
  const ctx = {
    fillStyle: '', save() {}, restore() {}, translate() {}, rotate() {}, scale() {}, drawImage() {},
    fillRect(...args) { trazos.push({ color: this.fillStyle, args }); }, beginPath() {}, stroke() {}, ellipse() {},
  };
  const hoja = {
    def: { ancla: [112, 112], animaciones: { transformacion: { cuadros: 1 }, combate: { cuadros: 1 } } },
    lienzo: () => ({ width: 224, height: 224 }),
  };
  const dibujar = crearEnemigos({ ctx, HJ: { [b.id]: hoja }, E: 1, D: x => x, ix: e => e.x, iy: e => e.y,
    pixeles() {}, logico() {}, sombraDe: x => x, blancoDe: x => x, reducidos: false }).jefe14;
  const extension = () => trazos.find(t => t.color === '#172b39' && t.args[2] === 10);
  const centroX = Math.round(b.x + canion.dx), centroY = Math.round(b.y + canion.dy);

  dibujar(b, j);
  assert.deepEqual(extension()?.args, [centroX - 5, centroY - 4, 10, 12], 'la extensión progresa con el tiempo de transformación');

  trazos.length = 0;
  b.estado = 'combate'; b.estadoT = 0;
  dibujar(b, j);
  assert.deepEqual(extension()?.args, [centroX - 5, centroY - 4, 10, 22], 'el cañón conserva su extensión al terminar la transformación');

  trazos.length = 0;
  canion.hp = 0;
  dibujar(b, j);
  assert.equal(extension(), undefined, 'la pieza destruida no conserva el cañón extendido');
});
