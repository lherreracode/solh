// Pruebas de la etapa 7: motor de efectos visuales (sin navegador): node --test pruebas/
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { crearEfectos, PERFILES_GRAFICOS, EMISORES, T } from '../ui/piloto/efectos.js';
import { claseExplosion } from '../ui/piloto/dibujo.js';
import { crearJuego, paso } from '../ui/piloto/mundo.js';
import { huella } from './huella.mjs';
import { pilotoInvulnerable, pilotoEvasivo } from './pilotos.js';
import { ULTIMO_NIVEL } from '../ui/piloto/constantes.js';

/** Contexto de Canvas falso: acepta cualquier llamada y propiedad (el motor solo dibuja). */
const ctxFalso = () => new Proxy({}, { get: (o, k) => (k in o ? o[k] : () => {}), set: (o, k, v) => { o[k] = v; return true; } });
/** Hoja de efectos con la definición real (animations.json) y lienzos falsos del tamaño de su celda. */
const DEF = JSON.parse(readFileSync(new URL('../ui/piloto/sprites/effects/animations.json', import.meta.url)));
const hoja = { def: DEF, lienzo: anim => ({ width: DEF.animaciones[anim].celda, height: DEF.animaciones[anim].celda }) };
const crear = (perfil = 'alto', o = {}) => crearEfectos(perfil, { hoja, ...o });

/** Lo que hace el pintor con los efectos en cada paso, sin canvas: explosiones nuevas, impactos, avance y dibujo. */
function consumir(j, P, vistas, ctx) {
  for (const x of j.explosiones) if (!vistas.has(x)) { vistas.add(x); P.explotar(claseExplosion(x), x.x, x.y, { terreno: 'agua' }); }
  for (const m of j.impactos) if (m.t === 0) P.impacto(m.x, m.y, m.tipo, m.blanco);
  P.avanzar(1, 0.3);
  for (const c of ['suelo', 'aire']) P.dibujar(ctx, 2, c);
}

test('la hoja de efectos tiene las animaciones que usan las recetas, con cuadros y pasos', () => {
  const usadas = new Set(Object.values(EMISORES).map(e => e.sprite).filter(Boolean));
  for (const n of ['chica', 'mediana', 'grande', 'bombardero', 'especialAzul', 'especialVioleta', 'impactoEnergia', 'impactoChico', 'impactoMetal', 'destellos', 'escudo', ...usadas]) {
    const a = DEF.animaciones[n];
    assert.ok(a, n);
    assert.ok(a.cuadros > 0 && a.pasosPorCuadro > 0 && a.archivo && a.celda, n);
  }
});

test('explosiones diferenciadas por entidad (chica, mediana, grande, bombardero, submarina, jefe)', () => {
  const c = (entidad, extra = {}) => claseExplosion({ entidad, clase: 'derribo', grande: false, ...extra });
  assert.equal(c('caza'), 'chica');
  assert.equal(c('interceptor'), 'chica');
  assert.equal(c('pesado'), 'mediana');
  assert.equal(c('tanqueLigero'), 'mediana');
  assert.equal(c('lancha'), 'mediana');
  assert.equal(c('destructor'), 'grande');
  assert.equal(c('crucero'), 'grande');
  assert.equal(c('bunker'), 'grande');
  assert.equal(c('submarino'), 'submarina');
  for (const b of ['bombardero', 'bpesado', 'bnaval', 'bfortaleza', 'bfantasma', 'btitan']) assert.equal(c(b, { grande: true }), 'bombardero');
  assert.equal(claseExplosion({ clase: 'escolta' }), 'chica');
  assert.equal(claseExplosion({ clase: 'jefeFinal', grande: true }), 'jefeFinal');
  assert.equal(claseExplosion({ clase: 'jefe', grande: true }), 'grande');
});

