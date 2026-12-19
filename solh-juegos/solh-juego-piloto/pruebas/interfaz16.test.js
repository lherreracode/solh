// Etapa 16 — lógica pura de la interfaz: pantallas, navegación, persistencia, progreso, medallas y accesibilidad.
// No se usa DOM global: todo lo que se prueba aquí se puede importar en Node.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

import { PANTALLAS, PANTALLAS_MENU, NIVELES, CAPITULOS, MODOS, AVIONES15, IDS_AVIONES, MEDALLAS, LOGROS, AJUSTES_POR_OMISION, CONTROLES_ORIGINALES, minijefeDeNivel, enemigosPrevistos, objetivosDe, ULTIMO_NIVEL } from '../ui/piloto/interfaz/datos.js';
import { ESQUEMA, FORMATO, CLAVE_ESTADO, LIMITE_BYTES, estadoVacio, normalizar, leerEstado, guardarEstado, exportarEstado, importarEstado, fusionar, borrarEstado } from '../ui/piloto/interfaz/estado.js';
import { crearHistorial } from '../ui/piloto/interfaz/navigation/historial.js';
import { crearNavegacion, esMenu, esPantallaValida } from '../ui/piloto/interfaz/navigation/navegacion.js';
import { nivelEstado, puedeJugar, avionDesbloqueado, condicionAvion, precisionDe, formatoPrecision, compararCondicion, medallasPara, resultadoDe, registrarResultado, evaluarLogros, resumenEstadisticas, resumenResultado, siguienteNivel, valorLogro } from '../ui/piloto/interfaz/progreso.js';
import { suave, progresoAnimado, prefiereReducidos } from '../ui/piloto/interfaz/animations/animaciones.js';
import { contraste } from '../ui/piloto/interfaz/accessibility/accesibilidad.js';
import { IDS_RENDERIZADOS, PANTALLAS_RENDER } from '../ui/piloto/interfaz/screens/pantallas.js';

const BASE = join(import.meta.dirname, '..');
const archivo = (...p) => join(BASE, ...p);

function almacen(datos = {}) {
  const mapa = new Map(Object.entries(datos));
  return {
    getItem: k => mapa.has(k) ? mapa.get(k) : null,
    setItem: (k, v) => mapa.set(k, String(v)),
    removeItem: k => mapa.delete(k),
    get mapa() { return mapa; },
  };
}

// -------------------------------------------------------------------------- inventario
test('las 18 pantallas del pedido existen y tienen un renderizador', () => {
  assert.equal(PANTALLAS.length, 18);
  assert.equal(new Set(PANTALLAS).size, 18);
  assert.deepEqual([...PANTALLAS], [
    'splash', 'menu', 'hangar', 'bloqueados', 'modo', 'mapa', 'mision', 'hud',
    'jefes', 'pausa', 'resultados', 'medallas', 'gameover', 'victoria',
    'records', 'logros', 'estadisticas', 'configuracion',
  ]);
  assert.deepEqual([...IDS_RENDERIZADOS].sort(), [...PANTALLAS].sort());
  assert.equal(Object.keys(PANTALLAS_RENDER).length, 18);
  assert.ok(PANTALLAS_MENU.includes('menu') && PANTALLAS_MENU.includes('pausa'));
  assert.ok(!PANTALLAS_MENU.includes('hud'));
});

test('la estructura del módulo está completa y las referencias originales se conservan', () => {
  for (const d of ['components', 'screens', 'navigation', 'animations', 'accessibility']) assert.ok(existsSync(archivo('ui/piloto/interfaz', d)), d);
  for (const f of ['index.js', 'estado.js', 'datos.js', 'progreso.js', 'theme.css', 'layout.css', 'responsive.css']) assert.ok(existsSync(archivo('ui/piloto/interfaz', f)), f);
  const originals = join(BASE, 'ui/piloto/sprites/interface/originals');
  assert.equal(readdirSync(originals).filter(x => x.endsWith('.png')).length, 12);
  assert.ok(existsSync(join(originals, 'README.txt')));
  const css = readFileSync(archivo('ui/piloto/interfaz/theme.css'), 'utf8');
  for (const color of ['#080D16', '#14243A', '#35465A', '#E9B83E', '#39BDF8', '#E44848']) assert.ok(css.includes(color), color);
  const responsive = readFileSync(archivo('ui/piloto/interfaz/responsive.css'), 'utf8');
  assert.ok(responsive.includes('prefers-reduced-motion'));
  assert.ok(responsive.includes('min-width: 900px'));
});

