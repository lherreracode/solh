// Pruebas de la simulación de LH Piloto (sin navegador): node --test pruebas/
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { crearJuego, paso, TIPOS, JEFES, DURACION_RIZO, ponerEscoltas, escoltasActivas } from '../ui/piloto/mundo.js';
import { generarNivel, dificultad, NOMBRES } from '../ui/piloto/niveles.js';
import { ANCHO, ALTO, ULTIMO_NIVEL, VIDA_EXTRA_CADA } from '../ui/piloto/constantes.js';
import { pilotoInvulnerable, pilotoEstatico, pilotoEvasivo, jugarNivel } from './pilotos.js';

const QUIETO = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };
const nada = j => { j.mapa.eventos = []; j.idxEvento = 0; return j; };

test('los 20 niveles existen, con nombre y dificultad creciente', () => {
  assert.equal(NOMBRES.length, ULTIMO_NIVEL);
  let previa = null;
  for (let n = 1; n <= ULTIMO_NIVEL; n++) {
    const d = dificultad(n);
    if (previa) assert.ok(d.bala >= previa.bala && d.cadencia <= previa.cadencia && d.vel >= previa.vel, `nivel ${n}`);
    previa = d;
  }
});

test('la generación de niveles es determinista', () => {
  for (const n of [1, 7, 13, 20]) {
    const a = generarNivel(n), b = generarNivel(n);
    assert.deepEqual(a.eventos, b.eventos);
    assert.deepEqual([...a.celdas.slice(0, 500)], [...b.celdas.slice(0, 500)]);
    assert.ok(a.eventos.length > 10, `nivel ${n} con oleadas`);
  }
});

test('con la misma semilla y las mismas entradas, la partida es idéntica', () => {
  const correr = () => { const j = crearJuego({ nivel: 4, semilla: 77 }); for (let i = 0; i < 3000; i++) paso(j, { ...QUIETO, fuego: true, izq: i % 200 < 100, der: i % 200 >= 100 }); return [j.puntos, j.vidas, j.enemigos.length, j.jugador.x, j.stats.derribados]; };
  assert.deepEqual(correr(), correr());
});

test('el movimiento diagonal está normalizado y el avión no sale de la pantalla', () => {
  const j = nada(crearJuego({ nivel: 1, semilla: 1 }));
  const { x, y } = j.jugador;
  paso(j, { ...QUIETO, der: true });
  const recto = j.jugador.x - x;
  j.jugador.x = x; j.jugador.y = y;
  paso(j, { ...QUIETO, der: true, arr: true });
  const diagonal = Math.hypot(j.jugador.x - x, j.jugador.y - y);
  assert.ok(Math.abs(diagonal - recto) < 1e-9, `${diagonal} vs ${recto}`);
  for (let i = 0; i < 400; i++) paso(j, { ...QUIETO, izq: true, arr: true });
  assert.ok(j.jugador.x >= 0 && j.jugador.y >= 0 && j.jugador.x <= ANCHO && j.jugador.y <= ALTO);
});

test('una bala enemiga mata al jugador; con invulnerabilidad o en el rizo, no', () => {
  const j = nada(crearJuego({ nivel: 1, semilla: 1 }));
  j.jugador.inv = 0;
  const bala = () => j.balasEnemigas.push({ x: j.jugador.x, y: j.jugador.y, vx: 0, vy: 0 });
  j.rizos = 1;
  paso(j, { ...QUIETO, rizo: true });
  assert.equal(j.jugador.rizo, DURACION_RIZO - 0, 'el rizo empieza');
  bala(); paso(j, QUIETO);
  assert.equal(j.vidas, 3, 'en el rizo no recibe daño');
  j.jugador.rizo = 0;
  bala(); paso(j, QUIETO);
  assert.equal(j.vidas, 2, 'sin rizo ni invulnerabilidad, pierde una vida');
  assert.ok(j.jugador.muerto > 0);
});

test('el rizo consume una carga y no se puede usar sin cargas', () => {
  const j = nada(crearJuego({ nivel: 1, semilla: 1 }));
  j.rizos = 1;
  paso(j, { ...QUIETO, rizo: true });
  assert.equal(j.rizos, 0);
  for (let i = 0; i < DURACION_RIZO + 2; i++) paso(j, QUIETO);
  paso(j, { ...QUIETO, rizo: true });
  assert.equal(j.jugador.rizo, 0, 'sin cargas no hay rizo');
});

test('la potencia cambia la cantidad de balas por disparo', () => {
  for (const [potencia, balas] of [[1, 1], [2, 2], [3, 4], [4, 5]]) {
    const j = nada(crearJuego({ nivel: 1, semilla: 1 }));
    j.potencia = potencia;
    paso(j, { ...QUIETO, fuego: true });
    assert.equal(j.balas.length, balas, `potencia ${potencia}`);
  }
});

test('las escoltas disparan y se pierden con un balazo', () => {
  const j = nada(crearJuego({ nivel: 1, semilla: 1 }));
  ponerEscoltas(j, 2);
  paso(j, { ...QUIETO, fuego: true });
  assert.equal(j.balas.length, 3);
  j.balasEnemigas.push({ x: j.jugador.x - 15, y: j.jugador.y + 2, vx: 0, vy: 0 });
  paso(j, QUIETO);
  assert.equal(escoltasActivas(j).length, 1);
});

test('los premios tienen efecto real', () => {
  const j = nada(crearJuego({ nivel: 1, semilla: 1 }));
  const tomar = tipo => { j.premios.push({ x: j.jugador.x, y: j.jugador.y, tipo, t: 0 }); paso(j, QUIETO); };
  tomar('P'); assert.equal(j.potencia, 2);
  tomar('E'); assert.equal(escoltasActivas(j).length, 2);
  const r = j.rizos; tomar('R'); assert.equal(j.rizos, r + 1);
  const v = j.vidas; tomar('V'); assert.equal(j.vidas, v + 1);
});

