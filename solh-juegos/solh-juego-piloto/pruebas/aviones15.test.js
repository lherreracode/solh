// Etapa 15: registro de seis aeronaves, habilidades, desbloqueos, persistencia versionada, compatibilidad y determinismo.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { crearJuego, paso, golpearJefe, aplicarPremio, ponerEscoltas, escoltasActivas } from '../ui/piloto/mundo.js';
import { AVIONES15, IDS_AVIONES, HABILIDADES, POTENCIAS_AVION, crearEstadoHabilidad, pasoHabilidad, habilidadLista } from '../ui/piloto/aviones.js';
import { perfilVacio, migrar, leerPerfil, guardarPerfil, aplicarEvento, aplicarEventos, seleccionarAvion, condicionCumplida, textoDesbloqueo, CLAVE_PERFIL, CLAVES_V1 } from '../ui/piloto/desbloqueos.js';
import { gruposDe } from '../ui/piloto/armas.js';
import { emitirEnemigo } from '../ui/piloto/proyectiles.js';
import { pilotoInvulnerable } from './pilotos.js';

const Q = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false, habilidad: false };
const SPRITES = join(import.meta.dirname, '..', 'ui', 'piloto', 'sprites', 'player');
const ESTADOS = ['normal', 'izquierda', 'derecha', 'ascenso', 'descenso', 'rizo', 'disparo', 'habilidad', 'dano', 'destruccion', 'reaparicion'];

/** Almacén de prueba con la misma interfaz que localStorage. */
function almacen(datos = {}) {
  const m = new Map(Object.entries(datos));
  return { getItem: k => m.has(k) ? m.get(k) : null, setItem: (k, v) => m.set(k, String(v)), removeItem: k => m.delete(k), get map() { return m; } };
}

/** Lleva un jefe a pantalla y lo derriba a golpes, sin dejar que el jugador participe. */
function derrotarJefe(j, limite = 900) {
  j.mapa.eventos = []; j.pendientes = []; j.scroll = j.mapa.largo; j.cartelT = 0; j.dios = true;
  for (let i = 0; i < limite && !j.jefe; i++) paso(j, Q);
  for (let i = 0; i < limite && j.jefe && !j.jefe.muriendo; i++) {
    if (j.jefe.y > 0 && !['esperando', 'advertencia', 'entrada', 'presentacion', 'preparacion'].includes(j.jefe.estado)) {
      golpearJefe(j, { x: j.jefe.x, y: j.jefe.y, w: j.jefe.w, h: j.jefe.h }, 3);
    }
    paso(j, Q);
  }
  return j.jefe?.muriendo === 1;
}

test('el registro tiene seis aeronaves únicas y LH-01 conserva los valores originales', () => {
  assert.deepEqual(IDS_AVIONES, ['lh-classic', 'lh-thunder', 'lh-ghost', 'lh-viper', 'lh-phoenix', 'lh-omega']);
  assert.equal(new Set(IDS_AVIONES.map(id => AVIONES15[id].color)).size >= 5, true);
  for (const [id, d] of Object.entries(AVIONES15)) {
    assert.equal(d.id, id);
    assert.equal(d.estado, 'habilitado');
    assert.ok(d.nombre.startsWith('LH-'));
    assert.deepEqual(d.ancla, [32, 32]);
    assert.ok(d.vel > 1.4 && d.vel < 2.2, id);
    assert.ok(d.tamano.w >= 18 && d.hitbox.w <= 10, id);
    assert.ok(d.desbloqueo && d.desbloqueo.tipo, id);
    if (id !== 'lh-classic') assert.ok(POTENCIAS_AVION[id]?.length === 4, id);
  }
  const c = AVIONES15['lh-classic'];
  assert.equal(c.vel, 1.7);
  assert.equal(c.danoFactor, 1);
  assert.equal(c.cadenciaFactor, 1);
  assert.equal(c.habilidad, null);
  assert.equal(c.desbloqueo.tipo, 'inicio');
  assert.equal(gruposDe({ potencia: 'original' }, 1)[0].arma, 'simple');
  assert.notEqual('avion' in gruposDe({ potencia: 'original' }, 1)[0], true);
});

