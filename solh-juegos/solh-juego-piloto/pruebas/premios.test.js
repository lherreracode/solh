// Pruebas de la etapa 8: registro de premios, gestor de efectos temporales, políticas de acumulación, probabilidades, determinismo y campaña original.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { crearJuego, paso, crearEnemigo, aplicarPremio, ponerEscoltas, escoltasActivas, DURACION_RIZO } from '../ui/piloto/mundo.js';
import {
  PREMIOS, RAREZAS, ORDEN_RAREZAS, CATEGORIAS, POLITICAS, ORIGINALES, NUEVOS, ESTADOS_PREMIO, configPremios, elegirPorRareza, probabilidades, elegible,
  nuevoPremio, activo, modsNeutros, gruposConEfectos, tipoDe, tirarPremio,
} from '../ui/piloto/premios.js';
import { cargarPremios } from '../ui/piloto/sprites.js';
import { gruposDe, potenciaMaxima, POTENCIAS } from '../ui/piloto/armas.js';
import { emitirEnemigo } from '../ui/piloto/proyectiles.js';
import { azar } from '../ui/piloto/niveles.js';
import { ANCHO, ALTO, ULTIMO_NIVEL } from '../ui/piloto/constantes.js';
import { pilotoInvulnerable, pilotoEvasivo, pilotoBasico } from './pilotos.js';

const QUIETO = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };
const FUEGO = { ...QUIETO, fuego: true };
const AMPLIADOS = { ampliados: true };
/** Partida sin oleadas (para poner a mano lo que haga falta). */
const vacia = ({ nivel = 1, premios = AMPLIADOS, armas = {} } = {}) => {
  const j = crearJuego({ nivel, semilla: 1, premios, armas });
  j.mapa.eventos = []; j.idxEvento = 0; j.cartelT = 0; j.jugador.inv = 0;
  return j;
};
const pasos = (j, n, entrada = QUIETO) => { for (let i = 0; i < n; i++) paso(j, entrada); };
/** Pone un premio sobre el jugador y lo deja recoger en el paso siguiente. */
const recoger = (j, id) => { j.premios.push(nuevoPremio(j, j.jugador.x, j.jugador.y, id, 'prueba')); paso(j, QUIETO); };
const blanco = (j, x, y, tipo = 'pesado', hp) => { const e = crearEnemigo(j, tipo, { x, y, ruta: 'quieto', fase: 0 }); e.fuegoT = 1e9; if (hp) e.hp = e.hpMax = hp; return e; };
const balaContra = j => emitirEnemigo(j, j.jugador.x, j.jugador.y - 1, Math.PI / 2, 0.1, 'circular');

test('registro: 16 premios (4 originales y 12 nuevos) con todos los campos del pedido', () => {
  assert.deepEqual(ORIGINALES, ['P', 'E', 'R', 'V']);
  assert.equal(NUEVOS.length, 12);
  assert.deepEqual(NUEVOS.sort(), ['?', 'B', 'C', 'D', 'F', 'H', 'L', 'LH', 'M', 'S', 'T', 'U'].sort());
  const campos = ['id', 'nombre', 'descripcion', 'categoria', 'letra', 'color', 'sprite', 'animaciones', 'rareza', 'peso', 'nivelMin', 'duracion', 'intensidad',
    'maxAcumulable', 'compatibilidad', 'sonido', 'efectoVisual', 'habilitado'];
  for (const d of Object.values(PREMIOS)) {
    for (const c of campos) assert.ok(d[c] !== undefined, `${d.id}.${c}`);
    assert.ok(CATEGORIAS[d.categoria], d.id);
    assert.ok(RAREZAS[d.rareza], d.id);
    assert.ok(d.alRecoger || d.efecto, `${d.id}: hace algo al recogerlo`);
    if (d.duracion) assert.ok(POLITICAS.includes(d.acumulacion), d.id);
    // Lo temporal y lo permanente no se mezclan: la categoría dice si dura un tiempo.
    if (d.duracion) assert.ok(CATEGORIAS[d.categoria].temporal, d.id);
  }
  assert.equal(ESTADOS_PREMIO.length, 8);
  // Duraciones propuestas (segundos × 60).
  const dur = { S: 10, M: 12, L: 8, T: 6, D: 15, F: 10, H: 8, U: 8, C: 15, LH: 5 };
  for (const [id, s] of Object.entries(dur)) assert.equal(PREMIOS[id].duracion, s * 60, id);
  // Las ocho categorías del pedido tienen al menos un premio.
  for (const c of Object.keys(CATEGORIAS)) assert.ok(Object.values(PREMIOS).some(d => d.categoria === c), c);
});