test('datos reales: 20 niveles, 4 capítulos, jefes en 5/10/15/20 y seis modos', () => {
  assert.equal(NIVELES.length, 20);
  assert.equal(ULTIMO_NIVEL, 20);
  assert.deepEqual(NIVELES.map(n => n.nombre), [
    'Mar abierto', 'Archipiélago', 'Arrecife', 'Bahía de las gaviotas', 'La fortaleza del mar',
    'Costa verde', 'Selva espesa', 'Río ancho', 'Manglar', 'El coloso de la selva',
    'Dunas', 'Oasis', 'Cañones', 'Tormenta de arena', 'El gigante del desierto',
    'Mar nocturno', 'Tormenta', 'Rayos', 'Último frente', 'La gran escuadra',
  ]);
  assert.deepEqual(CAPITULOS.map(c => c.nombre), ['Marítimo', 'Selva', 'Desierto', 'Nocturno']);
  assert.deepEqual([5, 10, 15, 20].map(n => NIVELES[n - 1].jefe), [1, 2, 3, 4]);
  assert.deepEqual([1, 2, 3, 4, 6].map(n => NIVELES[n - 1].jefe), [0, 0, 0, 0, 0]);
  assert.deepEqual(NIVELES.filter(n => n.jefe).map(n => n.nombreJefe), ['Poseidón', 'Coloso', 'Anubis', 'Omega']);
  assert.equal(MODOS.length, 6);
  assert.deepEqual(MODOS.map(m => m.id), ['campaña', 'arcade', 'supervivencia', 'boss-rush', 'contrarreloj', 'entrenamiento']);
  assert.ok(MODOS.every(m => m.implementado && !m.descripcion.includes('No implementado')));
  assert.equal(minijefeDeNivel(1), 'bombardero-pesado');
  assert.ok(minijefeDeNivel(6, true));
  assert.equal(minijefeDeNivel(5, true), null);
  assert.ok(objetivosDe(5).some(x => x.includes('Poseidón')));
  assert.ok(enemigosPrevistos(1).length > 0);
});

test('hangar: seis aeronaves reales y condiciones que no permiten compras', () => {
  assert.deepEqual(IDS_AVIONES, ['lh-classic', 'lh-thunder', 'lh-ghost', 'lh-viper', 'lh-phoenix', 'lh-omega']);
  assert.equal(Object.keys(AVIONES15).length, 6);
  assert.equal(AVIONES15['lh-classic'].desbloqueo.tipo, 'inicio');
  assert.equal(avionDesbloqueado('lh-thunder', { desbloqueados: ['lh-classic'] }), false);
  assert.equal(avionDesbloqueado('lh-thunder', { desbloqueados: ['lh-classic', 'lh-thunder'] }), true);
  const c = condicionAvion('lh-thunder', { desbloqueados: ['lh-classic'] }, { nivelMax: 4, capitulos: [] });
  assert.equal(c.desbloqueado, false);
  assert.ok(c.texto.includes('Poseidón'));
  assert.equal(condicionAvion('lh-classic', { desbloqueados: ['lh-classic'] }).desbloqueado, true);
});

// -------------------------------------------------------------------------- navegación
test('historial con tope, reemplazo y retroceso', () => {
  const h = crearHistorial({ limite: 3, inicio: 'splash' });
  assert.equal(h.actual, 'splash');
  h.empujar('menu'); h.empujar('hangar'); h.empujar('mapa');
  assert.deepEqual(h.entradas, ['menu', 'hangar', 'mapa']);
  assert.equal(h.retroceder(), 'hangar');
  h.reemplazar('mision');
  assert.equal(h.actual, 'mision');
  h.vaciar('menu');
  assert.deepEqual(h.entradas, ['menu']);
  assert.equal(h.retroceder(), null);
});

test('la navegación centraliza historial, foco y pausa real', () => {
  const eventos = [];
  const n = crearNavegacion({
    alSalir: (a, b) => eventos.push(['salir', a, b]),
    alEntrar: (a, b) => eventos.push(['entrar', a, b]),
    alPausar: id => eventos.push(['pausar', id]),
    alReanudar: id => eventos.push(['reanudar', id]),
  });
  assert.equal(n.actual, 'splash');
  assert.equal(n.pausado, true); // splash es menú
  assert.equal(n.ir('menu'), true);
  assert.equal(n.ir('menu'), false); // no duplica
  assert.equal(n.ir('nope'), false);
  n.ir('hud');
  assert.equal(n.pausado, false);
  n.ir('pausa');
  assert.equal(n.pausado, true);
  assert.equal(n.volver(), 'hud');
  assert.equal(n.pausado, false);
  n.reiniciar('menu');
  assert.deepEqual(n.historial, ['menu']);
  assert.ok(eventos.some(e => e[0] === 'pausar' && e[1] === 'pausa'));
  assert.ok(eventos.some(e => e[0] === 'reanudar' && e[1] === 'hud'));
  assert.equal(esMenu('pausa'), true);
  assert.equal(esMenu('hud'), false);
  assert.equal(esPantallaValida('resultados'), true);
});