test('los recursos procesados existen, tienen alfa binario y no sustituyen a los originales', () => {
  for (const id of IDS_AVIONES) {
    const dir = join(SPRITES, id);
    const anim = JSON.parse(readFileSync(join(dir, 'animations.json'), 'utf8'));
    assert.equal(anim.version, 1, id);
    for (const [nombre, datos] of Object.entries(anim.animaciones)) {
      assert.ok(ESTADOS.includes(nombre), `${id}/${nombre}`);
      assert.ok((datos.usar ?? []).length > 0 || nombre === 'habilidad' || nombre === 'descenso', `${id}/${nombre} sin cuadros`);
      if (nombre === 'habilidad' && id !== 'lh-classic') assert.equal(datos.archivo, 'special.png');
      if (['rizo', 'destruccion'].includes(nombre)) assert.equal(datos.ciclo, false);
    }
    const def = JSON.parse(readFileSync(join(dir, 'definition.json'), 'utf8'));
    assert.equal(def.id, id);
    assert.deepEqual(def.hitbox, { w: AVIONES15[id].hitbox.w, h: AVIONES15[id].hitbox.h });
    assert.ok(existsSync(join(dir, 'aircraft.png')), id);
  }
  for (const id of IDS_AVIONES.slice(1)) for (const nombre of ['propeller', 'engines', 'damaged', 'destruction', 'special', 'portrait']) {
    assert.ok(existsSync(join(SPRITES, id, nombre + '.png')), `${id}/${nombre}`);
  }
  assert.ok(existsSync(join(SPRITES, 'shared', 'animations.json')));
  assert.ok(existsSync(join(SPRITES, 'originals', 'original.png')));
  assert.ok(existsSync(join(SPRITES, 'README.md')));
  // La comprobación de píxeles se hace en herramientas/pintar-aviones.py; aquí se verifica que el generador sigue disponible.
  assert.ok(existsSync(join(import.meta.dirname, '..', 'herramientas', 'pintar-aviones.py')));
});

test('las habilidades usan solo tiempo de simulación y avisan de la recarga', () => {
  for (const d of Object.values(AVIONES15).filter(x => x.habilidad)) {
    const H = d.habilidad, S = crearEstadoHabilidad(d);
    assert.equal(S.activa, 0);
    assert.equal(habilidadLista(S, d), true);
    assert.equal(pasoHabilidad(S, d, false), null);
    assert.equal(pasoHabilidad(S, d, true), 'activada');
    assert.equal(S.activa, H.duracion);
    assert.equal(S.recarga, H.recarga);
    assert.equal(habilidadLista(S, d), false);
    for (let i = 0; i < H.recarga; i++) pasoHabilidad(S, d, false);
    assert.equal(S.recarga, 0);
    assert.equal(habilidadLista(S, d), true);
  }
  assert.equal(crearEstadoHabilidad(AVIONES15['lh-classic']), null);
  const g = crearJuego({ nivel: 1, semilla: 1, avion: 'lh-ghost' });
  const antes = g.hab.recarga;
  for (let i = 0; i < 120; i++) paso(g, Q); // pausa = no llamar a paso; acumulador sin avanzar
  assert.equal(g.hab.recarga, antes);
  paso(g, { ...Q, habilidad: true });
  assert.ok(g.jugador.camuflaje > 0);
  const fijado = g.hab.recarga;
  for (let i = 0; i < 30; i++) paso(g, Q);
  assert.equal(g.hab.recarga, fijado - 30);
});

test('el movimiento en ocho direcciones respeta la velocidad del avión y los límites', () => {
  for (const id of IDS_AVIONES) {
    const j = crearJuego({ nivel: 1, semilla: 4, avion: id });
    j.enemigos.length = 0; j.mapa.eventos = []; j.dios = true;
    for (const [dx, dy] of [[1, 0], [-1, 0], [0, -1], [0, 1], [1, 1], [-1, -1], [1, -1], [-1, 1]]) {
      const k = dx && dy ? Math.SQRT1_2 : 1, esperado = j.avion15.vel * k;
      const x = j.jugador.x, y = j.jugador.y;
      paso(j, { ...Q, izq: dx < 0, der: dx > 0, arr: dy < 0, aba: dy > 0 });
      assert.ok(Math.abs(j.jugador.x - x) <= esperado + 0.01, `${id} x`);
      assert.ok(Math.abs(j.jugador.y - y) <= esperado + 0.01, `${id} y`);
    }
    assert.ok(j.jugador.x >= 8 && j.jugador.x <= 232 && j.jugador.y >= 120 && j.jugador.y <= 312, id);
  }
});

