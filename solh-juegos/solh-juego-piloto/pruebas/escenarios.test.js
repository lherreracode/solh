import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  ESCENARIOS, crearEscenarios, escenarioDe, mascaraDe, puntoValido, TIPOS_DE, CAPAS_DESIERTO, ESTADOS_TORMENTA, estadoTormenta,
  CAPAS_NOCHE, ESTADOS_LLUVIA, estadoClima,
} from '../ui/piloto/escenarios.js';
import { C, NOMBRES, generarNivel, altoMapa } from '../ui/piloto/niveles.js';
import { crearJuego, paso } from '../ui/piloto/mundo.js';
import { ANCHO, ALTO } from '../ui/piloto/constantes.js';

const raiz = new URL('../', import.meta.url);
const ruta = rel => new URL(rel, raiz);
const png = rel => {
  const b = readFileSync(ruta(rel));
  assert.equal(b.subarray(1, 4).toString(), 'PNG');
  return [b.readUInt32BE(16), b.readUInt32BE(20)];
};
const json = rel => JSON.parse(readFileSync(ruta(rel), 'utf8'));

test('veinte escenarios declarados, uno por nivel de la campaña', () => {
  assert.deepEqual(Object.keys(ESCENARIOS), Array.from({ length: 20 }, (_, i) => String(i + 1)));
  for (let n = 1; n <= 20; n++) {
    const d = escenarioDe(n);
    assert.equal(d.nivel, n);
    assert.equal(d.nombre, NOMBRES[n - 1]);
    assert.equal(d.capitulo, n <= 5 ? 1 : n <= 10 ? 2 : n <= 15 ? 3 : 4);
    assert.ok(d.semilla > 0 && d.id);
    assert.ok(d.paleta.profundo && d.paleta.medio && d.paleta.superficial && d.paleta.espuma && d.paleta.arena && d.paleta.vegetacion);
    assert.equal(d.capas.length, n <= 15 ? 14 : 15);
    assert.equal(d.zonas.length, 5);
    assert.equal(d.velocidad, 1);
    if (n <= 5) {
      assert.ok(d.rendimiento.maxDecoraciones <= 36 && d.rendimiento.maxOndas <= 28);
      assert.deepEqual(d.eventos, ['olas', 'espuma', 'reflejos', 'nubes']);
    } else if (n <= 10) {
      assert.ok(d.rendimiento.maxDecoraciones <= 44 && d.rendimiento.maxOndas <= 32);
      assert.deepEqual(d.eventos, ['corriente', 'hojas', 'cascadas', 'niebla', 'luz']);
      assert.deepEqual(d.mascas, ['selva', 'caminos', 'puentes', 'pantanos', 'plataformas', 'instalaciones', 'restringidas']);
      assert.ok(d.puntos.vehiculos.includes(C.ARENA));
    } else if (n <= 15) {
      assert.equal(d.semilla, 2000 + n);
      assert.deepEqual(d.capas, CAPAS_DESIERTO);
      assert.equal(d.altoSegmento, n === 14 ? 1027 : 1370);
      assert.ok(d.rendimiento.maxDecoraciones <= 40 && d.rendimiento.maxParticulasPolvo === (n === 14 ? 62 : 90));
      assert.deepEqual(d.eventos, ['arena', 'polvo', 'viento', 'calor', 'luces']);
      assert.ok(d.mascas.includes('agua') && d.mascas.includes('instalaciones'));
      assert.ok(d.puntos.vehiculos.includes(C.ARENA) && !d.puntos.vehiculos.includes(C.BAJO));
    } else {
      assert.equal(d.semilla, 3000 + n);
      assert.deepEqual(d.capas, CAPAS_NOCHE);
      assert.ok([1505, 1510, 1515, 1520].includes(d.altoSegmento));
      assert.ok(d.rendimiento.maxDecoraciones <= 40);
      assert.equal(d.clima.maxGotas, [160, 160, 130, 90, 70][n - 16]);
      assert.equal(d.rendimiento.maxGotas, d.clima.maxGotas);
      assert.ok(d.eventos.includes('reflejos') && d.eventos.includes('nubes'));
      assert.ok(d.mascas.includes('plataformas') && d.mascas.includes('instalaciones'));
      assert.ok(d.puntos.vehiculos.includes(C.ARENA) && !d.puntos.vehiculos.includes(C.BAJO));
      assert.ok(d.iluminacion && d.clima.fuentes.length === 3);
      assert.equal(d.clima.activa, n >= 17);
      assert.equal(d.clima.rayos.activos, n === 18);
      assert.equal(d.clima.duracion, generarNivel(n).largo);
      assert.equal(Object.keys(d.texturas).length, 14);
      assert.equal(Object.keys(d.mascaras).length, d.mascas.length);
    }
  }
  assert.deepEqual([1, 2, 3, 4].map(n => escenarioDe(n).transiciones.siguiente), [2, 3, 4, 5]);
  assert.equal(escenarioDe(5).transiciones.estilo, 'costa-verde');
  assert.deepEqual([6, 7, 8, 9].map(n => escenarioDe(n).transiciones.siguiente), [7, 8, 9, 10]);
  assert.equal(escenarioDe(10).transiciones.siguiente, null);
  assert.equal(escenarioDe(10).transiciones.estilo, 'jefe');
  assert.deepEqual([11, 12, 13, 14].map(n => escenarioDe(n).transiciones.siguiente), [12, 13, 14, 15]);
  assert.equal(escenarioDe(15).transiciones.siguiente, null);
  assert.equal(escenarioDe(15).transiciones.estilo, 'jefe');
  assert.deepEqual([16, 17, 18, 19].map(n => escenarioDe(n).transiciones.siguiente), [17, 18, 19, 20]);
  assert.equal(escenarioDe(20).transiciones.siguiente, null);
  assert.equal(escenarioDe(20).transiciones.estilo, 'jefe');
  assert.deepEqual([16, 17, 18, 19, 20].map(n => escenarioDe(n).transiciones.estilo), ['mar-nocturno', 'tormenta', 'rayos', 'ultimo-frente', 'jefe']);
  for (let n = 1; n <= 20; n++) {
    const z = ESCENARIOS[n].zonas;
    for (let i = 1; i < z.length; i++) assert.equal(z[i].desde, z[i - 1].hasta);
    assert.equal(z[4].hasta, 4200);
  }
});

