// Pruebas de la etapa 6: registro de armas, motor de proyectiles, patrones y rendimiento de la simulación (sin navegador): node --test pruebas/
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { crearJuego, paso, crearEnemigo, ponerEscoltas, DURACION_RIZO } from '../ui/piloto/mundo.js';
import { ARMAS, PROYECTILES, PATRONES, PATRONES_PEDIDOS, POTENCIAS, COLORES, gruposDe, huecoMinimo } from '../ui/piloto/armas.js';
import { lanzarPatron, emitirEnemigo, contar } from '../ui/piloto/proyectiles.js';
import { ULTIMO_NIVEL, ANCHO } from '../ui/piloto/constantes.js';
import { pilotoInvulnerable } from './pilotos.js';

const QUIETO = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };
const FUEGO = { ...QUIETO, fuego: true };
/** Partida sin oleadas (para poner a mano lo que haga falta). */
const vacia = (armas = {}, nivel = 1) => { const j = crearJuego({ nivel, semilla: 1, armas }); j.mapa.eventos = []; j.idxEvento = 0; j.cartelT = 0; j.jugador.inv = 0; return j; };
/** Blanco quieto que no dispara. */
const blanco = (j, x, y, tipo = 'pesado', hp) => { const e = crearEnemigo(j, tipo, { x, y, ruta: 'quieto', fase: 0 }); e.fuegoT = 1e9; if (hp) e.hp = e.hpMax = hp; return e; };

test('registro: las 10 armas del jugador con todos los campos del pedido', () => {
  const ids = ['simple', 'doble', 'triple', 'canon', 'abanico', 'plasma', 'laser', 'misiles', 'pulsos', 'superarma'];
  assert.deepEqual(Object.keys(ARMAS).sort(), [...ids].sort());
  const campos = ['id', 'nombre', 'categoria', 'propietario', 'proyectil', 'dano', 'vel', 'cadencia', 'recarga', 'cantidad', 'dispersion', 'alcance', 'duracion', 'penetracion', 'sprite', 'animacion', 'caja', 'impacto', 'fogonazo', 'sonido', 'desbloqueo', 'bocas'];
  for (const A of Object.values(ARMAS)) {
    for (const c of campos) assert.ok(A[c] !== undefined, `${A.id}.${c}`);
    assert.ok(PROYECTILES[A.proyectil], A.id);
    assert.equal(A.bocas.length, A.cantidad, `${A.id}: una boca por proyectil`);
  }
});

test('registro: 11 familias enemigas y 7 aliadas, con colores de su bando y cajas propias (no las del dibujo)', () => {
  const enemigas = Object.values(PROYECTILES).filter(p => p.propietario === 'enemigo');
  assert.equal(enemigas.length, 11);
  const aliados = ['amarillo', 'dorado', 'verde', 'celeste', 'blanco', 'violetaAliado'], enemigos = ['rojo', 'naranja', 'violeta', 'magenta'];
  for (const p of Object.values(PROYECTILES)) {
    assert.ok(COLORES[p.color], p.nombre);
    assert.ok((p.propietario === 'aliado' ? aliados : enemigos).includes(p.color), `${p.nombre}: color de su bando`);
    assert.ok(p.caja.w > 0 && p.caja.w <= 12, `${p.nombre}: caja chica`);
  }
  // Las formas enemigas no repiten las aliadas (no se distinguen solo por color).
  const formasA = new Set(Object.values(PROYECTILES).filter(p => p.propietario === 'aliado').map(p => p.forma));
  for (const p of enemigas) if (!['haz', 'misil', 'onda'].includes(p.forma)) assert.ok(!formasA.has(p.forma), `${p.nombre}: forma propia`);
});

test('los cuatro niveles de potencia originales disparan exactamente las balas de la 1.0', () => {
  const v10 = { 1: [[0, 0]], 2: [[-3, 0], [3, 0]], 3: [[-3, 0], [3, 0], [-5, -0.2], [5, 0.2]], 4: [[-4, 0], [0, 0], [4, 0], [-6, -0.22], [6, 0.22]] };
  for (let n = 1; n <= 4; n++) {
    const j = vacia();
    j.potencia = n;
    const { x, y } = j.jugador;
    paso(j, FUEGO);
    const esperado = v10[n].map(([dx, a]) => ({ x: x + dx + Math.sin(a) * 5, y: y - 8 - Math.cos(a) * 5 }));
    assert.deepEqual(j.balas.map(b => ({ x: b.x, y: b.y })), esperado, `potencia ${n}`);
    assert.ok(j.balas.every(b => b.tipo === 'ametralladora' && b.dano === 1));
  }
});