test('la explosión submarina usa la hoja transparente de burbujas', () => {
  const a = DEF.animaciones.burbujas;
  assert.ok(a);
  assert.equal(a.archivo, 'particles/bubbles.png');
  assert.equal(a.celda, 48);
  assert.equal(a.cuadros, 8);
  assert.ok(a.pasosPorCuadro > 0);
  const bytes = readFileSync(new URL('../ui/piloto/sprites/effects/particles/bubbles.png', import.meta.url));
  assert.equal(bytes.subarray(0, 8).toString('hex'), '89504e470d0a1a0a');
  assert.deepEqual([bytes.readUInt32BE(16), bytes.readUInt32BE(20), bytes[25]], [192, 96, 6], 'hoja de 4×2 celdas RGBA');
  const P = crear('ultra');
  P.explotar('submarina', 100, 120);
  assert.ok([...P.vivasLista()].some(p => p.sprite === 'burbujas'), 'la receta crea la animación de burbujas');
});

test('duraciones dentro de lo pedido: chica 250–450 ms, mediana 450–800 ms, grande 800–1500 ms, jefe 2–4 s', () => {
  const dur = n => DEF.animaciones[n].cuadros * DEF.animaciones[n].pasosPorCuadro * (1000 / 60);
  assert.ok(dur('chica') >= 250 && dur('chica') <= 450, `chica ${dur('chica')}`);
  assert.ok(dur('mediana') >= 450 && dur('mediana') <= 800, `mediana ${dur('mediana')}`);
  assert.ok(dur('grande') >= 800 && dur('grande') <= 1500, `grande ${dur('grande')}`);
  assert.ok(dur('bombardero') >= 800 && dur('bombardero') <= 1500, `bombardero ${dur('bombardero')}`);
  // Jefe: la secuencia de la simulación (130 pasos) más la explosión final y su humo residual.
  // Se mide hasta que termina el último sprite de explosión (las ondas y las secundarias incluidas); el humo residual se disipa después, en menos de 5 s.
  const P = crear('ultra');
  let pasos = 130, fin = 0;
  P.explotar('jefeFinal', 120, 100);
  while (P.vivas && pasos < 600) { P.avanzar(1, 0); pasos++; if ([...P.vivasLista()].some(p => p.sprite) || P.diferidos) fin = pasos; }
  const ms = fin * (1000 / 60), total = pasos * (1000 / 60);
  assert.ok(ms >= 2000 && ms <= 4000, `jefe ${Math.round(ms)} ms`);
  assert.ok(total <= 5000, `humo residual hasta ${Math.round(total)} ms`);
});

test('cada categoría de efecto crea partículas y todas desaparecen (sin acumular emisores ni diferidos)', () => {
  const P = crear('ultra');
  for (const [i, c] of ['chica', 'mediana', 'grande', 'bombardero', 'submarina', 'especial', 'jefeFinal'].entries()) P.explotar(c, 40 + i * 25, 120, { terreno: ['agua', 'tierra', 'arena', null][i % 4], vehiculo: true });
  for (const n of Object.keys(EMISORES)) P.emitir(n, 120, 160);
  for (const t of ['metalico', 'energetico', 'pesado', 'misil', 'laser']) for (const b of ['aeronave', 'vehiculo', 'embarcacion', 'estructura']) P.impacto(100, 100, t, b);
  P.emisor('fuegoLocal', 100, 200, { duracion: 90 });
  assert.ok(P.vivas > 200);
  const tipos = new Set([...P.vivasLista()].map(p => p.tipo));
  for (const t of [T.FUEGO, T.HUMO, T.CHISPA, T.RESTO, T.AGUA, T.SPRITE, T.BURBUJA, T.POLVO, T.ELECTRICA, T.MARCA, T.ONDA, T.ESPUMA]) assert.ok(tipos.has(t), `tipo ${t}`);
  for (let i = 0; i < 700; i++) P.avanzar(1, 0.3);
  assert.deepEqual([P.vivas, P.continuos, P.diferidos, P.luces], [0, 0, 0, 0]);
});

test('presupuesto por perfil: nunca más partículas que el tope; con el pool lleno, lo importante reemplaza a lo decorativo', () => {
  for (const [perfil, D] of Object.entries(PERFILES_GRAFICOS)) {
    const P = crear(perfil);
    for (let i = 0; i < 400; i++) { P.emitir('humoGris', 120, 160); P.avanzar(1, 0); assert.ok(P.vivas <= D.max); }
    assert.equal(P.max, D.max);
    // Pool lleno de humo (prioridad 0): una explosión (prioridad 2) igual aparece.
    while (P.vivas < P.max) P.emitir('humoGris', 120, 160, { vida: [400, 400] });
    P.explotar('chica', 60, 60);
    assert.ok([...P.vivasLista()].some(p => p.sprite === 'chica'), perfil);
    assert.ok(P.estadisticas.reemplazadas > 0);
  }
  assert.deepEqual(Object.values(PERFILES_GRAFICOS).map(p => p.max), [100, 250, 500, 1000]);
});