test('recursos: las 16 hojas de premio tienen icono y animación normal', () => {
  const base = new URL('../ui/piloto/sprites/powerups/', import.meta.url);
  for (const d of Object.values(PREMIOS)) {
    const dir = new URL(d.sprite + '/', base);
    assert.ok(existsSync(new URL('icon.png', dir)), d.sprite);
    const def = JSON.parse(readFileSync(new URL('animations.json', dir), 'utf8'));
    assert.ok(def.animaciones.normal, d.sprite);
    assert.equal(def.celda, 32, d.sprite);
  }
  assert.ok(existsSync(new URL('effects/pickup.png', base)));
});

test('el cargador solicita las 16 hojas de premio sin perder la animación de recogida', async t => {
  const base = new URL('../ui/piloto/sprites/powerups/', import.meta.url);
  const anterior = Object.getOwnPropertyDescriptor(globalThis, 'Image');
  Object.defineProperty(globalThis, 'Image', { configurable: true, value: class {
    set src(url) { readFileSync(new URL(url)); this.onload(); }
  } });
  t.after(() => {
    if (anterior) Object.defineProperty(globalThis, 'Image', anterior);
    else delete globalThis.Image;
  });
  t.mock.method(globalThis, 'fetch', async url => ({ json: () => JSON.parse(readFileSync(url, 'utf8')) }));
  const hojas = await cargarPremios(base, PREMIOS);
  for (const id of Object.keys(PREMIOS)) assert.ok(hojas[id]?.def.animaciones.normal, id);
  assert.ok(hojas.efectos?.def.animaciones.recogida);
});

test('campaña original: sin configuración solo salen P, E, R y V, y los premios nuevos no son elegibles', () => {
  const C = configPremios();
  for (const id of NUEVOS) assert.equal(elegible(C, id, 20), false, id);
  const vistos = new Set();
  for (let n = 1; n <= ULTIMO_NIVEL; n += 3) {
    const j = crearJuego({ nivel: n, semilla: 5 });
    for (let i = 0; i < 9000 && j.nivel === n && j.fase !== 'fin'; i++) { paso(j, pilotoInvulnerable(j)); for (const pr of j.premios) vistos.add(pr.tipo); }
    assert.equal(j.activos.length, 0);
    assert.deepEqual(j.mods, modsNeutros());
  }
  for (const t of vistos) assert.ok(ORIGINALES.includes(t), t);
  assert.ok(vistos.has('P') && vistos.has('E') && vistos.has('R'));
});

test('originales: P (hasta la potencia máxima, después 1000 puntos), E (dos escoltas), R (hasta 9) y V, con 200 puntos cada uno', () => {
  const j = vacia({ premios: {} });
  for (let k = 1; k < 4; k++) { const p0 = j.puntos; recoger(j, 'P'); assert.equal(j.potencia, k + 1); assert.equal(j.puntos - p0, 200); }
  let p0 = j.puntos; recoger(j, 'P'); assert.equal(j.potencia, 4); assert.equal(j.puntos - p0, 1200);
  recoger(j, 'E'); pasos(j, 60); assert.equal(escoltasActivas(j).length, 2);
  recoger(j, 'E'); assert.equal(escoltasActivas(j).length, 2, 'no pasa de dos');
  j.rizos = 8; recoger(j, 'R'); recoger(j, 'R'); assert.equal(j.rizos, 9);
  const v = j.vidas; recoger(j, 'V'); assert.equal(j.vidas, v + 1);
  // Con la potencia ampliada (etapa 6) el P sube hasta 8, sin activarla por su cuenta.
  const k = vacia({ armas: { potencia: 'ampliada' } });
  for (let i = 0; i < 10; i++) recoger(k, 'P');
  assert.equal(k.potencia, 8);
  assert.equal(potenciaMaxima(vacia().armas), 4, 'la original sigue siendo de 4 niveles');
});