test('configuración ampliada: ocho niveles, P sube hasta 8 y después da puntos; la original sigue en 4', () => {
  assert.equal(POTENCIAS.ampliada.length, 8);
  for (const [config, max] of [['original', 4], ['ampliada', 8]]) {
    const j = vacia({ potencia: config });
    for (let i = 0; i < 10; i++) { j.premios.push({ x: j.jugador.x, y: j.jugador.y, tipo: 'P', t: 0 }); paso(j, QUIETO); }
    assert.equal(j.potencia, max, config);
  }
  const cuantos = n => { const j = vacia({ potencia: 'ampliada' }); j.potencia = n; paso(j, FUEGO); return [j.balas.length, [...new Set(j.balas.map(b => b.tipo))].join()]; };
  assert.deepEqual([1, 2, 3, 4, 5, 6, 7, 8].map(cuantos), [[1, 'ametralladora'], [2, 'ametralladora'], [3, 'ametralladora'], [5, 'ametralladora'], [5, 'ametralladora'], [2, 'plasma'], [3, 'plasma'], [5, 'plasma,misil']]);
});

test('cada arma del registro dispara (configuración de desarrollo) y las escoltas siguen con la ametralladora', () => {
  for (const id of Object.keys(ARMAS)) {
    if (id === 'superarma') continue;
    const j = vacia({ arma: id });
    ponerEscoltas(j, 2);
    for (let i = 0; i < 20; i++) paso(j, FUEGO);
    const propios = j.balas.filter(b => b.tipo === ARMAS[id].proyectil);
    assert.ok(propios.length > 0, id);
    assert.ok(j.balas.some(b => b.tipo === 'ametralladora' && Math.abs(b.x - (j.jugador.x - 15)) < 1), `${id}: escoltas`);
  }
});

test('daño: el cañón pesado derriba de un golpe a un caza pesado (vida 4); la ametralladora necesita 4', () => {
  for (const [arma, golpes] of [['canon', 1], ['simple', 4]]) {
    const j = vacia({ arma }), e = blanco(j, j.jugador.x, 150);
    let disparos = 0;
    for (let i = 0; i < 600 && j.enemigos.includes(e); i++) { paso(j, FUEGO); if (j.eventos.includes('disparo')) disparos++; }
    assert.ok(!j.enemigos.includes(e), arma);
    assert.ok(disparos >= golpes && disparos <= golpes + 3, `${arma}: ${disparos} disparos`);
    assert.equal(j.puntos, 400, `${arma}: los puntos una sola vez`);
  }
});

test('penetración: el pulso atraviesa hasta 3 blancos y pega UNA vez a cada uno', () => {
  const j = vacia({ arma: 'pulsos' });
  const es = [130, 100, 70, 40].map(y => blanco(j, j.jugador.x, y, 'elite', 50));
  paso(j, FUEGO);
  for (let i = 0; i < 120; i++) paso(j, QUIETO);
  assert.deepEqual(es.map(e => e.hpMax - e.hp), [1, 1, 1, 0]);
});

test('barrido: un proyectil rápido no salta por encima de una caja chica', () => {
  const j = vacia();
  j.jugador.x = 120; j.jugador.y = 200;
  // Bala rápida que en un paso pasa de 8 px arriba a 8 px abajo del avión: sin barrido no lo tocaría nunca.
  const b = emitirEnemigo(j, 120, 192, Math.PI / 2, 16, 'rapida');
  b.px = 120; b.py = 192;
  paso(j, QUIETO);
  assert.equal(j.vidas, 2);
});

test('láser del jugador: carga sin daño, después daña por pasos de simulación (no por cuadros) y se recarga', () => {
  const j = vacia({ arma: 'laser' });
  const e = blanco(j, j.jugador.x, 120, 'elite', 99);
  const L = PROYECTILES.laser.haz;
  paso(j, FUEGO);
  for (let i = 0; i < L.carga - 2; i++) paso(j, FUEGO);
  assert.equal(e.hp, 99, 'durante la carga no hay daño');
  for (let i = 0; i < ARMAS.laser.duracion + 10; i++) paso(j, FUEGO);
  assert.equal(99 - e.hp, Math.ceil(ARMAS.laser.duracion / L.toque), 'un toque cada `toque` pasos');
  assert.equal(j.balas.filter(b => b.tipo === 'laser').length, 0, 'el haz se apaga');
  assert.ok(j.jugador.recargaHaz > 0, 'y empieza la recarga');
});