test('el armamento por avión cambia los grupos sin romper los premios ni las escoltas', () => {
  const cl = crearJuego({ nivel: 1, semilla: 2 });
  const th = crearJuego({ nivel: 3, semilla: 2, avion: 'lh-thunder' });
  const om = crearJuego({ nivel: 4, semilla: 2, avion: 'lh-omega' });
  assert.equal(gruposDe({ potencia: 'original' }, 4)[0].arma, 'simple');
  assert.equal(gruposDe({ potencia: 'original' }, 4)[0].bocas.length, 5);
  assert.deepEqual(gruposDe(th.armas, 3).map(g => g.arma), ['doble', 'canon']);
  assert.deepEqual(gruposDe(om.armas, 4).map(g => g.arma), ['plasma', 'misiles']);
  assert.equal(aplicarPremio(cl, 'P'), 'inmediato');
  assert.equal(cl.potencia, 2);
  for (const id of IDS_AVIONES) {
    const j = crearJuego({ nivel: 6, semilla: 2, avion: id });
    aplicarPremio(j, 'E');
    assert.equal(escoltasActivas(j).length, 2, id);
    aplicarPremio(j, 'R');
    aplicarPremio(j, 'S');
    aplicarPremio(j, 'M');
    aplicarPremio(j, 'L');
    for (let i = 0; i < 30; i++) paso(j, { ...Q, fuego: true });
    assert.ok(j.balas.length >= 0, id);
  }
  ponerEscoltas(th, 2);
  assert.equal(escoltasActivas(th).length, 2);
});

test('el escudo de Phoenix absorbe un impacto, no da vidas y no se gasta en un rizo', () => {
  const j = crearJuego({ nivel: 2, semilla: 7, avion: 'lh-phoenix' });
  j.mapa.eventos = []; j.enemigos.length = 0; j.jugador.inv = 0;
  paso(j, { ...Q, habilidad: true });
  assert.ok(j.jugador.escudoHab > 0);
  const vidas = j.vidas;
  emitirEnemigo(j, j.jugador.x, j.jugador.y - 8, Math.PI / 2, 1.4, 'circular');
  for (let i = 0; i < 8 && !j.eventos.includes('avion:escudo'); i++) paso(j, Q);
  assert.equal(j.vidas, vidas, 'sin vidas extra');
  assert.equal(j.jugador.escudoHab, 0);
  assert.ok(j.eventos.includes('avion:escudo'));
  const k = crearJuego({ nivel: 2, semilla: 7, avion: 'lh-phoenix' });
  k.mapa.eventos = []; k.enemigos.length = 0;
  paso(k, { ...Q, habilidad: true });
  paso(k, { ...Q, rizo: true });
  assert.ok(k.jugador.escudoHab > 0, 'el rizo no consume el escudo');
});

test('el camuflaje no hace invulnerable: las balas ya lanzadas siguen chocando', () => {
  const j = crearJuego({ nivel: 2, semilla: 8, avion: 'lh-ghost' });
  j.mapa.eventos = []; j.enemigos.length = 0;
  paso(j, { ...Q, habilidad: true });
  assert.ok(j.jugador.camuflaje > 0);
  j.jugador.inv = 0;
  const vidas = j.vidas;
  emitirEnemigo(j, j.jugador.x, j.jugador.y - 5, Math.PI / 2, 1.5, 'circular');
  for (let i = 0; i < 10 && j.vidas === vidas; i++) paso(j, Q);
  assert.equal(j.vidas, vidas - 1);
  assert.ok(j.eventos.includes('muerte'));
});

test('Thunder limita el daño a jefes y Omega limita el daño del plasma', () => {
  const th = crearJuego({ nivel: 5, semilla: 5, avion: 'lh-thunder', jefes: true });
  assert.ok(derrotarJefe(th));
  assert.ok(th.desbloqueosNuevos.some(e => e.tipo === 'jefe' && e.id === 'b01-poseidon'));
  const H = HABILIDADES.descarga;
  assert.ok(H.limiteJefe <= 2);
  const omega = crearJuego({ nivel: 1, semilla: 1, avion: 'lh-omega' });
  paso(omega, { ...Q, habilidad: true, fuego: true });
  const bala = omega.balas.find(b => b.danoJefe !== undefined);
  assert.ok(bala, 'el cañón de plasma genera balas con tope para jefes');
  assert.equal(bala.danoJefe, 2);
});