test('vibración: solo en el dibujo, apagada en el perfil bajo, con la opción desactivada y con efectos reducidos', () => {
  const hay = P => { P.explotar('grande', 120, 120); let max = 0; for (let i = 0; i < 20; i++) { P.avanzar(1, 0); max = Math.max(max, Math.abs(P.sacudida.x) + Math.abs(P.sacudida.y)); } return max; };
  assert.ok(hay(crear('alto')) > 0);
  assert.equal(hay(crear('bajo')), 0);
  assert.equal(hay(crear('alto', { vibracion: false })), 0);
  assert.equal(hay(crear('alto', { reducidos: true })), 0);
  // Intensidades crecientes: chica (sin vibración) < mediana < grande < jefe.
  const pico = c => { const P = crear('ultra'); P.explotar(c, 120, 120); let m = 0; for (let i = 0; i < 6; i++) { P.avanzar(1, 0); m = Math.max(m, Math.hypot(P.sacudida.x, P.sacudida.y)); } return m; };
  const media = c => { let s = 0; for (let k = 0; k < 20; k++) s += pico(c); return s / 20; };
  assert.equal(media('chica'), 0);
  assert.ok(media('mediana') < media('grande') && media('grande') < media('jefeFinal'), [media('mediana'), media('grande'), media('jefeFinal')].join(' '));
});

test('luces: ninguna en el perfil bajo; tope por perfil; más tenues con efectos reducidos', () => {
  const lienzo = () => ({ getContext: () => ({ createRadialGradient: () => ({ addColorStop() {} }), fillRect() {} }) });
  const conLuces = (perfil, o = {}) => { const P = crearEfectos(perfil, { hoja, crearLienzo: lienzo, ...o }); for (let i = 0; i < 40; i++) P.explotar('mediana', i * 5, 100); return P.luces; };
  assert.equal(conLuces('bajo'), 0);
  assert.ok(conLuces('medio') <= PERFILES_GRAFICOS.medio.luces && conLuces('medio') > 0);
  assert.ok(conLuces('ultra') <= PERFILES_GRAFICOS.ultra.luces);
});

test('pausa: sin pasos no se mueve nada ni nace nada (bloqueado); al reanudar sigue', () => {
  const P = crear('alto');
  P.explotar('mediana', 120, 120);
  const antes = [...P.vivasLista()].map(p => [p.x, p.y, p.edad]);
  for (let i = 0; i < 30; i++) P.avanzar(0, 0);
  assert.deepEqual([...P.vivasLista()].map(p => [p.x, p.y, p.edad]), antes);
  P.config.bloqueado = true;
  const n = P.vivas;
  P.humo(100, 100, 5); P.emitir('fuego', 100, 100); P.emisor('fuego', 100, 100);
  assert.equal(P.vivas, n);
  P.config.bloqueado = false;
  P.avanzar(5, 0);
  assert.ok([...P.vivasLista()].some(p => p.edad === 5));
});

test('los efectos de suelo siguen al escenario y lo que sale de la pantalla se quita', () => {
  const P = crear('alto');
  P.emitir('marca', 100, 300);
  const m = [...P.vivasLista()][0];
  P.avanzar(10, 1);
  assert.equal(m.y, 310);
  P.avanzar(60, 1);
  assert.equal(P.vivas, 0, 'la marca salió por abajo');
});

test('efectos acuáticos solo sobre agua y terrestres solo sobre tierra', () => {
  const tipos = terreno => { const P = crear('ultra'); P.explotar('mediana', 120, 120, { terreno }); P.avanzar(30, 0); return new Set([...P.vivasLista()].map(p => p.tipo)); };
  const agua = tipos('agua'), tierra = tipos('tierra'), aire = tipos(null);
  assert.ok(agua.has(T.ESPUMA) && !agua.has(T.POLVO) && !agua.has(T.MARCA));
  assert.ok(tierra.has(T.POLVO) && !tierra.has(T.ESPUMA) && !tierra.has(T.AGUA));
  assert.ok(!aire.has(T.ESPUMA) && !aire.has(T.POLVO));
});