test('una escuadrilla roja derribada completa deja un premio', () => {
  const j = nada(crearJuego({ nivel: 1, semilla: 1 }));
  for (let i = 0; i < 5; i++) j.enemigos.push({ tipo: 'rojo', ...TIPOS.rojo, x: 40 + i * 30, y: 100, x0: 40 + i * 30, y0: 100, t: 0, flash: 0, fuegoT: 999, ruta: 'recta', fase: 0, escuadra: 99 });
  j.escuadras.set(99, { total: 5, fuera: 0, derribados: 0, roja: true, x: 0, y: 0 });
  for (const e of j.enemigos) e.hp = 0;
  paso(j, QUIETO);
  assert.equal(j.premios.length, 1);
});

test('vida extra cada 50.000 puntos', () => {
  const j = nada(crearJuego({ nivel: 1, semilla: 1 }));
  const v = j.vidas;
  j.puntos = VIDA_EXTRA_CADA - 100;
  j.premios.push({ x: j.jugador.x, y: j.jugador.y, tipo: 'P', t: 0 });
  paso(j, QUIETO);
  assert.equal(j.vidas, v + 1);
});

test('piloto invulnerable: los 20 niveles terminan y los 4 jefes caen', () => {
  for (let n = 1; n <= ULTIMO_NIVEL; n++) {
    const r = jugarNivel(n, pilotoInvulnerable, { semilla: 1000 + n });
    assert.equal(r.fase, 'completo', `nivel ${n}: ${r.fase} tras ${r.pasos} pasos`);
    if (n % 5 === 0) assert.ok(r.jefeDerrotado, `jefe del nivel ${n}`);
  }
});

test('piloto estático: los enemigos pueden matar al jugador', () => {
  const r = jugarNivel(8, pilotoEstatico, { semilla: 5, max: 40000, hastaFin: true });
  assert.equal(r.fase, 'fin');
});

test('jefes: vida y puntos crecientes', () => {
  for (let v = 2; v <= 4; v++) assert.ok(JEFES[v].hp > JEFES[v - 1].hp && JEFES[v].puntos > JEFES[v - 1].puntos);
});

test('piloto evasivo (sin trampas) sobrevive más que el estático', () => {
  const evasivo = jugarNivel(3, pilotoEvasivo, { semilla: 11, max: 20000, hastaFin: true });
  const estatico = jugarNivel(3, pilotoEstatico, { semilla: 11, max: 20000, hastaFin: true });
  assert.ok(evasivo.pasosVivo >= estatico.pasosVivo, `${evasivo.pasosVivo} vs ${estatico.pasosVivo}`);
});

// ---------------------------------------------------------------- minijefe del nivel 1 (bombardero pesado)
import { MINIJEFES, AVISO } from '../ui/piloto/mundo.js';

function conMinijefe() {
  const j = crearJuego({ nivel: 1, semilla: 3 });
  j.mapa.eventos = []; j.scroll = j.mapa.largo; j.dios = true;
  for (let i = 0; i < 300 && !(j.jefe && j.jefe.y >= 70); i++) paso(j, QUIETO);
  return j;
}

test('el nivel 1 termina con el minijefe, y no antes de derrotarlo', () => {
  const j = conMinijefe();
  assert.equal(j.jefe?.clase, 'minijefe');
  for (let i = 0; i < 400; i++) paso(j, QUIETO);
  assert.equal(j.fase, 'jugando', 'con el minijefe vivo el nivel sigue');
  const r = jugarNivel(1, pilotoInvulnerable, { semilla: 8 });
  assert.equal(r.fase, 'completo');
  assert.ok(r.jefeDerrotado);
});

test('un disparo sobre un motor daña el motor, no el núcleo; sin motores deja de tirar ráfagas', () => {
  const j = conMinijefe();
  const b = j.jefe, motor = b.componentes[0], nucleo = b.hpNucleo;
  j.balas.push({ x: b.x + motor.dx, y: b.y + motor.dy + 2, vx: 0, vy: 0 });
  paso(j, QUIETO);
  assert.equal(motor.hp, motor.hpMax - 1);
  assert.equal(b.hpNucleo, nucleo);
  for (const c of b.componentes) c.hp = 0;
  b.hp = b.hpNucleo;
  j.balasEnemigas.length = 0;
  let rafagas = 0;
  for (let i = 0; i < 70; i++) { const antes = j.balasEnemigas.length; paso(j, QUIETO); if (j.balasEnemigas.length - antes === 1) rafagas++; }
  assert.equal(rafagas, 0, 'sin motores no hay ráfagas de una bala');
});

test('el abanico del minijefe siempre llega con aviso previo', () => {
  const j = conMinijefe();
  let aviso = false, abanicoSinAviso = false;
  for (let i = 0; i < 600; i++) {
    const antes = j.balasEnemigas.length, avisaba = j.jefe?.aviso > 0;
    paso(j, QUIETO);
    if (j.jefe?.aviso > 0 && j.jefe.aviso < AVISO) aviso = true;
    if (j.balasEnemigas.length - antes >= 3 && !avisaba) abanicoSinAviso = true;
  }
  assert.ok(aviso && !abanicoSinAviso);
});

test('derrotar al minijefe suma sus puntos y los de los motores', () => {
  const j = conMinijefe();
  const M = MINIJEFES['bombardero-pesado'], antes = j.puntos;
  for (const c of j.jefe.componentes) { c.hp = 1; j.balas.push({ x: j.jefe.x + c.dx, y: j.jefe.y + c.dy, vx: 0, vy: 0 }); }
  paso(j, QUIETO);
  j.jefe.hpNucleo = 1;
  j.balas.push({ x: j.jefe.x, y: j.jefe.y - 8, vx: 0, vy: 0 });
  paso(j, QUIETO);
  assert.equal(j.puntos - antes, M.puntos + M.componentes.reduce((a, c) => a + c.puntos, 0));
});

test('al cambiar de nivel, la posición anterior del scroll no queda del nivel viejo (la interpolación no cruza niveles)', () => {
  const j = crearJuego({ nivel: 1, semilla: 3 });
  j.scroll = j.mapa.largo; j.scrollPrev = j.mapa.largo; j.fase = 'completo'; j.faseT = 219;
  paso(j, QUIETO);
  assert.equal(j.nivel, 2);
  assert.equal(j.scrollPrev, 0);
  assert.equal(j.scroll, 0);
  // El nivel nuevo arranca jugándose, con su cartel, y no se saltea ninguno.
  assert.equal(j.fase, 'jugando');
  assert.ok(j.cartelT > 0);
  for (let i = 0; i < 300; i++) paso(j, QUIETO);
  assert.equal(j.nivel, 2, 'sigue en el nivel 2 después de 5 segundos');
});