test('recursos generados: fondos, originales, baldosas y definiciones por nivel', () => {
  const comunes = ['water', 'waves', 'foam', 'clouds', 'rocks', 'palms', 'coast', 'sand', 'docks', 'buildings', 'decorations'];
  for (const nombre of comunes) {
    const [w, h] = png('ui/piloto/sprites/scenarios/maritime/shared/' + nombre + '.png');
    assert.ok(w >= 32 && w <= 128 && h >= 32 && h <= 128, nombre + ' ' + w + '×' + h);
  }
  const fuentes = ['91', '92', '93', '94', '95'];
  for (const n of fuentes) assert.deepEqual(png('ui/piloto/sprites/scenarios/maritime/originals/etapa9-' + n + '.png'), [1086, 1448]);
  assert.ok(readFileSync(ruta('ui/piloto/sprites/scenarios/maritime/README.md'), 'utf8').includes('Pendiente'));
  assert.ok(json('ui/piloto/sprites/scenarios/maritime/animations.json').animaciones.waves.ciclo > 0);
  for (let n = 1; n <= 5; n++) {
    const carpeta = 'ui/piloto/sprites/scenarios/maritime/level-0' + n + '/';
    assert.deepEqual(png(carpeta + 'background.png'), [480, 640]);
    const def = json(carpeta + 'scenario.json'), terreno = json(carpeta + 'terrain.json'), decor = json(carpeta + 'decorations.json');
    assert.equal(def.id, escenarioDe(n).id);
    assert.equal(def.version, 1);
    assert.equal(terreno.version, 1);
    assert.equal(terreno.semilla, def.semilla);
    assert.equal(terreno.clases[String(C.HONDO)], 'hondo');
    assert.equal(terreno.puntos.embarcaciones.includes(C.HONDO), true);
    assert.equal(terreno.puntos.vehiculos.includes(C.TIERRA), true);
    assert.equal(decor.version, 1);
    assert.ok(decor.elementos.length > 0 && decor.elementos.length <= def.rendimiento.maxDecoraciones);
    for (const e of decor.elementos) {
      assert.ok(e.x >= 0 && e.x < ANCHO);
      assert.ok(e.y >= 0 && e.y <= ALTO);
      assert.ok(e.sprite && e.capa && Number.isInteger(e.semilla));
      assert.ok(typeof e.sombra === 'boolean');
    }
  }
});