test('láser enemigo: siempre avisa antes (sin daño) y después daña; se puede esquivar moviéndose durante el aviso', () => {
  const j = vacia();
  j.jugador.x = 120;
  lanzarPatron(j, 'laser', { x: 120, y: 30 });
  for (let i = 0; i < PROYECTILES.laserEnemigo.haz.carga - 1; i++) paso(j, QUIETO);
  assert.equal(j.vidas, 3, 'durante el aviso no daña');
  assert.ok(PROYECTILES.laserEnemigo.haz.carga >= 30, 'aviso de medio segundo o más');
  paso(j, QUIETO); paso(j, QUIETO);
  assert.equal(j.vidas, 2, 'activo, daña');
  const k = vacia();
  k.jugador.x = 120;
  lanzarPatron(k, 'laser', { x: 120, y: 30 });
  for (let i = 0; i < 100; i++) paso(k, { ...QUIETO, der: i < 20 });
  assert.equal(k.vidas, 3, 'esquivado');
});

test('misiles guiados: eligen blanco en forma determinista, giran limitado y se terminan', () => {
  const correr = () => {
    const j = vacia({ arma: 'misiles' });
    const a = blanco(j, 40, 80, 'elite', 99), b = blanco(j, 200, 60, 'elite', 99);
    paso(j, FUEGO);
    for (let i = 0; i < 200; i++) paso(j, QUIETO);
    return [a.hp, b.hp];
  };
  const r = correr();
  assert.deepEqual(r, correr());
  assert.ok(r[0] < 99 && r[1] < 99, 'cada misil fue a su lado');
  const j = vacia({ arma: 'misiles' });
  paso(j, FUEGO);
  for (let i = 0; i < PROYECTILES.misil.vida + 2; i++) paso(j, QUIETO);
  assert.equal(j.balas.filter(b => b.tipo === 'misil').length, 0, 'sin blancos, desaparecen');
});

test('misil perseguidor: más lento que el avión, persigue un tiempo limitado y pierde el blanco con el rizo', () => {
  assert.ok(PROYECTILES.perseguidor.vel < 1.7, 'más lento que el jugador (1,7 px/paso)');
  const j = vacia();
  j.jugador.x = 120; j.jugador.y = 280;
  const m = emitirEnemigo(j, 120, 40, Math.PI / 2, PROYECTILES.perseguidor.vel, 'perseguidor');
  let pasos = 0;
  while (j.balasEnemigas.includes(m) && pasos < 400) { paso(j, { ...QUIETO, izq: pasos % 160 < 80, der: pasos % 160 >= 80 }); pasos++; }
  assert.equal(j.vidas, 3, 'moviéndose se esquiva');
  assert.ok(pasos <= PROYECTILES.perseguidor.vida + 1, 'no persigue para siempre');
  const k = vacia();
  k.rizos = 1; k.jugador.y = 280;
  const n = emitirEnemigo(k, k.jugador.x, 200, Math.PI / 2, 1.25, 'perseguidor');
  paso(k, { ...QUIETO, rizo: true });
  paso(k, QUIETO);
  assert.equal(n.estado, 'perdido');
});

test('mina destructible (2 impactos) y proyectil fragmentado que se parte en 8', () => {
  const j = vacia();
  const mina = emitirEnemigo(j, j.jugador.x, 120, Math.PI / 2, 0.45, 'mina');
  let impactos = 0;
  for (let i = 0; i < 200 && j.balasEnemigas.includes(mina); i++) { const hp = mina.hp; paso(j, { ...FUEGO, izq: mina.x < j.jugador.x - 1, der: mina.x > j.jugador.x + 1 }); if (mina.hp < hp || !mina.vivo) impactos++; }
  assert.equal(impactos, 2, 'dos impactos');
  assert.ok(!j.balasEnemigas.includes(mina));
  assert.equal(j.vidas, 3);
  const k = vacia();
  k.jugador.x = 20;
  emitirEnemigo(k, 120, 100, Math.PI / 2, 1.2, 'fragmentada');
  for (let i = 0; i < PROYECTILES.fragmentada.fragmenta.en; i++) paso(k, QUIETO);
  assert.equal(k.balasEnemigas.filter(b => b.tipo === 'circular').length, 8);
});

test('patrones: los 14 del pedido existen, emiten y dejan huecos (sin situaciones inevitables)', () => {
  for (const nombre of PATRONES_PEDIDOS) {
    assert.ok(PATRONES[nombre], nombre);
    const j = vacia();
    j.jugador.x = 120; j.jugador.y = 280;
    const angs = [];
    const orig = { x: 120, y: 40 };
    const r = PATRONES[nombre](orig, { ang: Math.PI / 2 }, (x, y, a) => angs.push(a));
    if (r?.pasos) for (let k = 0; k < r.pasos; k++) r.paso(k, { ang: Math.PI / 2, emitir: (x, y, a) => angs.push(a), apuntar: () => Math.PI / 2 });
    assert.ok(angs.length > 0, `${nombre} emite`);
    if (!r?.pasos) assert.ok(huecoMinimo(angs, 60) >= 8 || angs.length === 1 || nombre === 'doble', `${nombre}: hueco ${huecoMinimo(angs, 60)}`);
    lanzarPatron(j, nombre, orig);
    for (let i = 0; i < 200; i++) paso(j, QUIETO);
    assert.equal(j.proy.programas.length, 0, `${nombre}: el programa termina`);
  }
});