test('recogida única: un premio se recoge una sola vez aunque se procese dos veces, y los que salen del área se eliminan', () => {
  const j = vacia();
  const pr = nuevoPremio(j, j.jugador.x, j.jugador.y, 'P', 'prueba');
  j.premios.push(pr, pr); // el mismo premio dos veces en la lista (colisión simultánea)
  const p0 = j.puntos;
  paso(j, QUIETO);
  assert.equal(j.potencia, 2);
  assert.equal(j.puntos - p0, 200);
  assert.equal(pr.estado, 'recogido');
  const lejos = nuevoPremio(j, 20, ALTO + 11, 'E', 'prueba');
  j.premios.push(lejos);
  pasos(j, 5);
  assert.equal(lejos.estado, 'eliminado');
  assert.equal(j.premios.length, 0);
});

test('estados: generado → aparición → disponible; el movimiento lógico es el de la 1.0', () => {
  const j = vacia();
  const pr = nuevoPremio(j, 60, 40, 'S', 'prueba');
  j.premios.push(pr);
  assert.equal(pr.estado, 'generado');
  paso(j, QUIETO); assert.equal(pr.estado, 'aparicion');
  pasos(j, 20); assert.equal(pr.estado, 'disponible');
  // Igual que la 1.0: baja 0,45 por paso y oscila con sin(t · 0,05) · 0,4.
  let x = 60, y = 40;
  for (let t = 1; t <= 21; t++) { y += 0.45; x += Math.sin(t * 0.05) * 0.4; }
  assert.ok(Math.abs(pr.y - y) < 1e-9 && Math.abs(pr.x - x) < 1e-9);
});

test('escudo: absorbe un impacto y se gasta; el rizo no lo consume; renovar no acumula impactos', () => {
  const j = vacia();
  recoger(j, 'S');
  recoger(j, 'S'); // renueva: sigue absorbiendo uno solo
  assert.equal(j.mods.escudo, 1);
  assert.equal(activo(j, 'S').restante, 600);
  // Durante el rizo (invulnerable) la bala no gasta el escudo.
  j.jugador.rizo = DURACION_RIZO; balaContra(j); paso(j, QUIETO);
  assert.equal(j.mods.escudo, 1);
  j.jugador.rizo = 0; j.balasEnemigas.length = 0;
  const vidas = j.vidas;
  balaContra(j); paso(j, QUIETO);
  assert.equal(j.vidas, vidas, 'el escudo absorbió');
  assert.equal(j.jugador.muerto, 0);
  assert.equal(j.mods.escudo, 0);
  assert.equal(activo(j, 'S'), null);
  pasos(j, 45); balaContra(j); pasos(j, 2);
  assert.equal(j.vidas, vidas - 1, 'sin escudo, el siguiente impacto derriba');
  // Termina solo al agotar su duración.
  const k = vacia(); recoger(k, 'S'); pasos(k, 600); assert.equal(activo(k, 'S'), null);
});

test('misiles y láser: armamento temporal con el sistema de proyectiles de la etapa 6; al terminar vuelve el arma que corresponde', () => {
  const j = vacia();
  recoger(j, 'M');
  pasos(j, 40, FUEGO);
  assert.ok(j.balas.some(b => b.tipo === 'misil'), 'misiles');
  assert.ok(j.balas.some(b => b.tipo === 'ametralladora'), 'el arma principal sigue');
  recoger(j, 'L');
  assert.equal(gruposConEfectos(j.armas, j.potencia, j.mods)[0].arma, 'laser');
  pasos(j, 30, FUEGO);
  assert.ok(j.balas.some(b => b.tipo === 'laser'), 'láser');
  // Al terminar el láser, el arma principal es la de la potencia de ese momento (no un valor guardado al activarlo).
  j.potencia = 3;
  pasos(j, 8 * 60, QUIETO);
  assert.equal(activo(j, 'L'), null);
  assert.equal(gruposConEfectos(j.armas, j.potencia, j.mods)[0], gruposDe(j.armas, 3)[0]);
  assert.equal(gruposConEfectos(j.armas, j.potencia, j.mods).at(-1).arma, 'misiles', 'los misiles siguen hasta su propio final');
  pasos(j, 4 * 60);
  assert.equal(gruposConEfectos(j.armas, j.potencia, j.mods), gruposDe(j.armas, 3), 'sin efectos, exactamente los grupos de siempre');
});