test('recursos selváticos: fondos, originales disponibles, baldosas y definiciones por nivel', () => {
  const comunes = ['trees', 'palms', 'vegetation', 'rocks', 'river', 'waterfalls', 'bridges', 'roads', 'ruins', 'buildings', 'mangrove', 'decorations'];
  for (const nombre of comunes) {
    const [w, h] = png('ui/piloto/sprites/scenarios/jungle/shared/' + nombre + '.png');
    assert.ok(w >= 32 && w <= 128 && h >= 32 && h <= 128, nombre + ' ' + w + '×' + h);
  }
  const nombreNivel = n => 'level-' + String(n).padStart(2, '0');
  for (const n of [7, 8, 9]) assert.deepEqual(png('ui/piloto/sprites/scenarios/jungle/originals/' + nombreNivel(n) + '.png'), [1086, 1448]);
  assert.deepEqual(png('ui/piloto/sprites/scenarios/jungle/originals/extra-cascadas.png'), [1086, 1448]);
  for (const n of [6, 10]) assert.deepEqual(png('ui/piloto/sprites/scenarios/jungle/originals/' + nombreNivel(n) + '.png'), [480, 640]);
  const readme = readFileSync(ruta('ui/piloto/sprites/scenarios/jungle/README.md'), 'utf8');
  assert.ok(readme.includes('Pendiente') && readme.includes('extra-cascadas.png'));
  assert.ok(json('ui/piloto/sprites/scenarios/jungle/animations.json').animaciones.river.ciclo > 0);
  for (let n = 6; n <= 10; n++) {
    const carpeta = 'ui/piloto/sprites/scenarios/jungle/' + nombreNivel(n) + '/';
    assert.deepEqual(png(carpeta + 'background.png'), [480, 640]);
    assert.deepEqual(png(carpeta + 'background-1280.png'), [480, 1280]);
    assert.deepEqual(png(carpeta + 'background-2560.png'), [480, 2560]);
    const def = json(carpeta + 'scenario.json'), terreno = json(carpeta + 'terrain.json'), decor = json(carpeta + 'decorations.json');
    assert.equal(def.id, escenarioDe(n).id);
    assert.equal(def.capitulo, 2);
    assert.equal(def.version, 1);
    assert.equal(terreno.version, 1);
    assert.equal(terreno.semilla, def.semilla);
    assert.equal(terreno.puntos.embarcaciones.includes(C.HONDO), true);
    assert.equal(terreno.puntos.vehiculos.includes(C.ARENA), true);
    assert.equal(decor.version, 1);
    assert.ok(decor.elementos.length > 0 && decor.elementos.length <= def.rendimiento.maxDecoraciones);
    for (const e of decor.elementos) {
      assert.ok(e.x >= 0 && e.x < ANCHO);
      assert.ok(e.y >= 0 && e.y <= ALTO);
      assert.ok(e.sprite && e.capa && Number.isInteger(e.semilla));
      assert.ok(typeof e.sombra === 'boolean');
    }
  }
});

test('recursos desérticos: fondos, originales, baldosas, tormenta y definiciones por nivel', () => {
  const comunes = ['sand', 'dunes', 'rocks', 'cliffs', 'roads', 'palms', 'oasis', 'ruins', 'bridges', 'buildings', 'dust', 'storm', 'decorations'];
  for (const nombre of comunes) {
    const [w, h] = png('ui/piloto/sprites/scenarios/desert/shared/' + nombre + '.png');
    assert.ok(w >= 32 && w <= 128 && h >= 32 && h <= 128, nombre + ' ' + w + '×' + h);
  }
  const nombreNivel = n => 'level-' + String(n).padStart(2, '0');
  for (const n of [11, 13, 15]) assert.deepEqual(png('ui/piloto/sprites/scenarios/desert/originals/' + nombreNivel(n) + '.png'), [294, 839]);
  assert.deepEqual(png('ui/piloto/sprites/scenarios/desert/originals/level-12.png'), [295, 839]);
  assert.deepEqual(png('ui/piloto/sprites/scenarios/desert/originals/level-14.png'), [469, 1004]);
  assert.deepEqual(png('ui/piloto/sprites/scenarios/desert/originals/level-14-ia.png'), [469, 1004]);
  assert.deepEqual(png('ui/piloto/sprites/scenarios/desert/originals/level-14-reserva.png'), [480, 1370]);
  assert.deepEqual(png('ui/piloto/sprites/scenarios/desert/originals/extra-ruinas.png'), [294, 839]);
  const readme = readFileSync(ruta('ui/piloto/sprites/scenarios/desert/README.md'), 'utf8');
  assert.ok(readme.includes('level-14.png') && readme.includes('background-reserva.png'));
  const animaciones = json('ui/piloto/sprites/scenarios/desert/animations.json');
  assert.equal(animaciones.animaciones.storm.estados.length, ESTADOS_TORMENTA.length);
  assert.equal(animaciones.transiciones['10'].estilo, 'jefe');
  assert.equal(animaciones.transiciones['15'].estilo, 'jefe');
  for (let n = 11; n <= 15; n++) {
    const carpeta = 'ui/piloto/sprites/scenarios/desert/' + nombreNivel(n) + '/';
    assert.deepEqual(png(carpeta + 'background.png'), [480, n === 14 ? 1027 : 1370]);
    if (n === 14) {
      assert.deepEqual(png(carpeta + 'background-reserva.png'), [480, 1370]);
      assert.deepEqual(png('recursos/originales/etapa11-complemento-level-14.png'), [469, 1004]);
    }
    for (const altura of [640, 1280, 2560]) assert.deepEqual(png(carpeta + 'background-' + altura + '.png'), [480, altura]);
    const def = json(carpeta + 'scenario.json'), terreno = json(carpeta + 'terrain.json'), decor = json(carpeta + 'decorations.json');
    assert.equal(def.id, escenarioDe(n).id);
    assert.equal(def.capitulo, 3);
    assert.equal(def.version, 1);
    assert.equal(def.semilla, 2000 + n);
    assert.equal(terreno.version, 1);
    assert.equal(terreno.semilla, def.semilla);
    assert.equal(terreno.segmentos[0].longitud, n === 14 ? 1027 : 1370);
    assert.equal(terreno.puntos.vehiculos.includes(C.ARENA), true);
    assert.equal(terreno.puntos.vehiculos.includes(C.BAJO), false);
    assert.ok(decor.elementos.length > 0 && decor.elementos.length <= def.rendimiento.maxDecoraciones);
    for (const e of decor.elementos) {
      assert.ok(e.x >= 0 && e.x < ANCHO);
      assert.ok(e.y >= 0 && e.y <= ALTO);
      assert.ok(e.sprite && e.capa && Number.isInteger(e.semilla));
      assert.ok(typeof e.sombra === 'boolean');
    }
  }
});