test('determinismo: con cualquier perfil (y efectos reducidos) la partida es idéntica; el motor nunca usa Math.random ni el azar de la partida', () => {
  const real = Math.random;
  const correr = (opciones) => {
    const j = crearJuego({ nivel: 10, semilla: 9 }), vistas = new WeakSet(), ctx = ctxFalso();
    const P = opciones ? crear(opciones.perfil, opciones) : null;
    const rng = j.rng;
    let usos = 0;
    j.rng = () => { usos++; return rng(); };
    for (let i = 0; i < 3000; i++) {
      paso(j, pilotoEvasivo(j));
      if (P) { const u = usos; Math.random = () => { throw new Error('Math.random en efectos'); }; consumir(j, P, vistas, ctx); Math.random = real; assert.equal(usos, u, 'los efectos no tocan el azar de la partida'); }
    }
    return [j.puntos, j.vidas, j.stats.derribados, j.enemigos.length, j.balasEnemigas.length, usos, j.t];
  };
  const base = correr(null);
  for (const perfil of Object.keys(PERFILES_GRAFICOS)) assert.deepEqual(correr({ perfil }), base, perfil);
  assert.deepEqual(correr({ perfil: 'ultra', reducidos: true, vibracion: false }), base);
});

test('huella de la simulación: igual que antes de la etapa 7 en los niveles 1, 5, 10, 15 y 20', () => {
  // Valores de `node pruebas/huella.mjs` antes de la etapa 6 (los mismos después de las etapas 6 y 7).
  const esperado = { 1: 'c6f2a70e9bbff825', 5: '950157e3b2d08936', 10: '8854c66a85a0c22e', 15: 'f0c12afd9457a7a2', 20: '97e5f686108e9e05' };
  for (const [n, h] of Object.entries(esperado)) assert.ok(huella(+n, pilotoInvulnerable).startsWith(h), `nivel ${n}`);
});

test('memoria: una partida larga con efectos no hace crecer el motor (pool fijo, sin emisores ni luces colgados)', () => {
  const P = crear('ultra'), ctx = ctxFalso();
  for (let n = 1; n <= ULTIMO_NIVEL; n += 6) {
    const j = crearJuego({ nivel: n, semilla: 3 }), vistas = new WeakSet();
    for (let i = 0; i < 2500 && j.fase === 'jugando'; i++) { paso(j, pilotoInvulnerable(j)); consumir(j, P, vistas, ctx); }
  }
  for (let i = 0; i < 700; i++) P.avanzar(1, 0);
  assert.deepEqual([P.vivas, P.continuos, P.diferidos, P.luces], [0, 0, 0, 0]);
});

for (const [nombre, cuadros, disparar] of [
  ['explosionJefe', 12, p => p.explotar('jefeFinal', 100, 120)],
  ['explosionSubmarina', 8, p => p.explotar('submarina', 100, 120)],
  ['nubeArena', 8, p => p.explotar('chica', 100, 120, { terreno: 'arena' })],
  ['salpicaduraAgua', 8, p => p.explotar('chica', 100, 120, { terreno: 'agua' })],
  ['descargaElectrica', 6, p => p.impacto(100, 120, 'energetico')],
]) {
  test(`carga y emite los cuadros de ${nombre}`, () => {
    const a = DEF.animaciones[nombre];
    assert.equal(a?.cuadros, cuadros);
    const png = readFileSync(new URL(`../ui/piloto/sprites/effects/${a.archivo}`, import.meta.url));
    assert.deepEqual([png.readUInt32BE(16), png.readUInt32BE(20), png[25]], [a.celda * cuadros, a.celda, 6]);
    const P = crear('ultra');
    disparar(P);
    assert.ok([...P.vivasLista()].some(p => p.sprite === nombre));
    const reserva = crear('ultra', { hoja: null });
    disparar(reserva);
    assert.ok([...reserva.vivasLista()].some(p => !p.sprite));
  });
}