test('láser + potencia máxima + superpoder LH: compatibilidad explícita', () => {
  const j = vacia({ nivel: 16 });
  recoger(j, 'U'); recoger(j, 'L'); recoger(j, 'LH');
  const g = gruposConEfectos(j.armas, j.potencia, j.mods);
  assert.equal(g[0].arma, 'laser', 'el láser manda en el grupo principal');
  assert.ok(j.jugador.super > 0, 'la superarma dispara a la vez');
  assert.equal(j.potencia, 1, 'la potencia permanente no cambió');
  // Termina el láser: queda la potencia máxima (todavía activa).
  pasos(j, 8 * 60);
  assert.equal(activo(j, 'L'), null);
  assert.equal(activo(j, 'U'), null, 'U y L duran lo mismo y se activaron casi juntos');
  assert.equal(gruposConEfectos(j.armas, j.potencia, j.mods), gruposDe(j.armas, 1));
});

test('potencia máxima: temporal, sin tocar la potencia permanente; conserva los P recogidos mientras dura', () => {
  const j = vacia({ nivel: 16 });
  recoger(j, 'U');
  assert.equal(gruposConEfectos(j.armas, j.potencia, j.mods), gruposDe(j.armas, 4));
  recoger(j, 'P'); recoger(j, 'P');
  assert.equal(j.potencia, 3);
  pasos(j, 480);
  assert.equal(j.mods.potenciaMax, false);
  assert.equal(j.potencia, 3, 'las mejoras obtenidas durante el efecto se conservan');
  assert.equal(gruposConEfectos(j.armas, j.potencia, j.mods), gruposDe(j.armas, 3));
});

test('tiempo lento: enemigos y proyectiles enemigos al 60 %; ni el jugador ni la simulación cambian', () => {
  const medir = lento => {
    const j = vacia({ nivel: 16 });
    if (lento) recoger(j, 'T'); else paso(j, QUIETO);
    const e = crearEnemigo(j, 'caza', { x: 60, y: 20, ruta: 'recta', fase: 0 }); e.fuegoT = 1e9;
    const b = emitirEnemigo(j, 200, 20, Math.PI / 2, 2, 'circular');
    const y0 = e.y, by0 = b.y, px0 = j.jugador.x, t0 = j.t;
    pasos(j, 120, { ...QUIETO, izq: true });
    return { dy: e.y - y0, dby: b.y - by0, dpx: j.jugador.x - px0, dt: j.t - t0 };
  };
  const n = medir(false), l = medir(true);
  assert.ok(Math.abs(l.dby / n.dby - 0.6) < 0.01, `proyectil: ${l.dby / n.dby}`);
  assert.ok(Math.abs(l.dy / n.dy - 0.6) < 0.03, `enemigo: ${l.dy / n.dy}`);
  assert.equal(l.dpx, n.dpx, 'el jugador no se frena');
  assert.equal(l.dt, n.dt, 'la simulación sigue a 60 pasos por segundo');
  // No se multiplica: dos T siguen en 0,6.
  const j = vacia({ nivel: 16 }); recoger(j, 'T'); recoger(j, 'T'); assert.equal(j.mods.lento, 0.6);
});

test('superbomba: borra las balas, daña a los enemigos y nunca destruye un jefe', () => {
  const j = vacia({ nivel: 11 });
  for (let i = 0; i < 30; i++) emitirEnemigo(j, 20 + i * 6, 60, Math.PI / 2, 0.5, 'circular');
  const chico = blanco(j, 60, 80, 'caza'), grande = blanco(j, 160, 80, 'pesado', 20);
  const p0 = j.puntos;
  recoger(j, 'B');
  paso(j, QUIETO); // las bajas se procesan en el paso siguiente, como cualquier derribo
  assert.equal(j.balasEnemigas.length, 0);
  assert.ok(!j.enemigos.includes(chico), 'el caza cae');
  assert.equal(grande.hp, 14, 'daño configurable (intensidad 6)');
  assert.ok(j.puntos > p0 + 200, 'los derribos dan sus puntos');
  // Jefe: daño limitado (12 por bomba) y nunca llega a 0.
  const k = crearJuego({ nivel: 5, semilla: 2, premios: AMPLIADOS }); k.dios = true;
  while (!k.jefe || k.jefe.y < 20) paso(k, QUIETO);
  const hp0 = k.jefe.hp;
  recoger(k, 'B');
  assert.equal(hp0 - k.jefe.hp, 12);
  for (let i = 0; i < 60; i++) recoger(k, 'B');
  assert.ok(k.jefe && k.jefe.hp >= 1 && !k.jefe.muriendo, 'el jefe sigue vivo');
});