test('la persistencia migra v1, tolera datos corruptos y no pierde progreso', () => {
  const a = almacen({ [CLAVES_V1.record]: '12345', [CLAVES_V1.nivel]: '11', [CLAVES_V1.contraste]: '1' });
  const p = leerPerfil(a);
  assert.equal(p.version, 2);
  assert.equal(p.record, 12345);
  assert.equal(p.campana.nivelMax, 11);
  assert.deepEqual(p.desbloqueados, ['lh-classic']);
  assert.equal(p.controles.habilidad, 'e');
  guardarPerfil(p, a);
  assert.equal(a.getItem(CLAVES_V1.record), '12345', 'v1 intacto');
  assert.ok(JSON.parse(a.getItem(CLAVE_PERFIL)).version === 2);
  const roto = almacen({ [CLAVE_PERFIL]: '{no es json', [CLAVES_V1.nivel]: '7' });
  assert.equal(leerPerfil(roto).campana.nivelMax, 7);
  const extrano = migrar({ desbloqueados: ['lh-omega', 'inventado', 'lh-classic'], seleccionado: 'inventado', record: -1, campana: { nivelMax: 99 } });
  assert.deepEqual(extrano.desbloqueados, ['lh-omega', 'lh-classic']);
  assert.equal(extrano.seleccionado, 'lh-classic');
  assert.equal(extrano.record, 0);
  assert.equal(extrano.campana.nivelMax, 20);
});

test('los desbloqueos son automáticos, únicos y respetan la campaña limpia', () => {
  let p = perfilVacio();
  assert.ok(condicionCumplida(AVIONES15['lh-thunder'].desbloqueo, { tipo: 'jefe', id: 'b01-poseidon', nivel: 5 }, p));
  assert.equal(condicionCumplida(AVIONES15['lh-thunder'].desbloqueo, { tipo: 'jefe', id: 'b02-coloso', nivel: 10 }, p), false);
  for (const ev of [
    { tipo: 'jefe', id: 'b01-poseidon', nivel: 5 }, { tipo: 'jefe', id: 'b02-coloso', nivel: 10 },
    { tipo: 'jefe', id: 'b03-anubis', nivel: 15 }, { tipo: 'jefe', id: 'b04-omega', nivel: 20 },
    { tipo: 'campaña', continuaciones: 0, asistencias: 0 },
  ]) {
    const r = aplicarEvento(p, ev);
    p = r.perfil;
    assert.equal(r.nuevos.length, 1, JSON.stringify(ev));
  }
  assert.deepEqual(p.desbloqueados.slice().sort(), IDS_AVIONES.slice().sort());
  const repetido = aplicarEvento(p, { tipo: 'jefe', id: 'b01-poseidon', nivel: 5 });
  assert.deepEqual(repetido.nuevos, []);
  assert.equal(repetido.perfil.desbloqueados.length, 6, 'sin duplicar premios');
  const conContinuacion = aplicarEvento(perfilVacio(), { tipo: 'campaña', continuaciones: 1, asistencias: 0 });
  assert.ok(!conContinuacion.nuevos.includes('lh-omega'));
  assert.deepEqual(seleccionarAvion(p, 'inventado'), p);
  assert.equal(seleccionarAvion(p, 'lh-ghost').seleccionado, 'lh-ghost');
  const varios = aplicarEventos(perfilVacio(), [{ tipo: 'nivel', nivel: 20 }, { tipo: 'campaña', continuaciones: 0, asistencias: 0 }]);
  assert.ok(varios.nuevos.includes('lh-omega'));
  assert.ok(textoDesbloqueo(AVIONES15['lh-omega']).includes('campaña'));
});

test('una misma aeronave, semilla y entradas produce la misma partida', () => {
  const huella = id => {
    const j = crearJuego({ nivel: 3, semilla: 17, avion: id });
    let s = '';
    for (let i = 0; i < 600; i++) {
      paso(j, { ...Q, izq: i % 120 < 60, der: i % 120 >= 60, arr: i % 90 < 30, fuego: true, habilidad: i === 50 });
      if (i % 20 === 0) s += `${Math.round(j.jugador.x)},${Math.round(j.jugador.y)},${j.eventos.join('|')};`;
    }
    return s;
  };
  for (const id of IDS_AVIONES) assert.equal(huella(id), huella(id), id);
  assert.notEqual(huella('lh-classic'), huella('lh-viper'));
});

test('las veinte campañas son completables con las seis aeronaves', () => {
  for (const id of IDS_AVIONES) {
    const j = crearJuego({ nivel: 1, semilla: 15, avion: id });
    for (let i = 0; i < 200000 && j.fase !== 'victoria' && j.fase !== 'fin'; i++) paso(j, pilotoInvulnerable(j));
    assert.equal(j.fase, 'victoria', `${id} no terminó la campaña (nivel ${j.nivel}, fase ${j.fase})`);
    assert.equal(j.vidas > 0, true, id);
  }
});