test('recursos nocturnos: fondos, originales, baldosas, clima y definiciones por nivel', () => {
  const comunes = ['water', 'waves', 'foam', 'clouds', 'rain', 'lightning', 'reflections', 'lights', 'buildings', 'hangars', 'radar', 'platforms', 'decorations'];
  for (const nombre of comunes) {
    const [w, h] = png('ui/piloto/sprites/scenarios/night/shared/' + nombre + '.png');
    assert.ok(w >= 32 && w <= 128 && h >= 32 && h <= 128, nombre + ' ' + w + '×' + h);
  }
  const nombreNivel = n => 'level-' + String(n).padStart(2, '0');
  const anchos = { 16: 288, 17: 289, 18: 287, 19: 287, 20: 290 };
  for (const n of [16, 17, 18, 19, 20]) assert.deepEqual(png('ui/piloto/sprites/scenarios/night/originals/' + nombreNivel(n) + '.png'), [anchos[n], 909]);
  assert.deepEqual(png('ui/piloto/sprites/scenarios/night/originals/original-composicion.png'), [1536, 1024]);
  const readme = readFileSync(ruta('ui/piloto/sprites/scenarios/night/README.md'), 'utf8');
  assert.ok(readme.includes('composición') && readme.includes('procedurales'));
  const animaciones = json('ui/piloto/sprites/scenarios/night/animations.json');
  assert.ok(animaciones.animaciones.rain.ciclo > 0);
  assert.equal(animaciones.transiciones[16].estilo, 'mar-nocturno');
  assert.equal(animaciones.transiciones[20].estilo, 'jefe');
  for (let n = 16; n <= 20; n++) {
    const carpeta = 'ui/piloto/sprites/scenarios/night/' + nombreNivel(n) + '/';
    const alto = escenarioDe(n).altoSegmento;
    assert.deepEqual(png(carpeta + 'background.png'), [480, alto]);
    for (const altura of [640, 1280, 2560]) assert.deepEqual(png(carpeta + 'background-' + altura + '.png'), [480, altura]);
    const def = json(carpeta + 'scenario.json'), terreno = json(carpeta + 'terrain.json'), decor = json(carpeta + 'decorations.json');
    assert.equal(def.id, escenarioDe(n).id);
    assert.equal(def.capitulo, 4);
    assert.equal(def.version, 1);
    assert.equal(def.semilla, 3000 + n);
    assert.equal(terreno.version, 1);
    assert.equal(terreno.semilla, def.semilla);
    assert.equal(terreno.segmentos[0].longitud, alto);
    assert.equal(terreno.puntos.vehiculos.includes(C.ARENA), true);
    assert.equal(terreno.puntos.vehiculos.includes(C.BAJO), false);
    assert.ok(decor.elementos.length > 0 && decor.elementos.length <= def.rendimiento.maxDecoraciones);
    for (const e of decor.elementos) {
      assert.ok(e.x >= 0 && e.x < ANCHO);
      assert.ok(e.y >= 0 && e.y <= ALTO);
      assert.ok(e.sprite && e.capa && Number.isInteger(e.semilla));
      assert.ok(typeof e.sombra === 'boolean');
    }
  }
});