// -------------------------------------------------------------------------- persistencia
test('estado vacío usa el esquema v1 y ajustes por omisión', () => {
  const e = estadoVacio();
  assert.equal(e.version, ESQUEMA);
  assert.equal(e.formato, FORMATO);
  assert.deepEqual(e.ajustes.controles, CONTROLES_ORIGINALES);
  assert.equal(e.progreso.nivelMax, 1);
  assert.deepEqual(e.flota.desbloqueados, ['lh-classic']);
  assert.ok(AJUSTES_POR_OMISION.graficos.escala === 2);
});

test('normalizar tolera JSON roto, prototipos y campos desconocidos', () => {
  const e = normalizar({ ajustes: { graficos: { modo: 'raro' } }, progreso: { nivelMax: 999 }, recordes: [{ puntos: -5 }], __proto__: { x: 1 } });
  assert.equal(e.ajustes.graficos.modo, 'mejorado');
  assert.equal(e.progreso.nivelMax, 20);
  assert.equal(e.recordes.length, 0);
  assert.equal(e.__proto__.x, undefined);
  assert.equal(normalizar(null).formato, FORMATO);
});

test('lee claves v1 y perfil v2 sin borrarlos', () => {
  const a = almacen({
    'solh.games.v1.piloto.best': '7777', 'solh.games.v1.piloto.level': '6',
    'solh.games.v1.piloto.mute': '1', 'solh.games.v1.piloto.graphics': 'clasico',
    'solh.games.v2.piloto.perfil': JSON.stringify({ version: 2, desbloqueados: ['lh-classic', 'lh-thunder'], campana: { nivelMax: 8, capitulos: [1] }, record: 9000 }),
  });
  const e = leerEstado(a);
  assert.equal(e.progreso.nivelMax, 8);
  assert.equal(e.ajustes.audio.mudo, true);
  assert.equal(e.ajustes.graficos.modo, 'clasico');
  assert.ok(e.flota.desbloqueados.includes('lh-thunder'));
  assert.ok(e.recordes.some(r => r.puntos === 9000));
  assert.equal(a.getItem('solh.games.v1.piloto.best'), '7777');
  guardarEstado(e, a);
  assert.equal(a.getItem('solh.games.v1.piloto.best'), '7777');
});

test('un JSON roto se migra desde las claves v1 y nunca lanza', () => {
  const a = almacen({ [CLAVE_ESTADO]: '{roto', 'solh.games.v1.piloto.best': '123', 'solh.games.v1.piloto.level': '3' });
  const e = leerEstado(a);
  assert.equal(e.estadisticas.mejorPuntuacion, 123);
  assert.equal(e.progreso.nivelMax, 3);
});

test('exportar/importar valida formato, versión, tamaño y sin ejecutar datos', () => {
  const base = normalizar({ progreso: { nivelMax: 5 } });
  const json = exportarEstado(base);
  const importado = importarEstado(json, { actual: estadoVacio() });
  assert.equal(importado.ok, true);
  assert.equal(importado.estado.progreso.nivelMax, 5);
  assert.equal(importarEstado('{', { actual: base }).ok, false);
  assert.equal(importarEstado('{"formato":"otro","version":1}', { actual: base }).ok, false);
  assert.equal(importarEstado('{"formato":"lh-piloto-interfaz","version":99}', { actual: base }).ok, false);
  assert.equal(importarEstado('x'.repeat(LIMITE_BYTES + 1), { actual: base }).ok, false);
  assert.equal(importarEstado('', { actual: base }).ok, false);
  globalThis.__lhInyeccion = 0;
  importarEstado('{"formato":"lh-piloto-interfaz","version":1,"legado":{"x":"globalThis.__lhInyeccion++"}}', { actual: base });
  assert.equal(globalThis.__lhInyeccion, 0);
  delete globalThis.__lhInyeccion;
});