test('doble puntuación: x2 solo durante el efecto, sin superar x2, sin tocar puntos anteriores ni el bono de nivel', () => {
  const j = vacia({ nivel: 6 });
  j.puntos = 5000;
  recoger(j, 'D');
  assert.equal(j.puntos, 5200, 'el premio en sí da sus 200 (el efecto empieza después)');
  recoger(j, 'D');
  assert.equal(j.mods.puntos, 2);
  const p0 = j.puntos;
  blanco(j, j.jugador.x, j.jugador.y - 40, 'caza');
  pasos(j, 20, FUEGO);
  assert.equal(j.puntos - p0, 200, 'caza de 100 puntos → 200');
  pasos(j, 15 * 60);
  assert.equal(j.mods.puntos, 1);
});

test('disparo rápido: 50 % más disparos sin cambiar el daño', () => {
  const contar = rapido => {
    const j = vacia();
    if (rapido) recoger(j, 'F'); else paso(j, QUIETO);
    let n = 0;
    for (let i = 0; i < 560; i++) { paso(j, FUEGO); if (j.eventos.includes('disparo')) n++; }
    return { n, dano: j.balas[0]?.dano };
  };
  const a = contar(false), b = contar(true);
  assert.ok(Math.abs(b.n / a.n - 1.5) < 0.04, `${a.n} → ${b.n}`);
  assert.equal(a.dano, b.dano);
});

test('hipervelocidad: 25 % más rápido, mismos límites y misma caja', () => {
  const j = vacia({ nivel: 11 });
  recoger(j, 'H');
  const x0 = j.jugador.x;
  paso(j, { ...QUIETO, der: true });
  assert.ok(Math.abs(j.jugador.x - x0 - 1.7 * 1.25) < 1e-9);
  pasos(j, 200, { ...QUIETO, der: true });
  assert.equal(j.jugador.x, ANCHO - 9);
});

test('imán: atrae premios a menos de 64 unidades, no los lejanos, ni enemigos ni proyectiles', () => {
  const j = vacia({ nivel: 6 });
  recoger(j, 'C');
  const p = j.jugador, cerca = nuevoPremio(j, p.x + 50, p.y - 20, 'P', 'prueba'), lejos = nuevoPremio(j, p.x - 100, 40, 'E', 'prueba');
  j.premios.push(cerca, lejos);
  const e = blanco(j, p.x + 30, p.y - 30, 'caza'), b = emitirEnemigo(j, p.x - 40, p.y - 40, 0, 0, 'circular');
  const ex = e.x, bx = b.x;
  paso(j, QUIETO);
  assert.equal(cerca.estado, 'atraccion');
  assert.notEqual(lejos.estado, 'atraccion');
  pasos(j, 30);
  assert.equal(cerca.estado, 'recogido');
  assert.equal(j.potencia, 2);
  assert.equal(e.x, ex); assert.equal(b.x, bx);
});

test('premio sorpresa: solo entrega premios habilitados y elegibles, nunca otro sorpresa, con el generador de la simulación', () => {
  const vistos = new Set(), j = vacia({ nivel: 16, premios: { ampliados: true, deshabilitar: ['B'] } });
  j.dios = true;
  for (let i = 0; i < 400; i++) {
    recoger(j, '?');
    const sorpresa = j.sucesos.filter(x => x.tipo === 'sorpresa').at(-1);
    assert.ok(sorpresa && sorpresa.t === j.t && sorpresa.id !== '?' && sorpresa.id !== 'B', sorpresa?.id);
    vistos.add(sorpresa.id);
  }
  assert.ok(vistos.size >= 8, [...vistos].join());
  // En el nivel 1 solo hay originales, escudo y disparo rápido.
  for (let s = 1; s <= 50; s++) {
    const j = crearJuego({ nivel: 1, semilla: s, premios: AMPLIADOS }); j.mapa.eventos = [];
    recoger(j, '?');
    assert.ok(['P', 'E', 'R', 'V', 'S', 'F'].includes(j.sucesos.find(x => x.tipo === 'sorpresa').id));
  }
});

test('superpoder LH: superarma 5 s, sin invulnerabilidad, sin acumulación y como mucho uno por nivel', () => {
  const j = vacia({ nivel: 16 });
  recoger(j, 'LH');
  assert.equal(j.jugador.super, 300);
  const p0 = j.puntos;
  recoger(j, 'LH');
  assert.equal(j.puntos - p0, 700, 'no acumulable: 500 puntos + los 200 del premio');
  assert.equal(elegible(j.configPremios, 'LH', 16, j), false, 'uno por nivel');
  balaContra(j); pasos(j, 2);
  assert.ok(j.jugador.muerto > 0, 'no da invulnerabilidad');
  assert.equal(j.activos.length, 0, 'al morir se pierden los efectos temporales');
});