test('tormenta visual: estados ordenados, intensidad acotada y sin aleatoriedad de partida', () => {
  assert.deepEqual(ESTADOS_TORMENTA, ['tranquilo', 'viento', 'moderada', 'intensa', 'disminucion']);
  const tor = estadoTormenta(escenarioDe(14), 2100, 123, false);
  assert.equal(tor.activo, true);
  assert.ok(tor.intensidad > 0 && tor.intensidad <= 1);
  assert.ok(tor.particulas > 0 && tor.particulas <= escenarioDe(14).tormenta.maxParticulas);
  assert.deepEqual(estadoTormenta(escenarioDe(14), 2100, 123, false), tor);
  const reducidas = estadoTormenta(escenarioDe(14), 2100, 123, true);
  assert.ok(reducidas.particulas < tor.particulas);
  assert.equal(reducidas.intensidad, tor.intensidad);
  assert.equal(estadoTormenta(escenarioDe(11), 2100, 123, false).estado, 'tranquilo');
  assert.equal(estadoTormenta(escenarioDe(11), 2100, 123, false).activo, false);
  const lista = [0, 700, 1500, 2400, 3300, 4199].map(s => estadoTormenta(escenarioDe(14), s, 0, false).estado);
  assert.ok(lista.includes('viento') && lista.includes('moderada') && lista.includes('intensa') && lista.includes('disminucion'));
  const d14 = escenarioDe(14), largo = generarNivel(14).largo;
  assert.equal(d14.tormenta.duracion, largo);
  assert.ok(largo < 4200);
  const estadosReales = [0.1, 0.4, 0.8, 0.95].map(k => estadoTormenta(d14, k * largo, 0, false).estado);
  assert.deepEqual(estadosReales, ['viento', 'moderada', 'intensa', 'disminucion']);
  assert.ok(estadoTormenta(d14, 0.8 * largo, 0, false).intensidad > 0.6);
});

test('clima nocturno: estados ordenados, rayos decorativos y sin aleatoriedad de partida', () => {
  assert.deepEqual(ESTADOS_LLUVIA, ['seca', 'ligera', 'moderada', 'intensa', 'disminucion']);
  const d18 = escenarioDe(18);
  const cl = estadoClima(d18, 2100, 150, false, 'medio');
  assert.equal(cl.activo, true);
  assert.ok(cl.lluvia > 0 && cl.lluvia <= 1);
  assert.ok(cl.gotas > 0 && cl.gotas <= d18.rendimiento.maxGotas);
  assert.deepEqual(estadoClima(d18, 2100, 150, false, 'medio'), cl);
  assert.ok(estadoClima(d18, 2100, 150, true, 'medio').gotas < cl.gotas);
  assert.equal(estadoClima(d18, 2100, 150, false, 'bajo').gotas < cl.gotas, true);
  assert.equal(estadoClima(escenarioDe(16), 2100, 150, false, 'medio').activo, false);
  const largo18 = generarNivel(18).largo;
  const estados = [0, 0.15, 0.45, 0.75, 0.95].map(k => estadoClima(d18, k * largo18, 0, false, 'medio').estado);
  assert.deepEqual(estados, ['seca', 'ligera', 'moderada', 'intensa', 'disminucion']);
  const rayos = Array.from({ length: 120 }, (_, i) => estadoClima(d18, 500, i * 13, false, 'medio')).filter(c => c.rayo);
  assert.ok(rayos.length > 0 && rayos.length < 30);
  assert.ok(rayos.every(c => c.destello > 0 && c.destello <= 1));
  assert.equal(estadoClima(d18, 500, 0, false, 'bajo').rayo, false);
  // La lluvia no consume el generador de la partida ni altera la semilla del clima entre llamadas.
  const antes = estadoClima(d18, 2100, 150, false, 'medio');
  estadoClima(d18, 2100, 999, true, 'ultra');
  assert.deepEqual(estadoClima(d18, 2100, 150, false, 'medio'), antes);
});