test('terminar un nivel lleva al siguiente y solo al siguiente (de 1 a 20)', () => {
  for (let n = 1; n < ULTIMO_NIVEL; n++) {
    const j = crearJuego({ nivel: n, semilla: n });
    j.fase = 'completo'; j.faseT = 219;
    paso(j, QUIETO);
    for (let i = 0; i < 30; i++) paso(j, QUIETO);
    assert.deepEqual([j.nivel, j.fase], [n + 1, 'jugando'], `después del nivel ${n}`);
  }
});

// ---------------------------------------------------------------- escoltas (etapa 2)
import { FORMACIONES, FORMACIONES_ACTIVAS } from '../ui/piloto/mundo.js';

function conEscoltas() {
  const j = nada(crearJuego({ nivel: 1, semilla: 4 }));
  j.premios.push({ x: j.jugador.x, y: j.jugador.y, tipo: 'E', t: 0 });
  paso(j, QUIETO);
  return j;
}
const enFormacion = j => escoltasActivas(j).every(e => e.estado === 'formacion');

test('el premio E trae dos escoltas que entran desde abajo y llegan a su lugar', () => {
  const j = conEscoltas();
  const es = escoltasActivas(j);
  assert.equal(es.length, 2);
  assert.ok(es.every(e => e.estado === 'entrando' && e.y > j.jugador.y), 'entran desde abajo');
  for (let i = 0; i < 80 && !enFormacion(j); i++) paso(j, QUIETO);
  assert.ok(enFormacion(j), 'llegan a la formación en menos de 80 pasos');
  const [a, b] = escoltasActivas(j);
  assert.deepEqual([a.x - j.jugador.x, a.y - j.jugador.y, b.x - j.jugador.x, b.y - j.jugador.y], [-15, 2, 15, 2], 'formación lateral de la 1.0');
});

test('las escoltas siguen al jugador en las 8 direcciones y no se salen de la pantalla', () => {
  const j = conEscoltas();
  for (let i = 0; i < 80; i++) paso(j, QUIETO);
  for (const [izq, der, arr, aba] of [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1], [1, 0, 1, 0], [0, 1, 1, 0], [1, 0, 0, 1], [0, 1, 0, 1]]) {
    for (let i = 0; i < 200; i++) paso(j, { ...QUIETO, izq: !!izq, der: !!der, arr: !!arr, aba: !!aba });
    for (const e of escoltasActivas(j)) {
      assert.ok(e.x >= 0 && e.x <= ANCHO, `dentro de la pantalla (${e.x})`);
      assert.equal(e.y, j.jugador.y + 2);
    }
  }
});

test('las escoltas disparan con el jugador, desde su lugar (como en la 1.0)', () => {
  const j = conEscoltas();
  for (let i = 0; i < 80; i++) paso(j, QUIETO);
  j.balas.length = 0;
  paso(j, { ...QUIETO, fuego: true });
  const p = j.jugador;
  // Salen en (±15, −4) y (0, −8) respecto del jugador y ya avanzaron 5 en el mismo paso (igual que en la 1.0).
  assert.deepEqual(j.balas.map(b => [b.x - p.x, b.y - p.y + 5]).sort((u, v) => u[0] - v[0]), [[-15, -4], [0, -8], [15, -4]]);
});

test('destrucción independiente: un balazo derriba solo a esa escolta; al morir el jugador se pierden todas', () => {
  const j = conEscoltas();
  for (let i = 0; i < 80; i++) paso(j, QUIETO);
  const [izq, der] = escoltasActivas(j);
  j.balasEnemigas.push({ x: der.x, y: der.y, vx: 0, vy: 0 });
  paso(j, QUIETO);
  assert.deepEqual(escoltasActivas(j).map(e => e.id), [izq.id]);
  assert.ok(j.escoltas.some(e => e.id === der.id && e.estado === 'destruida'), 'la derribada queda un rato para su animación');
  j.jugador.inv = 0;
  j.balasEnemigas.push({ x: j.jugador.x, y: j.jugador.y, vx: 0, vy: 0 });
  paso(j, QUIETO);
  assert.equal(escoltasActivas(j).length, 0);
  for (let i = 0; i < 100; i++) paso(j, QUIETO);
  assert.equal(j.escoltas.length, 0, 'las destruidas se quitan después de su animación');
});

test('durante el rizo las escoltas no reciben balazos; el premio E repone solo las que faltan', () => {
  const j = conEscoltas();
  for (let i = 0; i < 80; i++) paso(j, QUIETO);
  j.rizos = 1;
  paso(j, { ...QUIETO, rizo: true });
  for (const e of escoltasActivas(j)) j.balasEnemigas.push({ x: e.x, y: e.y, vx: 0, vy: 0 });
  paso(j, QUIETO);
  assert.equal(escoltasActivas(j).length, 2);
  j.balasEnemigas.length = 0; // las balas quietas de la prueba les pegarían al terminar el rizo
  const id = escoltasActivas(j)[0].id;
  destruirUna(j);
  j.premios.push({ x: j.jugador.x, y: j.jugador.y, tipo: 'E', t: 0 });
  paso(j, QUIETO);
  assert.equal(escoltasActivas(j).length, 2);
  assert.ok(escoltasActivas(j).some(e => e.id === id), 'la que quedaba sigue siendo la misma');
});
function destruirUna(j) { for (let i = 0; i < DURACION_RIZO; i++) paso(j, QUIETO); const d = escoltasActivas(j)[1]; j.balasEnemigas.push({ x: d.x, y: d.y, vx: 0, vy: 0 }); paso(j, QUIETO); }