test('importar fusiona sin borrar y respeta la confirmación para reemplazar', () => {
  const actual = normalizar({ progreso: { nivelMax: 9 }, ajustes: { audio: { general: 0.2 } } });
  const texto = exportarEstado(normalizar({ progreso: { nivelMax: 3 }, ajustes: { audio: { general: 1 } } }));
  const fusion = importarEstado(texto, { actual });
  assert.equal(fusion.estado.progreso.nivelMax, 9);
  assert.equal(fusion.estado.ajustes.audio.general, 0.2);
  const reemplazo = importarEstado(texto, { actual, reemplazar: true });
  assert.equal(reemplazo.estado.progreso.nivelMax, 3);
  const a = almacen({ [CLAVE_ESTADO]: exportarEstado(actual) });
  assert.equal(borrarEstado(a, false), false);
  assert.ok(a.getItem(CLAVE_ESTADO));
  assert.equal(borrarEstado(a, true), true);
  assert.equal(a.getItem(CLAVE_ESTADO), null);
});

test('récords conservan nivel, avión, modo, fecha y dificultad', () => {
  const e = normalizar({ recordes: [{ puntos: 4321, nivel: 7, avion: 'lh-ghost', modo: 'campaña', fecha: '2026-11-28T10:00:00.000Z', dificultad: 'experto' }] });
  assert.equal(e.recordes.length, 1);
  assert.equal(e.recordes[0].avion, 'lh-ghost');
  assert.equal(e.recordes[0].dificultad, 'experto');
  assert.equal(e.recordes[0].fecha, '2026-11-28T10:00:00.000Z');
});

// -------------------------------------------------------------------------- progreso
test('bloqueo por nivelMax real y sin saltos', () => {
  const p = { nivelMax: 4, completados: [1, 2, 3] };
  assert.equal(nivelEstado(1, p), 'completado');
  assert.equal(nivelEstado(4, p), 'disponible');
  assert.equal(nivelEstado(5, p), 'bloqueado');
  assert.equal(puedeJugar(5, p), false);
  assert.equal(nivelEstado(21, p), 'bloqueado');
  assert.equal(siguienteNivel(estadoVacio(), 1), null);
});

test('precisión solo con disparos e impactos reales; si no, guion bajo', () => {
  assert.equal(precisionDe({}), null);
  assert.equal(precisionDe({ disparos: 20 }), null);
  assert.equal(precisionDe({ impactos: 5 }), null);
  assert.equal(precisionDe({ disparos: 0, impactos: 0 }), null);
  assert.equal(precisionDe({ disparos: 10, impactos: 3 }), 0.3);
  assert.equal(precisionDe({ disparos: 10, impactos: 99 }), 1);
  assert.equal(formatoPrecision(null), '—');
  assert.equal(formatoPrecision(0.6), '60 %');
});

test('medallas: condiciones configurables y cuatro categorías', () => {
  assert.deepEqual([...new Set(MEDALLAS.map(m => m.categoria))].sort(), ['bronce', 'oro', 'plata', 'platino']);
  assert.equal(compararCondicion({ campo: 'puntos', op: '>=', valor: 100 }, { puntos: 100 }), true);
  assert.equal(compararCondicion({ campo: 'puntos', op: '>=', valor: 101 }, { puntos: 100 }), false);
  assert.equal(compararCondicion({ campo: 'precision', op: '>=', valor: .5 }, { precision: null }), false);
  assert.equal(compararCondicion({ todos: [{ campo: 'puntos', op: '>=', valor: 1 }, { campo: 'dificultad', op: '==', valor: 'experto' }] }, { puntos: 5, dificultad: 'experto' }), true);
  const ids = medallasPara({ puntos: 50000, vidas: 3, porcentaje: 95, precision: 0.7, dificultad: 'experto' });
  assert.equal(ids.length, 5);
  assert.ok(ids.includes('m-platino-experto'));
});

test('resultadoDe traduce solo datos reales del motor', () => {
  const j = { puntos: 1234, vidas: 2, nivel: 3, fase: 'completo', t: 600, potencia: 2, stats: { derribados: 8, total: 10 }, porcentaje: 80, bonus: 100, premiosNivel: { a: 1, b: 2 } };
  const r = resultadoDe(j);
  assert.equal(r.puntos, 1234);
  assert.equal(r.derribados, 8);
  assert.equal(r.porcentaje, 80);
  assert.equal(r.premios, 3);
  assert.equal(r.precision, null);
  assert.ok(!('disparos' in r));
  const r2 = resultadoDe(j, { disparos: 50, impactos: 20 });
  assert.equal(r2.precision, 0.4);
  const filas = resumenResultado(r);
  assert.ok(filas.some(([k, v]) => k === 'Precisión' && v === '—'));
  assert.ok(filas.some(([k, v]) => k === 'Disparos realizados' && v === '—'));
});