test('políticas de acumulación: renovar, extender, intensidad, sustituir, exclusión y no acumulable (con premios de prueba en el registro)', () => {
  // Premios agregados solo al registro: el bucle principal no cambia.
  Object.assign(PREMIOS, {
    Z1: { id: 'Z1', nombre: 'Prueba extender', categoria: 'especial', letra: 'Z', color: '#fff', rareza: 'comun', peso: 1, nivelMin: 99, duracion: 100, acumulacion: 'extender', maxDuracion: 250, efecto: { modificadores: { velJugador: 1.1 } } },
    Z2: { id: 'Z2', nombre: 'Prueba intensidad', categoria: 'especial', letra: 'Z', color: '#fff', rareza: 'comun', peso: 1, nivelMin: 99, duracion: 100, intensidad: 1, maxAcumulable: 3, acumulacion: 'intensidad', efecto: { modificadores: { cadencia: 1.2 }, escalar: { cadencia: n => 1 + 0.2 * n } } },
    Z3: { id: 'Z3', nombre: 'Prueba sustituir', categoria: 'armaTemporal', letra: 'Z', color: '#fff', rareza: 'comun', peso: 1, nivelMin: 99, duracion: 100, acumulacion: 'sustituir', grupo: 'armaPrincipal', efecto: { modificadores: { armaPrincipal: 'plasma' } } },
    Z4: { id: 'Z4', nombre: 'Prueba exclusión', categoria: 'especial', letra: 'Z', color: '#fff', rareza: 'comun', peso: 1, nivelMin: 99, duracion: 100, acumulacion: 'exclusion', excluye: ['T'], efecto: { modificadores: { iman: 30 } } },
  });
  try {
    const j = vacia({ nivel: 16 });
    assert.equal(aplicarPremio(j, 'Z1'), 'nuevo'); paso(j, QUIETO);
    assert.equal(aplicarPremio(j, 'Z1'), 'extendido'); assert.equal(activo(j, 'Z1').restante, 199);
    assert.equal(aplicarPremio(j, 'Z1'), 'extendido'); assert.equal(activo(j, 'Z1').restante, 250, 'tope');
    aplicarPremio(j, 'Z2'); aplicarPremio(j, 'Z2'); aplicarPremio(j, 'Z2'); aplicarPremio(j, 'Z2');
    assert.equal(activo(j, 'Z2').intensidad, 3); assert.ok(Math.abs(j.mods.cadencia - 1.6) < 1e-9);
    aplicarPremio(j, 'L'); assert.equal(aplicarPremio(j, 'Z3'), 'sustituido');
    assert.equal(activo(j, 'L'), null); assert.equal(j.mods.armaPrincipal, 'plasma');
    assert.equal(aplicarPremio(j, 'L'), 'sustituido'); assert.equal(j.mods.armaPrincipal, 'laser');
    aplicarPremio(j, 'T'); assert.equal(aplicarPremio(j, 'Z4'), 'rechazado', 'exclusión mutua con el tiempo lento');
    assert.equal(aplicarPremio(j, 'LH'), 'nuevo'); assert.equal(aplicarPremio(j, 'LH'), 'rechazado');
    assert.equal(aplicarPremio(j, 'S'), 'nuevo'); assert.equal(aplicarPremio(j, 'S'), 'renovado');
    // Todo expira y los modificadores vuelven a los neutros (derivados, no restaurados).
    pasos(j, 700);
    assert.equal(j.activos.length, 0);
    assert.deepEqual(j.mods, modsNeutros());
  } finally { for (const k of ['Z1', 'Z2', 'Z3', 'Z4']) delete PREMIOS[k]; }
});