test('las escoltas siguen en formación después del cambio de nivel', () => {
  const j = conEscoltas();
  for (let i = 0; i < 80; i++) paso(j, QUIETO);
  j.fase = 'completo'; j.faseT = 219;
  paso(j, QUIETO);
  paso(j, QUIETO);
  assert.equal(j.nivel, 2);
  assert.ok(enFormacion(j) && escoltasActivas(j).length === 2);
  assert.equal(escoltasActivas(j)[0].x, j.jugador.x - 15);
});

test('formaciones: todas definidas para dos escoltas; solo la lateral activa', () => {
  for (const [nombre, f] of Object.entries(FORMACIONES)) assert.equal(f.length, 2, nombre);
  assert.deepEqual(FORMACIONES_ACTIVAS, ['lateral']);
});

// ---------------------------------------------------------------- cazas de la etapa 3
import { AVISO_EMBOSCADA } from '../ui/piloto/mundo.js';
const NUEVOS = { interceptor: [2, 250, 4], ataque: [3, 350, 6], elite: [6, 750, 9], nocturno: [3, 450, 16], experimental: [8, 1200, 18] };

test('cazas nuevos: vida, puntos y nivel mínimo del pedido; no aparecen antes de su nivel', () => {
  for (const [tipo, [hp, puntos, nivel]] of Object.entries(NUEVOS)) {
    assert.deepEqual([TIPOS[tipo].hp, TIPOS[tipo].puntos, TIPOS[tipo].nivel], [hp, puntos, nivel], tipo);
    for (let n = 1; n < nivel; n++) assert.ok(!generarNivel(n).eventos.some(e => e.clase === tipo), `${tipo} no aparece en el nivel ${n}`);
    assert.ok([nivel, nivel + 1, nivel + 2].some(n => n <= 20 && generarNivel(n).eventos.some(e => e.clase === tipo)), `${tipo} aparece desde el nivel ${nivel}`);
  }
});

test('los niveles 1 a 3 no cambiaron con los cazas nuevos', () => {
  for (const n of [1, 2, 3]) assert.ok(generarNivel(n).eventos.every(e => !NUEVOS[e.clase]));
});

/** Un caza suelto en un nivel alto, sin otras oleadas, frente al jugador. */
function unCaza(tipo, ruta, datos = {}) {
  const j = nada(crearJuego({ nivel: 19, semilla: 2 }));
  j.dios = true;
  j.mapa.eventos = [{ s: 0, tipo: 'escuadra', clase: tipo, ruta, n: 1, x: 120, lado: 1, sep: 0, ...datos }];
  j.idxEvento = 0;
  paso(j, QUIETO); paso(j, QUIETO);
  return j;
}

test('interceptor: cruza rápido de costado y dispara ráfagas de 2', () => {
  const j = unCaza('interceptor', 'rapida');
  const e = j.enemigos[0];
  const x0 = e.x; paso(j, QUIETO);
  assert.ok(e.x - x0 > 2, 'se mueve más de 2 px por paso');
  e.x = 120; e.y = 120; e.fuegoT = 1; j.dif.punteria = 1;
  const antes = j.balasEnemigas.length; for (let i = 0; i < 12; i++) paso(j, QUIETO);
  assert.equal(j.balasEnemigas.length - antes, 2);
});

test('caza de ataque: la escuadrilla se cruza en diagonal y dispara en abanico de 3', () => {
  const j = unCaza('ataque', 'diagonal', { n: 2, sep: 0 });
  paso(j, QUIETO);
  const [a, b] = j.enemigos;
  assert.ok(a.lado !== b.lado && Math.abs(a.x - b.x) > 200, 'entran por esquinas opuestas');
  a.y = 100; a.fuegoT = 1; j.dif.punteria = 1;
  const antes = j.balasEnemigas.length; paso(j, QUIETO);
  assert.equal(j.balasEnemigas.length - antes, 3);
});

test('caza de élite: esquiva (limitado) una bala que se acerca y dispara ráfagas de 3', () => {
  const j = unCaza('elite', 'elite');
  const e = j.enemigos[0];
  for (let i = 0; i < 120; i++) paso(j, QUIETO);
  e.x = 100; e.esquivaT = 0;
  j.balas.push({ x: e.x, y: e.y + 20, vx: 0, vy: -0.01 });
  const x0 = e.x; paso(j, QUIETO); paso(j, QUIETO);
  assert.ok(Math.abs(e.x - x0) > 3, 'se corre de la bala');
  assert.ok(e.esquivaT > 50, 'y no puede volver a esquivar enseguida');
  e.fuegoT = 1; j.balasEnemigas.length = 0; j.dif.punteria = 1; // la puntería es una probabilidad: en la prueba, siempre dispara
  for (let i = 0; i < 16; i++) paso(j, QUIETO);
  assert.equal(j.balasEnemigas.length, 3);
});

test('caza nocturno: avisa antes de entrar; durante el aviso no choca, no recibe balas ni dispara', () => {
  const j = unCaza('nocturno', 'emboscada', { lado: 1 });
  const e = j.enemigos[0];
  assert.ok(e.aviso > 0 && e.x < 0, 'espera fuera de la pantalla con el aviso');
  j.balas.push({ x: e.x, y: e.y, vx: 0, vy: 0 }); e.fuegoT = 1;
  paso(j, QUIETO);
  assert.equal(e.hp, TIPOS.nocturno.hp);
  assert.equal(j.balasEnemigas.length, 0);
  for (let i = 0; i < AVISO_EMBOSCADA + 10; i++) paso(j, QUIETO);
  assert.ok(e.aviso === 0 && e.x > 0, 'después entra');
});

test('caza experimental: el anillo de balas llega siempre después de un aviso', () => {
  const j = unCaza('experimental', 'experimental');
  let aviso = false, anillo = false;
  for (let i = 0; i < 400; i++) {
    const avisaba = j.enemigos[0]?.aviso > 0, antes = j.balasEnemigas.length;
    paso(j, QUIETO);
    if (j.enemigos[0]?.aviso > 0) aviso = true;
    if (j.balasEnemigas.length - antes >= 10) { anillo = true; assert.ok(avisaba, 'hubo aviso antes del anillo'); }
  }
  assert.ok(aviso && anillo);
});