test('registrarResultado guarda récord, medallas, progreso y estadísticas reales', () => {
  const r = resultadoDe({ puntos: 5000, vidas: 2, nivel: 2, fase: 'completo', stats: { derribados: 9, total: 10 }, porcentaje: 90 }, { fecha: '2026-01-01T00:00:00.000Z' });
  const { estado: e, medallas, nuevoRecord } = registrarResultado(estadoVacio(), r);
  assert.equal(e.progreso.nivelMax, 3);
  assert.deepEqual(e.progreso.completados, [2]);
  assert.equal(e.estadisticas.enemigos, 9);
  assert.equal(e.estadisticas.mejorPuntuacion, 5000);
  assert.equal(e.recordes.length, 1);
  assert.equal(e.recordes[0].avion, 'lh-classic');
  assert.equal(e.recordes[0].modo, 'campaña');
  assert.ok(medallas.includes('m-oro-derribos'));
  assert.equal(nuevoRecord, true);
  const deNuevo = registrarResultado(e, r);
  assert.equal(deNuevo.nuevoRecord, false);
  assert.equal(deNuevo.estado.recordes.length, 2);
});

test('logros: eventos reales, progreso, fecha y sin duplicados', () => {
  const estado = normalizar({ estadisticas: { enemigos: 120 } });
  const r = evaluarLogros(estado, { tipo: 'partida' });
  assert.ok(r.nuevos.includes('primer-vuelo'));
  assert.ok(r.estado.logros['primer-vuelo'].fecha);
  const fecha = r.estado.logros['primer-vuelo'].fecha;
  const r2 = evaluarLogros(r.estado, { tipo: 'partida', fecha: '2030-01-01T00:00:00.000Z' });
  assert.equal(r2.estado.logros['primer-vuelo'].fecha, fecha);
  assert.equal(valorLogro('enemigos', estado), 120);
  assert.equal(valorLogro('precision', estado, { disparos: 10, impactos: 7 }), 0.7);
  assert.equal(valorLogro('capitulo', estado, { objetivo: 2 }), 0);
  assert.equal(LOGROS.length, 17);
});

test('estadísticas muestran «—» si el motor no.registra disparos, impactos ni rizos', () => {
  const filas = resumenEstadisticas(estadoVacio());
  const porEtiqueta = Object.fromEntries(filas.map(f => [f.etiqueta, f.valor]));
  assert.equal(porEtiqueta['Disparos realizados'], '—');
  assert.equal(porEtiqueta['Impactos'], '—');
  assert.equal(porEtiqueta['Precisión'], '—');
  assert.equal(porEtiqueta['Rizos utilizados'], '—');
  assert.equal(porEtiqueta['Habilidades activadas'], '—');
  assert.equal(porEtiqueta['Enemigos destruidos'], 0);
  assert.equal(porEtiqueta['Progreso de campaña'], '0 de 20');
});

// -------------------------------------------------------------------------- animación y accesibilidad
test('animaciones puras y movimiento reducido sin DOM', () => {
  assert.equal(suave(0), 0);
  assert.equal(suave(1), 1);
  assert.ok(suave(0.5) === 0.5);
  assert.deepEqual([...progresoAnimado(0, 10, 1)], [10]);
  const valores = [...progresoAnimado(0, 10, 5)];
  assert.equal(valores.length, 6);
  assert.equal(valores[0], 0);
  assert.equal(valores.at(-1), 10);
  assert.equal(prefiereReducidos(), false);
});

test('paleta con contraste AA para el texto principal', () => {
  const c = contraste('#080D16', '#F4F7FB');
  assert.ok(c.aa);
  assert.ok(c.razon > 12);
  const dorado = contraste('#080D16', '#E9B83E');
  assert.ok(dorado.aa);
  const alerta = contraste('#080D16', '#E44848');
  assert.ok(alerta.razon > 3);
});

test('la fila de pausa deja espacio para el marcador superior del lienzo', () => {
  const css = readFileSync(archivo('ui', 'piloto', 'interfaz', 'layout.css'), 'utf8');
  const fila = css.match(/\.lh-hud__fila\s*\{([^}]+)\}/)?.[1] ?? '';
  const margen = Number(fila.match(/\btop:\s*calc\(([\d.]+)%\s*\+/)?.[1]);
  assert.ok(margen >= (9 / 320) * 100);
});