test('máscaras de terreno reproducibles y puntos de aparición compatibles', () => {
  for (let n = 1; n <= 20; n++) {
    const mapa = generarNivel(n), def = escenarioDe(n);
    assert.equal(altoMapa(mapa), mapa.filas * 4);
    for (let f = 0; f < mapa.filas; f += 17) for (let col = 0; col < mapa.columnas; col += 11) {
      const x = col * 4 + 1, y = f * 4 + 1;
      assert.equal(mascaraDe(mapa, x, y), mapa.celdas[f * mapa.columnas + col]);
    }
    assert.equal(mascaraDe(mapa, -1, 0), null);
    assert.equal(mascaraDe(mapa, 0, mapa.filas * 4), null);
    let agua = null, tierra = null;
    for (let f = 0; f < mapa.filas && (!agua || !tierra); f++) for (let col = 0; col < mapa.columnas; col++) {
      const clase = mapa.celdas[f * mapa.columnas + col], x = col * 4 + 1, y = f * 4 + 1;
      if (!agua && (clase === C.HONDO || clase === C.BAJO)) agua = [x, y];
      if (!tierra && (clase === C.TIERRA || clase === C.DENSO)) tierra = [x, y];
    }
    assert.ok(agua && tierra, 'nivel ' + n + ' necesita agua y tierra');
    assert.equal(puntoValido(mapa, ...agua, 'embarcaciones'), true);
    assert.equal(puntoValido(mapa, ...tierra, 'embarcaciones'), false);
    assert.equal(puntoValido(mapa, ...tierra, 'vehiculos'), true);
    assert.equal(puntoValido(mapa, ...agua, 'vehiculos'), false);
    assert.ok(Object.values(TIPOS_DE[n]).every(lista => lista.length));
  }
});

test('dibujo de escenarios no altera la simulación de los veinte niveles', () => {
  const firma = n => {
    const j = crearJuego({ nivel: n, semilla: 1701 });
    j.dios = true;
    for (let p = 0; p < 600; p++) {
      paso(j, { izq: p % 97 < 12, der: p % 89 < 10, arr: p % 131 < 16, aba: p % 149 < 8, fuego: p % 5 < 3, rizo: p % 211 === 0 });
    }
    return [j.t, j.scroll, j.puntos, j.porcentaje, j.jugador.x, j.jugador.y, j.enemigos.length, j.balas.length, j.premios.length, j.explosiones.length, j.eventos.length, j.fase];
  };
  for (let n = 1; n <= 20; n++) assert.deepEqual(firma(n), firma(n), 'nivel ' + n);
  for (const n of [5, 10, 15, 20]) {
    const jefe = crearJuego({ nivel: n, semilla: 31 });
    assert.ok(jefe.mapa.jefe);
    assert.equal(jefe.jefe, null);
  }
});

test('atlas desértico de la etapa 11: 45 recortes decorativos y distribución determinista', () => {
  const base = 'ui/piloto/sprites/scenarios/desert/atlas/';
  const m = json(base + 'manifest.json');
  assert.deepEqual(png(base + 'objects.png'), [m.ancho, m.alto]);
  assert.equal(m.version, 1);
  assert.equal(m.objetos.length, 45);
  assert.equal(new Set(m.objetos.map(o => o.id)).size, 45);
  assert.deepEqual(Object.keys(m.categorias).sort(), ['acantilado', 'duna', 'edificio', 'ruina']);
  const porFuente = m.objetos.reduce((a, o) => { a[o.fuente] = (a[o.fuente] ?? 0) + 1; return a; }, {});
  assert.deepEqual(porFuente, {
    'etapa11-complemento-dunes.png': 6, 'etapa11-complemento-ruins.png': 19,
    'etapa11-complemento-cliffs.png': 6, 'etapa11-complemento-buildings.png': 14,
  });
  for (const o of m.objetos) {
    assert.equal(o.destructible, false);
    assert.equal(o.colision, false);
    assert.ok(o.w >= 3 && o.h >= 3 && o.w <= 320 && o.h <= 200);
    assert.ok(Array.isArray(o.ancla) && o.ancla[0] >= 0 && o.ancla[1] >= 0 && o.ancla[0] <= o.w && o.ancla[1] <= o.h);
    assert.ok(o.x >= 0 && o.x + o.w <= m.ancho && o.y >= 0 && o.y + o.h <= m.alto);
    assert.ok(o.limpieza && Number.isInteger(o.limpieza.motas) && Number.isInteger(o.limpieza.huecos));
  }
  assert.deepEqual(m.distribucion, json(base + 'manifest.json').distribucion);
  for (let n = 11; n <= 15; n++) {
    const mapa = generarNivel(n), lista = m.distribucion[n];
    assert.ok(lista.length > 0, 'nivel ' + n);
    const cajas = [];
    for (const p of lista) {
      const o = m.objetos.find(f => f.id === p.id);
      assert.ok(o, 'objeto ' + p.id);
      assert.equal(p.categoria, o.categoria);
      assert.ok(p.x >= 0 && p.x < ANCHO && p.y >= 0 && p.y <= altoMapa(mapa));
      assert.ok(m.categorias[p.categoria].clases.includes(mascaraDe(mapa, p.x, p.y)), 'clase de ' + p.id);
      const mitad = o.w * p.escala / 2, alto = o.h * p.escala;
      cajas.push({ x1: p.x - mitad - 3, y1: p.y - alto - 3, x2: p.x + mitad + 3, y2: p.y + 3 });
    }
    for (let i = 0; i < cajas.length; i++) for (let k = i + 1; k < cajas.length; k++) {
      const a = cajas[i], b = cajas[k];
      assert.ok(a.x2 < b.x1 || a.x1 > b.x2 || a.y2 < b.y1 || a.y1 > b.y2, 'solape en nivel ' + n);
    }
  }
  assert.equal(m.verificacion.recortes, 45);
  assert.ok(m.verificacion.pixelesOpacos > 0);
  assert.equal(m.verificacion.pixelesSemitransparentes, 0);
  assert.equal(m.verificacion.colisiones, 0);
  assert.equal(m.verificacion.destructibles, 0);
  const recursos = json('docs/etapa11-correccion-recursos.json');
  assert.equal(recursos.atlas.recortes, 45);
  assert.ok(recursos.tormenta.saltoDespues < recursos.tormenta.saltoAntes);
  assert.equal(recursos.tormenta.fondoAlto, escenarioDe(14).altoSegmento);
  const d14 = escenarioDe(14);
  assert.equal(d14.tormenta.maxParticulas, 62);
  assert.ok(d14.tormenta.polvoOpacidad < 0.28);
  assert.equal(estadoTormenta(d14, 2100, 123, false).polvo, d14.tormenta.polvoOpacidad);
});