test('la explosión de un derribo dice qué tipo de avión era (para su animación de destrucción)', () => {
  const j = unCaza('interceptor', 'rapida');
  j.enemigos[0].hp = 0;
  paso(j, QUIETO);
  assert.ok(j.explosiones.some(x => x.tipo === 'interceptor'));
});

// ---------------------------------------------------------------- bombarderos (etapa 4)
import { BOMBARDEROS, TIPOS_BOMBARDERO, estadoDano, vidaBombardero, AVISO_ENTRADA, DURACION_DESTRUCCION } from '../ui/piloto/bombarderos.js';

const CATALOGO = { bombardero: [18, 2000, 4, 0.35], bpesado: [30, 3000, 6, 0.40], bnaval: [25, 2500, 8, 0.35], bfortaleza: [45, 4500, 11, 0.45], bfantasma: [35, 4000, 16, 0.40], btitan: [60, 6000, 18, 0.50] };

test('los seis bombarderos tienen vida, puntos, nivel mínimo y premio del pedido', () => {
  assert.equal(TIPOS_BOMBARDERO.length, 6);
  for (const [t, [hp, puntos, nivel, premio]] of Object.entries(CATALOGO)) {
    const d = BOMBARDEROS[t];
    assert.deepEqual([d.hp, d.puntos, d.nivelMin, d.premio], [hp, puntos, nivel, premio], t);
    assert.deepEqual([TIPOS[t].hp, TIPOS[t].puntos], [hp, puntos], `${t} en TIPOS`);
    assert.ok(d.motores.length === (t === 'bnaval' ? 2 : t === 'bfortaleza' || t === 'btitan' ? 6 : 4), `motores de ${t}`);
    assert.equal(vidaBombardero(t, 9), hp + 3, 'vida: +1 cada tres niveles');
  }
});

test('puntos de disparo dentro del sprite de cada bombardero', () => {
  for (const [t, d] of Object.entries(BOMBARDEROS)) for (const [n, p] of Object.entries(d.puntosDisparo)) assert.ok(Math.abs(p.dx) <= d.ancho / 2 && Math.abs(p.dy) <= d.h, `${t}.${n}`);
});

test('los bombarderos nuevos no aparecen antes de su nivel mínimo; los niveles 1 a 5 no cambiaron', () => {
  for (const t of TIPOS_BOMBARDERO.filter(x => x !== 'bombardero')) {
    for (let n = 1; n < BOMBARDEROS[t].nivelMin; n++) assert.ok(!generarNivel(n).eventos.some(e => e.clase === t), `${t} no aparece en el nivel ${n}`);
    assert.ok([...Array(21).keys()].filter(n => n >= BOMBARDEROS[t].nivelMin).some(n => generarNivel(n).eventos.some(e => e.clase === t)), `${t} aparece en algún nivel desde el ${BOMBARDEROS[t].nivelMin}`);
  }
  for (let n = 1; n <= 5; n++) assert.ok(generarNivel(n).eventos.filter(e => e.tipo === 'bombardero').every(e => !e.clase), `nivel ${n}`);
});

/** Un bombardero suelto en un nivel alto, sin otras oleadas, ya en pantalla. */
function unBombardero(clase, y = 80) {
  const j = nada(crearJuego({ nivel: 19, semilla: 3 }));
  j.dios = true; j.jugador.x = 120; j.jugador.y = 280;
  j.mapa.eventos = [{ s: 0, tipo: 'bombardero', x: 120, clase, lado: 1 }];
  j.idxEvento = 0;
  const D = BOMBARDEROS[clase];
  for (let i = 0; i < (D.aviso ? AVISO_ENTRADA + 3 : 3); i++) paso(j, QUIETO);
  const e = j.enemigos[0];
  e.x = e.x0 = 120; e.y = y; e.t = Math.max(e.t, 70);
  return { j, e, D };
}

test('los bombarderos grandes avisan antes de entrar y recién después aparecen; el clásico entra sin aviso', () => {
  const j = nada(crearJuego({ nivel: 19, semilla: 3 }));
  j.mapa.eventos = [{ s: 0, tipo: 'bombardero', x: 100, clase: 'bpesado', lado: 1 }]; j.idxEvento = 0;
  paso(j, QUIETO);
  assert.equal(j.avisos.length, 1);
  assert.ok(j.eventos.includes('avisoBombardero'), 'señal sonora');
  assert.equal(j.enemigos.length, 0, 'todavía no apareció');
  for (let i = 0; i < AVISO_ENTRADA + 2; i++) paso(j, QUIETO);
  assert.equal(j.enemigos.length, 1);
  assert.equal(j.avisos.length, 0);
  const k = nada(crearJuego({ nivel: 19, semilla: 3 }));
  k.mapa.eventos = [{ s: 0, tipo: 'bombardero', x: 100, clase: 'bombardero' }]; k.idxEvento = 0;
  paso(k, QUIETO);
  assert.equal(k.avisos.length, 0); assert.equal(k.enemigos.length, 1);
});

test('el nivel no termina mientras haya un bombardero esperando su aviso', () => {
  const j = nada(crearJuego({ nivel: 19, semilla: 3 }));
  j.scroll = j.mapa.largo; j.mapa.eventos = [{ s: 0, tipo: 'bombardero', x: 100, clase: 'btitan', lado: 1 }]; j.idxEvento = 0; j.dios = true;
  for (let i = 0; i < 200; i++) paso(j, QUIETO);
  assert.equal(j.fase, 'jugando');
});

test('cada ataque avisa antes y sale desde sus puntos de anclaje', () => {
  for (const clase of TIPOS_BOMBARDERO.filter(t => t !== 'bombardero')) {
    const { j, e } = unBombardero(clase);
    e.fuegoT = 1; e.hp = e.hpMax;
    let vioAviso = false, balasSinAviso = 0, primeras = null;
    for (let i = 0; i < 400 && !primeras; i++) {
      const avisaba = e.aviso > 0, antes = j.balasEnemigas.length;
      paso(j, QUIETO);
      if (e.aviso > 0) vioAviso = true;
      if (j.balasEnemigas.length > antes) { if (!avisaba && !(e.rondas >= 0 && e.rondaPuntos)) balasSinAviso++; primeras = j.balasEnemigas.slice(antes); }
    }
    assert.ok(vioAviso, `${clase}: avisa antes de atacar`);
    assert.equal(balasSinAviso, 0, `${clase}: nunca dispara sin aviso`);
    if (primeras) for (const b of primeras) assert.ok(Math.abs(b.x - e.x) <= e.def.ancho / 2 + 3 && b.y >= e.y - 3 && b.y <= e.y + e.def.h, `${clase}: sale de un punto del sprite`);
  }
});

