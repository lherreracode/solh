// Los seis modos de juego: reglas puras (interfaz/modos.js) y su efecto sobre el motor real (mundo.js). Pilotos automáticos: detectan
// errores y comprueban las reglas; no miden dificultad para personas.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { REGLAS, reglaDe, nivelInicial, siguienteEnSecuencia, prepararJuego, segundosRestantes, agotado, bonoDeTiempo, textoDeModo } from '../ui/piloto/interfaz/modos.js';
import { MODOS } from '../ui/piloto/interfaz/datos.js';
import { estadoVacio } from '../ui/piloto/interfaz/estado.js';
import { registrarResultado } from '../ui/piloto/interfaz/progreso.js';
import { crearJuego, paso, irANivel, saltarAlJefe, sumar } from '../ui/piloto/mundo.js';
import { golpearJugador } from '../ui/piloto/mundoJugador.js';
import { pilotoInvulnerable } from './pilotos.js';

const avanzar = (j, pasos, piloto = pilotoInvulnerable) => { for (let i = 0; i < pasos; i++) paso(j, piloto(j)); };

test('cada modo de la interfaz tiene sus reglas, y un modo desconocido cae en Campaña', () => {
  assert.deepEqual(Object.keys(REGLAS).sort(), MODOS.map(m => m.id).sort());
  assert.equal(reglaDe('inexistente'), REGLAS['campaña']);
  assert.ok(Object.values(REGLAS).every(Object.isFrozen));
});

test('solo Campaña, Arcade, Supervivencia y Contrarreloj avanzan la campaña; Entrenamiento no guarda nada', () => {
  assert.deepEqual(MODOS.filter(m => REGLAS[m.id].progreso).map(m => m.id), ['campaña', 'arcade', 'supervivencia', 'contrarreloj']);
  assert.deepEqual(MODOS.filter(m => !REGLAS[m.id].registra).map(m => m.id), ['entrenamiento']);
});

test('Boss Rush: empieza en el jefe 5, sigue 10, 15 y 20, y no hay un nivel después', () => {
  const r = REGLAS['boss-rush'];
  assert.equal(nivelInicial(r, 3), 5, 'ignora el nivel elegido en el mapa');
  assert.deepEqual([5, 10, 15].map(n => siguienteEnSecuencia(r, n)), [10, 15, 20]);
  assert.equal(siguienteEnSecuencia(r, 20), null);
  assert.equal(siguienteEnSecuencia(REGLAS.arcade, 5), null);
  assert.equal(nivelInicial(REGLAS.arcade, 7), 7);
});

test('Boss Rush con el motor: salta las oleadas, el jefe entra enseguida y puntos, vidas y armas pasan al siguiente', () => {
  const j = crearJuego({ nivel: 5, semilla: 7 });
  saltarAlJefe(j);
  avanzar(j, 5);
  assert.ok(j.jefe, 'el jefe aparece sin recorrer el nivel');
  assert.equal(j.enemigos.filter(e => e.tipo !== 'jefe').length, 0);
  j.puntos = 12345; j.vidas = 2; j.potencia = 3;
  irANivel(j, 10); saltarAlJefe(j);
  assert.equal(j.nivel, 10);
  assert.deepEqual([j.puntos, j.vidas, j.potencia], [12345, 2, 3]);
  avanzar(j, 5);
  assert.ok(j.jefe && j.jefe.variante === 2, 'el jefe del nivel 10');
});

test('Supervivencia: una vida y ningún puntaje da vidas extra', () => {
  const j = prepararJuego(crearJuego({ semilla: 1 }), REGLAS.supervivencia);
  assert.equal(j.vidas, 1);
  sumar(j, 5_000_000);
  assert.equal(j.vidas, 1);
  const normal = crearJuego({ semilla: 1 });
  sumar(normal, 5_000_000);
  assert.ok(normal.vidas > 3, 'en Campaña sí hay vidas extra');
});

test('Entrenamiento: no recibe daño', () => {
  const j = prepararJuego(crearJuego({ semilla: 1 }), REGLAS.entrenamiento);
  j.jugador.inv = 0; j.jugador.muerto = 0;
  assert.equal(golpearJugador(j), false);
  assert.equal(j.vidas, 3);
  const normal = crearJuego({ semilla: 1 });
  normal.jugador.inv = 0; normal.jugador.muerto = 0;
  assert.notEqual(golpearJugador(normal), false);
});

test('Contrarreloj: 2:30, cuenta atrás por los pasos del motor y 50 puntos por segundo que sobra', () => {
  const r = REGLAS.contrarreloj, j = crearJuego({ semilla: 1 });
  assert.equal(segundosRestantes(r, j), 150);
  assert.equal(agotado(r, j), false);
  j.t = 60 * 100;
  assert.equal(segundosRestantes(r, j), 50);
  assert.equal(bonoDeTiempo(r, j), 2500);
  assert.equal(textoDeModo('contrarreloj', r, j), 'Tiempo 0:50');
  j.t = 60 * 150;
  assert.equal(agotado(r, j), true);
  assert.equal(segundosRestantes(r, j), 0);
  assert.equal(bonoDeTiempo(REGLAS['campaña'], j), 0);
  assert.equal(segundosRestantes(REGLAS['campaña'], j), null);
});

test('Arcade: el motor pasa solo del nivel 1 al 2 conservando puntos y vidas', () => {
  const j = crearJuego({ semilla: 3 });
  let pasos = 0;
  while (j.nivel === 1 && pasos++ < 20000) paso(j, pilotoInvulnerable(j));
  assert.equal(j.nivel, 2, 'sin pantallas intermedias: el motor encadena el nivel');
  assert.ok(j.puntos > 0 && j.vidas === 3);
});

test('los modos que no avanzan la campaña guardan récord y estadísticas pero no niveles, capítulos ni medallas', () => {
  const resultado = { puntos: 9000, vidas: 2, nivel: 10, fase: 'victoria', derribados: 40, total: 50, porcentaje: 80, avion: 'lh-classic', modo: 'boss-rush', jefe: 'Coloso' };
  const e = registrarResultado(estadoVacio(), resultado, { progreso: false }).estado;
  assert.deepEqual(e.progreso.completados, []);
  assert.equal(e.progreso.victoria, false);
  assert.deepEqual(e.medallas, {});
  assert.equal(e.progreso.nivelMax, 1);
  assert.equal(e.recordes[0].modo, 'boss-rush');
  assert.equal(e.estadisticas.mejorPuntuacion, 9000);
  const campana = registrarResultado(estadoVacio(), resultado).estado;
  assert.deepEqual(campana.progreso.completados, [10]);
});

test('el texto del indicador de modo describe cada modo y no dice nada en Campaña', () => {
  const j = crearJuego({ nivel: 10, semilla: 1 });
  assert.equal(textoDeModo('campaña', REGLAS['campaña'], j), '');
  assert.equal(textoDeModo('boss-rush', REGLAS['boss-rush'], j), 'Jefe 2 de 4');
  assert.equal(textoDeModo('supervivencia', REGLAS.supervivencia, j), 'Una vida');
  assert.equal(textoDeModo('arcade', REGLAS.arcade, j), 'Arcade 10/20');
  assert.equal(textoDeModo('entrenamiento', REGLAS.entrenamiento, j), 'Entrenamiento');
});