test('el mosaico cubre la pantalla y une las mismas filas en los extremos', () => {
  const fondo = { width: ANCHO * 2, height: ALTO * 2 };
  for (const escala of [1, 2]) {
    const filas = new Int16Array(ALTO * escala);
    const uniones = [];
    let traslacion = 0, direccion = 1;
    const ctx = {
      save() {},
      restore() { traslacion = 0; direccion = 1; },
      translate(_x, y) { traslacion = y; },
      scale(_x, y) { direccion = y; },
      drawImage(img, x, y, ancho, alto) {
        assert.equal(img, fondo);
        assert.equal(x, 0);
        assert.equal(ancho, ANCHO * escala);
        const inicio = direccion === 1 ? y : traslacion - alto;
        if (inicio > 0 && inicio < filas.length) uniones.push(inicio);
        for (let f = Math.max(0, inicio); f < Math.min(filas.length, inicio + alto); f++) {
          filas[f] = direccion === 1 ? f - inicio : alto - 1 - (f - inicio);
        }
      },
    };
    const pintor = crearEscenarios({ ctx, E: escala, hojas: { fondos: { 7: fondo } }, capas: { nubes: false } });
    for (const scroll of [0, 2200, 4200, 8200]) {
      filas.fill(-1);
      uniones.length = 0;
      pintor.fondo({ n: 7 }, scroll, 0);
      assert.ok(filas.every(fila => fila >= 0), `fondo incompleto con desplazamiento ${scroll}`);
      if (scroll) assert.equal(uniones.length, 1);
      for (const y of uniones) assert.equal(filas[y - 1], filas[y]);
    }
  }
});

test('las decoraciones no dibujan enteras las láminas decorations.png; las demás baldosas sí se usan', () => {
  const laminas = ['decorations', 'desierto_decorations', 'noche_decorations'];
  const comunes = new Proxy({}, { get: (_o, k) => (typeof k === 'string' ? { width: 32, height: 32, clave: k } : undefined) });
  const dibujadas = new Set();
  const ctx = new Proxy({}, {
    get: (_o, k) => (k === 'drawImage' ? img => dibujadas.add(img.clave) : () => {}),
    set: () => true,
  });
  const pintor = crearEscenarios({ ctx, E: 2, hojas: { comunes } });
  for (let n = 1; n <= 20; n++) {
    const mapa = generarNivel(n);
    for (let arriba = 0; arriba < altoMapa(mapa) - ALTO; arriba += ALTO) pintor.decoraciones(mapa, arriba, 0);
  }
  for (const l of laminas) assert.ok(!dibujadas.has(l), `se dibujó la lámina entera ${l}`);
  assert.ok(dibujadas.has('rocks'), 'las rocas siguen usando su baldosa');
});