test('ataques diferenciados: cantidad de proyectiles del primer disparo de cada modelo', () => {
  const cantidad = clase => { const { j, e } = unBombardero(clase); e.fuegoT = 1; j.dif.punteria = 1; e.ciclos = 1; j.balasEnemigas.length = 0; for (let i = 0; i < 160; i++) paso(j, QUIETO); return j.balasEnemigas.length + 0; };
  const por = Object.fromEntries(['bpesado', 'bnaval', 'bfortaleza', 'bfantasma', 'btitan'].map(c => [c, cantidad(c)]));
  assert.ok(por.bfortaleza >= 5, `fortaleza dispara abanico de 5 (${por.bfortaleza})`);
  assert.ok(new Set(Object.values(por)).size >= 3, `no todos disparan igual: ${JSON.stringify(por)}`);
});

test('movimientos: el naval cruza en diagonal, el fantasma cambia de rumbo, el pesado es lento', () => {
  const naval = nada(crearJuego({ nivel: 19, semilla: 3 })); naval.dios = true;
  naval.mapa.eventos = [{ s: 0, tipo: 'bombardero', x: 100, clase: 'bnaval', lado: 1 }]; naval.idxEvento = 0;
  for (let i = 0; i < AVISO_ENTRADA + 2; i++) paso(naval, QUIETO);
  const n = naval.enemigos[0], n0 = [n.x, n.y]; for (let i = 0; i < 60; i++) paso(naval, QUIETO);
  assert.ok(n.x > n0[0] + 20 && n.y > n0[1] + 20, 'avanza en diagonal');
  const fan = nada(crearJuego({ nivel: 19, semilla: 3 })); fan.dios = true;
  fan.mapa.eventos = [{ s: 0, tipo: 'bombardero', x: 100, clase: 'bfantasma', lado: 1 }]; fan.idxEvento = 0;
  for (let i = 0; i < AVISO_ENTRADA + 2; i++) paso(fan, QUIETO);
  const f = fan.enemigos[0], dirs = new Set(); for (let i = 0; i < 400; i++) { paso(fan, QUIETO); dirs.add(Math.sign(f.dir)); }
  assert.deepEqual([...dirs].sort(), [-1, 1], 'cambia de dirección');
  assert.ok(BOMBARDEROS.bpesado.movimiento.vy < BOMBARDEROS.bombardero.movimiento.vy);
});

test('estados de daño visual por porcentaje de vida; no cambian la resistencia ni el comportamiento', () => {
  assert.deepEqual([100, 76, 75, 51, 50, 26, 25, 1, 0].map(p => estadoDano(p, 100)), [0, 0, 1, 1, 2, 2, 3, 3, 4]);
  const { j, e } = unBombardero('btitan');
  const x0 = e.x; e.hp = Math.floor(e.hpMax * 0.2); const hp = e.hp;
  for (let i = 0; i < 30; i++) paso(j, QUIETO);
  assert.equal(e.hp, hp, 'el daño visual no resta vida');
  assert.ok(e.def && e.muriendo === 0 && Math.abs(e.x - x0) < 80, 'sigue actuando con normalidad');
});

test('destrucción: corta ataques y choques, da puntos y premio UNA sola vez y se quita al terminar', () => {
  const { j, e, D } = unBombardero('btitan');
  j.dios = false; j.jugador.inv = 0; j.jugador.x = e.x; j.jugador.y = e.y; // encima del bombardero: si chocara, mataría
  e.hp = 1; e.fuegoT = 1; e.aviso = 5;
  j.balas.push({ x: e.x, y: e.y, vx: 0, vy: 0 });
  const puntos0 = j.puntos, vidas0 = j.vidas, derribos0 = j.stats.derribados;
  paso(j, QUIETO);
  assert.ok(e.hp <= 0 && e.muriendo >= 1, 'empieza a destruirse');
  const balas0 = j.balasEnemigas.length;
  for (let i = 0; i < DURACION_DESTRUCCION + 10; i++) {
    j.balas.push({ x: e.x, y: e.y, vx: 0, vy: 0 }); // más disparos sobre el cadáver: no pueden dar puntos de nuevo
    paso(j, QUIETO);
  }
  assert.equal(j.stats.derribados - derribos0, 1, 'se cuenta un solo derribo');
  assert.equal(j.puntos - puntos0 >= D.puntos && j.puntos - puntos0 < D.puntos + 2000, true, 'puntos del bombardero una sola vez (+ bonos de premios)');
  assert.equal(j.balasEnemigas.length, balas0, 'sin ataques mientras se destruye');
  assert.equal(j.vidas, vidas0, 'sin daño al jugador durante la destrucción');
  assert.ok(!j.enemigos.includes(e), 'la entidad se elimina al terminar');
  assert.ok(j.explosiones.length >= 0);
});

test('el premio de un bombardero sale una sola vez y con la probabilidad del modelo', () => {
  let premios = 0, total = 400;
  for (let s = 1; s <= total; s++) {
    const j = nada(crearJuego({ nivel: 19, semilla: s })); j.dios = true;
    j.mapa.eventos = [{ s: 0, tipo: 'bombardero', x: 120, clase: 'btitan', lado: 1 }]; j.idxEvento = 0;
    for (let i = 0; i < AVISO_ENTRADA + 3; i++) paso(j, QUIETO);
    j.enemigos[0].hp = 0; j.premios.length = 0;
    for (let i = 0; i < DURACION_DESTRUCCION + 5; i++) paso(j, QUIETO);
    assert.ok(j.premios.length <= 1, 'un solo premio como máximo');
    premios += j.premios.length;
  }
  assert.ok(premios > total * 0.4 && premios < total * 0.6, `premio ~50 % (${premios}/${total})`);
});