test('tiempo de los efectos: corre solo en juego activo (no en pausa ni entre niveles); al morir se pierden; pasan al nivel siguiente', () => {
  const j = vacia({ nivel: 6 });
  recoger(j, 'D');
  const r0 = activo(j, 'D').restante;
  // Pausa: el juego no llama a paso → no corre nada (no hay temporizadores propios).
  assert.equal(activo(j, 'D').restante, r0);
  pasos(j, 10);
  assert.equal(activo(j, 'D').restante, r0 - 10);
  // Transición de nivel completo: 220 pasos que no descuentan.
  j.fase = 'completo'; j.faseT = 0;
  const r1 = activo(j, 'D').restante;
  pasos(j, 220);
  assert.equal(j.nivel, 7);
  assert.equal(activo(j, 'D').restante, r1, 'la transición no consume el efecto');
  // Muerte: se pierden los temporales; potencia y escoltas siguen las reglas de la 1.0.
  recoger(j, 'S'); j.potencia = 3; ponerEscoltas(j, 2);
  j.activos.find(a => a.id === 'S').restante = 1; paso(j, QUIETO);
  j.jugador.inv = 0; balaContra(j); pasos(j, 2);
  assert.ok(j.jugador.muerto > 0);
  assert.equal(j.activos.length, 0);
  assert.equal(j.potencia, 2);
  assert.equal(escoltasActivas(j).length, 0);
  // Reinicio de partida: todo limpio.
  const k = crearJuego({ nivel: 6, semilla: 1, premios: AMPLIADOS });
  assert.equal(k.activos.length, 0); assert.deepEqual(k.mods, modsNeutros());
});

test('probabilidades: 100.000 selecciones por rareza coinciden con la tabla configurada (semillas controladas)', () => {
  for (const nivel of [1, 6, 11, 16, 20]) {
    const C = configPremios(AMPLIADOS), esperado = probabilidades(C, nivel), N = 100000, cuenta = {};
    const rng = azar(1234 + nivel);
    for (let i = 0; i < N; i++) { const id = elegirPorRareza(rng, C, nivel); cuenta[id] = (cuenta[id] ?? 0) + 1; }
    const suma = Object.values(esperado).reduce((a, b) => a + b, 0);
    assert.ok(Math.abs(suma - 1) < 1e-9, 'pesos normalizados');
    for (const [id, p] of Object.entries(esperado)) {
      const obs = (cuenta[id] ?? 0) / N, sigma = Math.sqrt((p * (1 - p)) / N);
      assert.ok(Math.abs(obs - p) < 5 * sigma + 1e-4, `nivel ${nivel}, ${id}: observado ${obs.toFixed(4)}, esperado ${p.toFixed(4)}`);
    }
    for (const id of Object.keys(cuenta)) assert.ok(esperado[id] > 0, `${id} no debería salir en el nivel ${nivel}`);
  }
  // Rarezas: en el nivel 20 (todas con premios) la proporción es 55/25/13/6/1.
  const C = configPremios(AMPLIADOS), rng = azar(77), N = 100000, porRareza = {};
  for (let i = 0; i < N; i++) { const r = PREMIOS[elegirPorRareza(rng, C, 20)].rareza; porRareza[r] = (porRareza[r] ?? 0) + 1; }
  for (const r of ORDEN_RAREZAS) assert.ok(Math.abs(porRareza[r] / N - RAREZAS[r].peso / 100) < 0.005, `${r}: ${porRareza[r] / N}`);
  // Configurable: pesos cambiados.
  const C2 = configPremios({ ampliados: true, rarezas: { legendario: 0 } });
  assert.equal(probabilidades(C2, 20).LH, undefined);
});