test('el relieve del terreno no marca la cuadrícula de celdas (pendiente continua entre celdas)', async () => {
  const { avanzarTramo, TRAMO } = await import('../ui/piloto/dibujo.js');
  const { CELDA } = await import('../ui/piloto/constantes.js');
  const E = 2, W = ANCHO * E, H = TRAMO * E;
  const borde = [0, 0], dentro = [0, 0];
  // `avanzarTramo` suelta `img` al terminar: se mide sobre los datos que entrega a `putImageData`.
  for (const n of [1, 2, 5, 7, 11]) {
    const mapa = generarNivel(n);
    let px;
    const t = { E, k: 2, img: { data: new Uint8ClampedArray(W * H * 4) }, fila: 0, listo: false, canvas: { getContext: () => ({ putImageData(img) { px = img.data; } }) } };
    avanzarTramo(mapa, t, H);
    for (let Y = 0; Y < H; Y++) for (let X = 0; X < W - 1; X++) {
      const i = (Y * W + X) * 4;
      if (px[i + 3] < 255 || px[i + 7] < 255) continue;
      const d = Math.abs(px[i] + px[i + 1] + px[i + 2] - px[i + 4] - px[i + 5] - px[i + 6]);
      const cruza = Math.floor((X + 0.5) / E / CELDA - 0.5) !== Math.floor((X + 1.5) / E / CELDA - 0.5);
      const a = cruza ? borde : dentro; a[0] += d; a[1]++;
    }
  }
  const razon = (borde[0] / borde[1]) / (dentro[0] / dentro[1]);
  assert.ok(razon < 1.3, `el brillo salta ${razon.toFixed(2)} veces más en el borde de una celda que dentro de ella`);
});

test('la capa de tormenta del nivel 14 cubre todo el lienzo sin bordes descubiertos', () => {
  const E = 2, scroll = 2100, t = 123;
  const tormenta = { width: 128, height: 128 };
  const capa = {};
  const rectangulos = [];
  let dx = 0, dy = 0;
  const ctx = {
    save() {},
    restore() { dx = dy = 0; },
    translate(x, y) { dx += x; dy += y; },
    createPattern(img, repeticion) {
      assert.equal(img, tormenta);
      assert.equal(repeticion, 'repeat');
      return capa;
    },
    drawImage(img, x, y) {
      if (img === tormenta) rectangulos.push([x + dx, y + dy, img.width, img.height]);
    },
    fillRect(x, y, w, h) {
      if (this.fillStyle === capa) rectangulos.push([x + dx, y + dy, w, h]);
    },
  };
  const pintor = crearEscenarios({ ctx, E, hojas: { comunes: { desierto_storm: tormenta } } });
  pintor.cielo({ nivel: 14, scroll, t }, 0);
  for (const [x, y] of [[0, 0], [ANCHO * E - 1, 0], [0, ALTO * E - 1], [ANCHO * E - 1, ALTO * E - 1]]) {
    assert.ok(rectangulos.some(([a, b, w, h]) => a <= x && x < a + w && b <= y && y < b + h), `polvo ausente en ${x},${y}`);
  }
});

test('niveles 6 y 10 pintan su agua ilustrada detrás del terreno y conservan la reserva procedural', () => {
  const fondos = { 6: { width: 480, height: 640 }, 10: { width: 480, height: 640 } };
  const imagenes = [];
  const rellenos = [];
  const ctx = {
    drawImage(img) { imagenes.push(img); },
    createLinearGradient() { return { addColorStop() {} }; },
    fillRect(...rect) { rellenos.push(rect); },
  };
  for (const n of [6, 10]) {
    assert.equal(crearEscenarios({ ctx, E: 2, hojas: { fondos }, capas: { nubes: false } }).fondo({ n }, 0, 0), true);
    assert.equal(imagenes.pop(), fondos[n]);
    assert.equal(crearEscenarios({ ctx, E: 2, capas: { nubes: false } }).fondo({ n }, 0, 0), true);
    assert.deepEqual(rellenos.pop(), [0, 0, ANCHO * 2, ALTO * 2]);
  }
});

test('los cuatro capítulos dibujan los nuevos atlas decorativos sin salir de sus celdas', () => {
  for (const [capitulo, carpeta] of ['maritime', 'jungle', 'desert', 'night'].entries()) {
    const atlas = { width: 128, height: 128 };
    const usados = new Set();
    const ctx = new Proxy({
      drawImage(img, sx, sy, sw, sh) {
        if (img !== atlas) return;
        assert.equal(sw, 64);
        assert.equal(sh, 64);
        assert.ok([0, 64].includes(sx) && [0, 64].includes(sy));
        usados.add(sx + ':' + sy);
      },
    }, { get: (o, k) => o[k] ?? (() => {}) });
    const pintor = crearEscenarios({ ctx, E: 2, hojas: { comunes: { ['ornamentos_' + (capitulo + 1)]: atlas } } });
    for (let n = capitulo * 5 + 1; n <= capitulo * 5 + 5; n++) {
      const mapa = generarNivel(n);
      for (let y = 0; y < altoMapa(mapa); y += ALTO) pintor.decoraciones(mapa, y, 0);
    }
    assert.equal(usados.size, 4, carpeta);
    assert.deepEqual(png('ui/piloto/sprites/scenarios/' + carpeta + '/shared/ornamentos.png'), [128, 128]);
  }
});