test('determinismo: misma semilla y mismas entradas dan la misma partida con bombarderos', () => {
  const correr = () => { const j = crearJuego({ nivel: 19, semilla: 5 }); j.dios = true; for (let i = 0; i < 3000; i++) paso(j, { ...QUIETO, fuego: true, izq: i % 300 < 150, der: i % 300 >= 150 }); return [j.puntos, j.stats.derribados, j.balasEnemigas.length, j.enemigos.length, Math.round(j.jugador.x)]; };
  assert.deepEqual(correr(), correr());
});

test('el bombardero clásico conserva su comportamiento original (vida 18+, abanico de 3, ~7 s en pantalla)', () => {
  const { j, e } = unBombardero('bombardero');
  assert.equal(e.hp, 18 + Math.floor(19 / 3));
  e.fuegoT = 1; j.dif.punteria = 1; j.balasEnemigas.length = 0;
  paso(j, QUIETO);
  assert.equal(j.balasEnemigas.length, 3);
  assert.equal(BOMBARDEROS.bombardero.movimiento.permanencia, 420);
});

// ---------------------------------------------------------------- superficie (etapa 5)
import { crearEnemigo } from '../ui/piloto/mundo.js';
import { SUPERFICIE, TIPOS_SUPERFICIE, cabe, capituloDe, submarinoVulnerable, DURACION_HUNDIMIENTO } from '../ui/piloto/superficie.js';
import { VEL_SCROLL } from '../ui/piloto/constantes.js';

const PEDIDO5 = {
  bateria: [5, 600], tanqueLigero: [6, 500], tanquePesado: [12, 900], lanzamisiles: [8, 750], bunker: [20, 1500], bateriaDoble: [16, 1200],
  lancha: [4, 500], torpedera: [6, 500], corbeta: [12, 1000], submarino: [15, 1500], destructor: [25, 2500], crucero: [40, 4000],
};

test('doce modelos de superficie (6 terrestres y 6 marítimos) con vida y puntos del pedido; torreta y lancha conservan las reglas originales', () => {
  assert.equal(TIPOS_SUPERFICIE.length, 12);
  assert.equal(TIPOS_SUPERFICIE.filter(t => SUPERFICIE[t].categoria === 'tierra').length, 6);
  for (const [t, [hp, puntos]] of Object.entries(PEDIDO5)) {
    assert.deepEqual([SUPERFICIE[t].hp, SUPERFICIE[t].puntos], [hp, puntos], t);
    assert.equal(TIPOS[t].aire, false, `${t} no es aéreo`);
  }
});

/** Recorre los 20 niveles con un piloto invulnerable y anota qué modelo aparece en qué nivel; en cada paso verifica la superficie bajo cada uno. */
const censo = (() => {
  let hecho = null;
  return () => {
    if (hecho) return hecho;
    const porNivel = {}, fueraDeSuperficie = [];
    for (let n = 1; n <= 20; n++) {
      const j = crearJuego({ nivel: n, semilla: 4 }); j.dios = true; porNivel[n] = new Set();
      for (let i = 0; i < 60 * 150 && j.nivel === n; i++) {
        paso(j, { ...QUIETO, fuego: i % 4 === 0 });
        for (const e of j.enemigos) if (e.sup) {
          porNivel[n].add(e.tipo);
          if (e.y > e.h && e.y < ALTO - e.h && !cabe(j, e.sup, e.x, e.y)) fueraDeSuperficie.push(`${e.tipo} n${n} (${e.x.toFixed(0)},${e.y.toFixed(0)})`);
        }
      }
    }
    return (hecho = { porNivel, fueraDeSuperficie });
  };
})();

test('aparecen los doce modelos, cada uno solo en sus capítulos y desde su nivel mínimo; el nivel 1 solo tiene los originales', () => {
  const { porNivel } = censo();
  for (const t of TIPOS_SUPERFICIE) {
    const niveles = Object.keys(porNivel).filter(n => porNivel[n].has(t)).map(Number);
    assert.ok(niveles.length, `${t} aparece`);
    for (const n of niveles) {
      assert.ok(n >= SUPERFICIE[t].nivelMin, `${t} no aparece antes del nivel ${SUPERFICIE[t].nivelMin} (apareció en ${n})`);
      assert.ok(SUPERFICIE[t].capitulos.includes(capituloDe(n)), `${t} no aparece en el capítulo ${capituloDe(n)}`);
    }
  }
  assert.deepEqual([...porNivel[1]].sort(), ['bateria', 'lancha']);
});

test('ningún barco sobre tierra ni tanque sobre agua: la huella siempre está sobre su superficie', () => {
  assert.deepEqual(censo().fueraDeSuperficie.slice(0, 5), []);
});

/** Un modelo de superficie puesto a mano en el centro, sin otros enemigos, ignorando el terreno (para probar su lógica). */
function unaSuperficie(tipo, nivel = 19) {
  const j = nada(crearJuego({ nivel, semilla: 3 }));
  j.dios = true; j.jugador.x = 120; j.jugador.y = 280;
  const e = crearEnemigo(j, tipo, { x: 120, y: 120, ruta: 'superficie', vx: 0, vy: 0, rumbo: Math.PI / 2 });
  e.sup = { ...e.sup, movimiento: { tipo: e.sup.movimiento.tipo === 'submarino' ? 'submarino' : 'fijo', vel: 0 }, superficies: ['agua', 'costa', 'tierra'] };
  return { j, e };
}

test('estructura fija: se desplaza exactamente con el escenario (coordenadas del mundo)', () => {
  const { j, e } = unaSuperficie('bunker');
  const y0 = e.y; paso(j, QUIETO);
  assert.ok(Math.abs(e.y - y0 - VEL_SCROLL) < 1e-9);
});