test('aparición: la probabilidad de soltar un premio va aparte del tipo; la secuencia de las escuadrillas rojas no cambia', () => {
  // Tipo por origen con la tabla original: P/E/R por igual (100.000 tiradas).
  const j = crearJuego({ nivel: 3, semilla: 9 }), c = { P: 0, E: 0, R: 0 };
  for (let i = 0; i < 100000; i++) c[tipoDe(j, 'bombardero')]++;
  for (const k of 'PER') assert.ok(Math.abs(c[k] / 100000 - 1 / 3) < 0.006, k);
  const k = crearJuego({ nivel: 3, semilla: 9, premios: AMPLIADOS });
  assert.deepEqual(Array.from({ length: 8 }, () => tipoDe(k, 'escuadraRoja')), ['P', 'E', 'P', 'R', 'P', 'E', 'P', 'R']);
  // Orígenes nuevos con probabilidad 0 en la campaña: no gastan números del generador.
  const a = crearJuego({ nivel: 3, semilla: 9 }), r0 = a.rng(), b = crearJuego({ nivel: 3, semilla: 9 });
  assert.equal(tirarPremio(b, 'elite'), null); assert.equal(tirarPremio(b, 'nivel'), null);
  assert.equal(b.rng(), r0);
  // Tablas por nivel y por capítulo.
  const t = crearJuego({ nivel: 7, semilla: 1, premios: { ampliados: true, porCapitulo: { 2: { bombardero: { tabla: ['M'] } } } } });
  assert.equal(tipoDe(t, 'bombardero'), 'M');
  // Distribución progresiva: niveles 1–5 escudo y disparo rápido; 6–10 misiles, imán y doble; 11–15 láser, bomba e hipervelocidad; 16–20 el resto.
  const C = configPremios(AMPLIADOS), en = n => Object.keys(probabilidades(C, n)).sort().join();
  assert.equal(en(1), ['E', 'F', 'P', 'R', 'S', 'V'].sort().join());
  assert.equal(en(6), ['C', 'D', 'E', 'F', 'M', 'P', 'R', 'S', 'V'].sort().join());
  assert.equal(en(11), ['B', 'C', 'D', 'E', 'F', 'H', 'L', 'M', 'P', 'R', 'S', 'V'].sort().join());
  assert.equal(en(16).split(',').length, 16);
  // Configurable: adelantar el láser al nivel 1.
  assert.ok(probabilidades(configPremios({ ampliados: true, nivelMin: { L: 1 } }), 1).L > 0);
});

test('determinismo: misma semilla y entradas → mismos premios, posiciones, recompensas, duraciones y puntos (premios ampliados)', () => {
  const jugar = () => {
    const j = crearJuego({ nivel: 16, semilla: 42, premios: AMPLIADOS }), log = [];
    for (let i = 0; i < 9000 && j.fase === 'jugando' && j.nivel === 16; i++) {
      paso(j, pilotoInvulnerable(j));
      if (i % 500 === 250) j.premios.push(nuevoPremio(j, j.jugador.x, j.jugador.y, '?', 'prueba')); // recompensas al azar (generador de la simulación)
      for (const s of j.sucesos) if (s.t === j.t) log.push(`${s.t}:${s.tipo}:${s.id}:${s.x.toFixed(6)},${s.y.toFixed(6)}`);
      if (i % 100 === 0) log.push(`${j.puntos}|${j.activos.map(a => a.id + a.restante).join()}`);
    }
    return log.join('\n');
  };
  const a = jugar(), b = jugar();
  assert.equal(a, b);
  assert.ok(a.includes(':recogido:') && a.includes(':sorpresa:') && a.includes(':generado:'), 'hubo premios generados, recogidos y sorpresas');
});

test('rendimiento y memoria: 20 niveles con premios ampliados sin fugas de efectos, sucesos ni premios', () => {
  const t0 = performance.now();
  let max = { activos: 0, sucesos: 0, premios: 0 }, recogidos = 0;
  for (let n = 1; n <= ULTIMO_NIVEL; n++) {
    const j = crearJuego({ nivel: n, semilla: n, premios: AMPLIADOS });
    for (let i = 0; i < 6000 && j.nivel === n && j.fase !== 'fin'; i++) {
      paso(j, n % 2 ? pilotoInvulnerable(j) : pilotoBasico(j));
      // Cada tanto, un premio al azar del registro sobre el jugador (estrés del gestor).
      if (i % 97 === 0 && j.fase === 'jugando') j.premios.push(nuevoPremio(j, j.jugador.x, j.jugador.y, NUEVOS[i % NUEVOS.length], 'prueba'));
      recogidos += j.sucesos.filter(s => s.t === j.t && s.tipo === 'recogido').length;
      max = { activos: Math.max(max.activos, j.activos.length), sucesos: Math.max(max.sucesos, j.sucesos.length), premios: Math.max(max.premios, j.premios.length) };
    }
    // Sin duplicados de efectos activos.
    assert.equal(new Set(j.activos.map(a => a.id)).size, j.activos.length);
  }
  const ms = performance.now() - t0;
  assert.ok(recogidos > 500, `recogidos: ${recogidos}`);
  assert.ok(max.activos <= NUEVOS.length, `activos: ${max.activos}`);
  assert.ok(max.sucesos < 200, `sucesos guardados: ${max.sucesos}`);
  assert.ok(max.premios < 40, `premios en pantalla: ${max.premios}`);
  console.log(`   20 niveles con premios ampliados: ${ms.toFixed(0)} ms, ${recogidos} recogidos, máximo ${max.activos} efectos activos, ${max.sucesos} sucesos guardados`);
});