test('las balas de los patrones respetan el tope de proyectiles enemigos', () => {
  const j = vacia();
  j.dios = true;
  for (let i = 0; i < 40; i++) lanzarPatron(j, 'circular', { x: 120, y: 100 }, { n: 16 });
  assert.equal(j.balasEnemigas.length, 220);
});

test('el rizo no dispara, la pausa no mueve nada (sin pasos) y la invulnerabilidad deja pasar las balas', () => {
  const j = vacia({ arma: 'canon' });
  j.rizos = 1;
  paso(j, { ...FUEGO, rizo: true });
  assert.equal(j.balas.length, 0);
  for (let i = 0; i < DURACION_RIZO; i++) paso(j, FUEGO);
  assert.ok(j.balas.length > 0, 'después del rizo vuelve a disparar');
  const k = vacia();
  k.jugador.inv = 50;
  const b = emitirEnemigo(k, k.jugador.x, k.jugador.y, 0, 0, 'circular');
  paso(k, QUIETO);
  assert.equal(k.vidas, 3);
  assert.ok(k.balasEnemigas.includes(b), 'la bala sigue');
});

test('superarma: solo con la configuración de desarrollo, gasta una carga, dura lo configurado y pega a todos una vez por onda', () => {
  const sin = vacia();
  sin.cargasSuper = 1;
  paso(sin, { ...QUIETO, especial: true });
  assert.equal(sin.jugador.super, 0);
  const j = vacia({ superarma: true, cargasSuper: 1 });
  const es = [60, 100, 140].map(x => blanco(j, x, 120, 'elite', 99));
  paso(j, { ...QUIETO, especial: true });
  assert.equal(j.cargasSuper, 0);
  assert.equal(j.jugador.super, ARMAS.superarma.duracion - 1);
  for (let i = 0; i < ARMAS.superarma.duracion + 100; i++) paso(j, QUIETO);
  assert.equal(j.jugador.super, 0);
  assert.ok(es.every(e => e.hp < 99), 'la onda alcanza a todos');
});

test('pool: miles de proyectiles creados y quitados no hacen crecer la memoria (se reciclan)', () => {
  const j = vacia({ arma: 'abanico', maxBalasEnemigas: 1000 });
  j.dios = true;
  for (let i = 0; i < 6000; i++) {
    if (i % 30 === 0) lanzarPatron(j, 'circular', { x: 120, y: 160 }, { n: 24 });
    paso(j, FUEGO);
  }
  const c = contar(j);
  assert.ok(c.reciclados > c.creados * 10, `reciclados ${c.reciclados}, creados ${c.creados}`);
  assert.ok(c.creados < 600, `objetos creados ${c.creados}`);
});

test('determinismo con la configuración ampliada y armas de desarrollo', () => {
  for (const armas of [{ potencia: 'ampliada' }, { arma: 'misiles' }, { arma: 'laser' }, { arma: 'pulsos' }]) {
    const correr = () => { const j = crearJuego({ nivel: 6, semilla: 5, armas }); j.potencia = 8; for (let i = 0; i < 2500; i++) paso(j, { ...FUEGO, izq: i % 300 < 150, der: i % 300 >= 150 }); return [j.puntos, j.vidas, j.stats.derribados, j.balas.length, j.balasEnemigas.length]; };
    assert.deepEqual(correr(), correr(), JSON.stringify(armas));
  }
});

test('los 20 niveles se terminan con la configuración ampliada (piloto invulnerable, potencia 8)', () => {
  for (let n = 1; n <= ULTIMO_NIVEL; n++) {
    const j = crearJuego({ nivel: n, semilla: 2, armas: { potencia: 'ampliada' } });
    for (let i = 0; i < 30000 && j.nivel === n && j.fase !== 'completo' && j.fase !== 'victoria'; i++) { paso(j, pilotoInvulnerable(j)); j.potencia = 8; }
    assert.ok(j.fase === 'completo' || j.fase === 'victoria', `nivel ${n}: ${j.fase}`);
  }
});

test('gruposDe: el arma forzada reemplaza al nivel de potencia; sin ella, la tabla de la configuración', () => {
  assert.equal(gruposDe({ potencia: 'original' }, 9).length, 1);
  assert.equal(gruposDe({ potencia: 'ampliada' }, 8).length, 2);
  assert.deepEqual(gruposDe({ potencia: 'original', arma: 'canon' }, 3), [{ arma: 'canon' }]);
  assert.ok(ARMAS.abanico.bocas.every(b => Math.abs(b.ang) <= ARMAS.abanico.dispersion / 2 + 1e-9));
  assert.ok(ANCHO > 0);
});