test('torretas: giran hacia el jugador a su velocidad y solo disparan cuando apuntan', () => {
  const { j, e } = unaSuperficie('tanqueLigero');
  j.jugador.x = 230; j.jugador.y = 125; // a la derecha: la torreta tiene que girar casi 90°
  e.fuegoT = 1; j.dif.punteria = 1; j.balasEnemigas.length = 0;
  const a0 = e.angs[0]; paso(j, QUIETO);
  assert.ok(Math.abs(e.angs[0] - a0) <= SUPERFICIE.tanqueLigero.torretas[0].giro + 1e-9, 'giro limitado por paso');
  assert.equal(j.balasEnemigas.length, 0, 'todavía no apunta: no dispara');
  for (let i = 0; i < 80; i++) { e.fuegoT = Math.max(e.fuegoT, 1); paso(j, QUIETO); }
  e.fuegoT = 1; paso(j, QUIETO);
  assert.ok(j.balasEnemigas.length >= 1, 'ya apunta: dispara');
  const b = j.balasEnemigas.at(-1);
  assert.ok(b.vx > 0 && Math.abs(b.vy) < Math.abs(b.vx), 'la bala sale hacia el jugador');
});

test('lanzamisiles: avisa antes y después dispara misiles visibles desde su plataforma', () => {
  const { j, e } = unaSuperficie('lanzamisiles');
  e.fuegoT = 1; j.balasEnemigas.length = 0;
  paso(j, QUIETO);
  assert.ok(e.aviso > 0 && j.balasEnemigas.length === 0, 'primero el aviso');
  for (let i = 0; i < AVISO + 1; i++) paso(j, QUIETO);
  const misiles = j.balasEnemigas.filter(b => b.misil);
  assert.equal(misiles.length, 2);
  for (const m of misiles) assert.ok(Math.abs(m.x - e.x) <= e.w && Math.abs(m.y - e.y) <= e.h, 'salen del vehículo');
});

test('submarino: sumergido no dispara ni recibe balas; avisa (preparando) antes de emerger; en superficie es vulnerable', () => {
  const { j, e } = unaSuperficie('submarino');
  e.sub = { estado: 'sumergido', t: 0 }; e.fuegoT = 1; j.dif.punteria = 1; j.balasEnemigas.length = 0;
  j.balas.push({ x: e.x, y: e.y, vx: 0, vy: 0 });
  paso(j, QUIETO);
  assert.equal(e.hp, e.hpMax, 'no recibe impactos sumergido');
  const secuencia = [e.sub.estado];
  let disparosOcultos = 0, disparos = 0;
  for (let i = 0; i < 600; i++) {
    e.y = 120; // fijo en pantalla durante la prueba (si no, el scroll lo saca)
    const antes = j.balasEnemigas.length, oculto = !submarinoVulnerable(e);
    paso(j, QUIETO);
    if (oculto && j.balasEnemigas.length > antes && !submarinoVulnerable(e)) disparosOcultos++;
    if (j.balasEnemigas.length > antes) disparos++;
    if (secuencia.at(-1) !== e.sub.estado) secuencia.push(e.sub.estado);
  }
  assert.equal(disparosOcultos, 0, 'nunca dispara sumergido');
  assert.ok(secuencia.indexOf('preparando') < secuencia.indexOf('emergiendo'), `aviso antes de emerger: ${secuencia}`);
  assert.ok(secuencia.includes('atacando') && secuencia.includes('sumergiendose'));
  assert.ok(disparos > 0, 'en superficie sí dispara');
  e.y = 120; e.sub = { estado: 'superficie', t: 0 }; j.balas.push({ x: e.x, y: e.y, vx: 0, vy: 0 });
  const hp = e.hp; paso(j, QUIETO);
  assert.equal(e.hp, hp - 1, 'en superficie recibe impactos');
});

test('sobrevuelo: el jugador pasa por encima de estructuras y barcos sin perder vidas', () => {
  for (const t of ['bunker', 'crucero']) {
    const { j, e } = unaSuperficie(t);
    j.dios = false; j.jugador.inv = 0; e.fuegoT = 1e9; e.aviso = 0;
    const vidas = j.vidas;
    for (let i = 0; i < 30; i++) { j.jugador.x = e.x; j.jugador.y = e.y; e.fuegoT = 1e9; paso(j, QUIETO); }
    assert.equal(j.vidas, vidas, t);
  }
});

test('destrucción de superficie: puntos una sola vez, sin ataques ni impactos, restos que se quitan', () => {
  for (const t of ['bunker', 'destructor']) {
    const { j, e } = unaSuperficie(t);
    const puntos0 = j.puntos, derribos0 = j.stats.derribados;
    e.hp = 1; j.balas.push({ x: e.x, y: e.y, vx: 0, vy: 0 });
    paso(j, QUIETO);
    assert.ok(!j.enemigos.includes(e), `${t}: la entidad deja la simulación`);
    assert.equal(j.restos.length, 1, `${t}: quedan sus restos`);
    const balas0 = j.balasEnemigas.length;
    for (let i = 0; i < 30; i++) { j.balas.push({ x: e.x, y: j.restos[0]?.y ?? e.y, vx: 0, vy: 0 }); paso(j, QUIETO); }
    assert.equal(j.stats.derribados - derribos0, 1);
    assert.ok(j.puntos - puntos0 >= SUPERFICIE[t].puntos && j.puntos - puntos0 < SUPERFICIE[t].puntos + 2000);
    assert.equal(j.balasEnemigas.length, balas0, 'los restos no disparan');
    for (let i = 0; i < DURACION_HUNDIMIENTO + ALTO * 2; i++) paso(j, QUIETO);
    assert.equal(j.restos.length, 0, `${t}: los restos se quitan (hundido o fuera de pantalla)`);
  }
});

test('determinismo con enemigos de superficie (nivel 13 y 19)', () => {
  for (const n of [13, 19]) {
    const correr = () => { const j = crearJuego({ nivel: n, semilla: 8 }); j.dios = true; for (let i = 0; i < 3000; i++) paso(j, { ...QUIETO, fuego: i % 3 === 0, izq: i % 400 < 200, der: i % 400 >= 200 }); return [j.puntos, j.stats.derribados, j.balasEnemigas.length, j.restos.length, j.enemigos.filter(e => e.sup).map(e => `${e.tipo}${e.x.toFixed(2)}`).join()]; };
    assert.deepEqual(correr(), correr());
  }
});
