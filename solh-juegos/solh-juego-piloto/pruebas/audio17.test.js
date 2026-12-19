// Etapa 17 (audio): motor opt-in con AudioContext falso, sin DOM y sin tocar la simulación.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, existsSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { join } from 'node:path';
import { crearMotorAudio } from '../ui/piloto/audio/engine/audio-engine.js';
import { crearMezclador, leerConfiguracion, CLAVE_CONFIGURACION, CLAVE_MUDO_LEGACY, VERSION_CONFIGURACION } from '../ui/piloto/audio/engine/mixer.js';
import { crearSintetizador, envolventeADSR, secuenciador, crearAleatorio } from '../ui/piloto/audio/engine/synthesizer.js';
import { crearGestorMusica } from '../ui/piloto/audio/engine/music-manager.js';
import { crearJuego, paso } from '../ui/piloto/mundo.js';

const BASE = join(import.meta.dirname, '..', 'ui', 'piloto', 'audio');
const def = nombre => JSON.parse(readFileSync(join(BASE, 'definitions', nombre + '.json'), 'utf8'));
const DEFINICIONES = () => ({ musica: def('music'), sonidos: def('sounds'), mezclador: def('mixer') });

class Parametro {
  constructor(valor = 1) { this.value = valor; this.automaciones = []; }
  setValueAtTime(v, t) { this.value = v; this.automaciones.push(['set', v, t]); return this; }
  linearRampToValueAtTime(v, t) { this.value = v; this.automaciones.push(['lineal', v, t]); return this; }
  exponentialRampToValueAtTime(v, t) { this.value = v; this.automaciones.push(['exp', v, t]); return this; }
}
class Nodo {
  constructor(ctx, tipo) { this.ctx = ctx; this.tipo = tipo; this.conexiones = []; this.gain = new Parametro(1); this.frequency = new Parametro(440); this.playbackRate = new Parametro(1); }
  connect(destino) { this.conexiones.push(destino); return destino; }
  disconnect() { this.conexiones.length = 0; }
}
class Fuente extends Nodo {
  constructor(ctx) { super(ctx, 'buffer'); this.inicio = null; this.fin = null; this.loop = false; this.buffer = null; this.onended = null; }
  start(t) { this.inicio = t; this.ctx.inicios.push(this); }
  stop(t) { this.fin = t; this.ctx.paradas.push(this); }
}
class AudioContextFalso {
  static fabricados = 0;
  static instancias = [];
  constructor() {
    AudioContextFalso.fabricados++;
    this.state = 'running'; this.currentTime = 0; this.sampleRate = 22050;
    this.destination = new Nodo(this, 'destination');
    this.fuentes = []; this.panners = []; this.inicios = []; this.paradas = [];
    this.suspensiones = 0; this.reanudaciones = 0; this.cierres = 0;
    AudioContextFalso.instancias.push(this);
  }
  createGain() { return new Nodo(this, 'gain'); }
  createStereoPanner() { const n = new Nodo(this, 'panner'); n.pan = new Parametro(0); this.panners.push(n); return n; }
  createBiquadFilter() { const n = new Nodo(this, 'filter'); n.frequency = new Parametro(800); return n; }
  createDynamicsCompressor() {
    const n = new Nodo(this, 'compressor');
    for (const k of ['threshold', 'knee', 'ratio', 'attack', 'release']) n[k] = new Parametro(0);
    return n;
  }
  createBufferSource() { const f = new Fuente(this); this.fuentes.push(f); return f; }
  createBuffer(canales, longitud, frecuencia) {
    const datos = new Float32Array(longitud);
    return { numberOfChannels: canales, length: longitud, sampleRate: frecuencia, getChannelData: () => datos };
  }
  decodeAudioData(buffer) { return Promise.resolve({ ...buffer,_decodificado: true }); }
  suspend() { this.state = 'suspended'; this.suspensiones++; return Promise.resolve(); }
  resume() { this.state = 'running'; this.reanudaciones++; return Promise.resolve(); }
  close() { this.state = 'closed'; this.cierres++; return Promise.resolve(); }
}
class AlmacenFalso {
  constructor(datos = {}) { this.datos = new Map(Object.entries(datos)); this.escrituras = 0; }
  getItem(k) { return this.datos.has(k) ? this.datos.get(k) : null; }
  setItem(k, v) { this.datos.set(k, String(v)); this.escrituras++; }
  removeItem(k) { this.datos.delete(k); }
}
function cargador() {
  return async url => {
    const u = new URL(String(url));
    const relativo = decodeURIComponent(u.pathname.split('/audio/')[1] ?? '');
    const ruta = join(BASE, relativo);
    if (!existsSync(ruta)) return { ok: false };
    const datos = readFileSync(ruta);
    if (ruta.endsWith('.json')) return { ok: true, json: async () => JSON.parse(datos.toString('utf8')) };
    return { ok: true, arrayBuffer: async () => datos.buffer.slice(datos.byteOffset, datos.byteOffset + datos.length) };
  };
}
function motor(opciones = {}) {
  return crearMotorAudio({
    AudioContext: AudioContextFalso, storage: new AlmacenFalso(), fetchFn: cargador(),
    now: opciones.now ?? (() => 0), semilla: 17, definiciones: opciones.definiciones ?? DEFINICIONES(),
    ...opciones,
  });
}
const RUTA_WAV = id => {
  const musica = def('music').pistas.find(p => p.id === id);
  if (musica) return musica.archivo;
  return def('sounds').efectos.find(e => e.id === id)?.archivo;
};

test('los 95 WAV están mapeados: 15 músicas, 80 efectos y 16 alias (96 IDs) con procedencia', () => {
  const { musica, sonidos, mezclador } = DEFINICIONES();
  assert.equal(musica.pistas.length, 15);
  assert.deepEqual(musica.pistas.map(p => p.id), Array.from({ length: 15 }, (_, i) => `MUS-${String(i + 1).padStart(2, '0')}`));
  assert.equal(sonidos.efectos.length, 96);
  const canon = sonidos.efectos.filter(e => !e.reutiliza), alias = sonidos.efectos.filter(e => e.reutiliza);
  assert.equal(canon.length, 80);
  assert.equal(alias.length, 16);
  const rutas = new Set([...musica.pistas.map(p => p.archivo), ...canon.map(e => e.archivo)]);
  assert.equal(rutas.size, 95, 'los alias no añaden archivos');
  for (const r of rutas) {
    assert.ok(r.endsWith('.wav'), r);
    assert.ok(existsSync(join(BASE, r)), 'falta ' + r);
    const b = readFileSync(join(BASE, r));
    assert.equal(b.toString('ascii', 0, 4), 'RIFF');
    assert.equal(b.readUInt16LE(22), 1, 'mono');
    assert.equal(b.readUInt32LE(24), 22050);
  }
  for (const e of sonidos.efectos) {
    assert.ok(e.fuente.startsWith('sfx/'), e.id);
    assert.ok(e.duracion > 0 && e.ganancia > 0, e.id);
    assert.ok(['master', 'musica', 'armamento', 'explosiones', 'motores', 'ambiente', 'interfaz', 'habilidades', 'jefes', 'eventos'].includes(e.canal), e.id);
    assert.ok(e.prioridad >= 0 && e.prioridad <= 5, e.id);
    if (e.reutiliza) assert.ok(canon.some(c => c.id === e.reutiliza && c.archivo === e.archivo), e.id);
  }
  assert.equal(mezclador.canales.length, 10);
  assert.deepEqual(mezclador.canales.map(c => c.id), ['master', 'musica', 'armamento', 'explosiones', 'motores', 'ambiente', 'interfaz', 'habilidades', 'jefes', 'eventos']);
  for (const [evento, id] of Object.entries(sonidos.eventos)) assert.ok(sonidos.efectos.some(e => e.id === id), `${evento} → ${id}`);
});

test('la música y los one-shots son originales; los 14 bucles se conservan periódicos', () => {
  const { musica, sonidos } = DEFINICIONES();
  const idsBucles = [
    'engine-propeller', 'engine-twin', 'engine-turbine', 'engine-energy',
    'engine-acceleration', 'engine-loop', 'env-ocean', 'env-waves',
    'env-jungle', 'env-wind', 'env-sandstorm', 'env-rain', 'env-thunder',
    'env-industrial',
  ];
  const bucles = idsBucles.map(id => sonidos.efectos.find(e => e.id === id));
  assert.ok(bucles.every(e => e?.bucle), 'se mantienen los IDs de todos los loops existentes');

  const hashesBucles = new Set();
  for (const e of bucles) {
    const b = readFileSync(join(BASE, e.archivo));
    const prototipo = readFileSync(join(BASE, 'originales', e.fuente));
    assert.notDeepEqual(b, prototipo, `${e.id}: el bucle de prototipo debe sustituirse`);
    hashesBucles.add(createHash('sha256').update(b).digest('hex'));
    const longitud = b.readUInt32LE(40) / 2;
    const muestra = i => b.readInt16LE(44 + i * 2) / 32768;
    const salto = Math.abs(muestra(0) - muestra(longitud - 1));
    assert.ok(salto < 0.005, `${e.id}: discontinuidad de borde ${salto}`);
    assert.ok(Math.max(...Array.from({ length: 128 }, (_, i) => Math.abs(muestra(i)))) > 0.02, `${e.id}: loop silencioso`);
  }
  assert.equal(hashesBucles.size, idsBucles.length, 'cada motor y ambiente tiene diseño de sonido propio');

  const hashesProduccion = new Set();
  for (const p of musica.pistas) {
    const actual = readFileSync(join(BASE, p.archivo));
    const original = readFileSync(join(BASE, 'originales', p.fuente));
    assert.notDeepEqual(actual, original, `${p.id}: la música de prototipo debe sustituirse`);
    assert.ok(actual.toString('ascii', 0, 4) === 'RIFF' && actual.toString('ascii', 8, 12) === 'WAVE', p.id);
    assert.equal(actual.readUInt16LE(22), 1, `${p.id}: mono`);
    assert.equal(actual.readUInt16LE(34), 16, `${p.id}: PCM de 16 bits`);
    assert.equal(actual.readUInt32LE(24), 22050, `${p.id}: frecuencia de muestreo`);
    assert.ok(Math.abs(actual.readUInt32LE(40) / 2 / 22050 - p.duracion) < 0.001, `${p.id}: duración declarada`);
    if (p.bucle) {
      assert.ok(Math.abs(actual.readInt16LE(44)) < 8, `${p.id}: inicio sin clic`);
      assert.ok(Math.abs(actual.readInt16LE(actual.length - 2)) < 8, `${p.id}: final sin clic`);
    }
    hashesProduccion.add(createHash('sha256').update(actual).digest('hex'));
  }
  assert.equal(hashesProduccion.size, musica.pistas.length, 'cada pista tiene composición propia');

  const hashesEfectos = new Set();
  for (const e of sonidos.efectos.filter(e => !e.bucle && !e.reutiliza)) {
    const actual = readFileSync(join(BASE, e.archivo));
    const original = readFileSync(join(BASE, 'originales', e.fuente));
    assert.notDeepEqual(actual, original, `${e.id}: el one-shot de prototipo debe sustituirse`);
    assert.equal(e.prototipo, false, `${e.id}: ya no está pendiente como prototipo`);
    assert.equal(actual.readUInt16LE(22), 1, `${e.id}: mono`);
    assert.equal(actual.readUInt16LE(34), 16, `${e.id}: PCM de 16 bits`);
    assert.equal(actual.readUInt32LE(24), 22050, `${e.id}: frecuencia de muestreo`);
    hashesEfectos.add(createHash('sha256').update(actual).digest('hex'));
  }
  assert.equal(hashesEfectos.size, 66, 'cada one-shot canónico tiene diseño propio');
});

test('los cambios internos de nota no introducen clics en música ni sonidos ascendentes', () => {
  const { musica, sonidos } = DEFINICIONES();
  const maxSalto = buffer => {
    let mayor = 0;
    for (let i = 46; i < buffer.length - 2; i += 2) {
      mayor = Math.max(mayor, Math.abs(buffer.readInt16LE(i + 2) - buffer.readInt16LE(i)) / 32768);
    }
    return mayor;
  };
  for (const pista of musica.pistas) {
    const salto = maxSalto(readFileSync(join(BASE, pista.archivo)));
    assert.ok(salto < 0.12, `${pista.id}: salto interno ${salto.toFixed(6)} FS`);
  }
  const categoriasAscendentes = new Set(['powerups', 'abilities', 'interface', 'events']);
  for (const efecto of sonidos.efectos.filter(e => !e.bucle && !e.reutiliza && categoriasAscendentes.has(e.categoria))) {
    const buffer = readFileSync(join(BASE, efecto.archivo));
    const muestras = (buffer.length - 44) / 2;
    const saltos = new Float64Array(muestras - 1);
    for (let i = 1; i < muestras; i++) {
      saltos[i - 1] = Math.abs(buffer.readInt16LE(44 + i * 2) - buffer.readInt16LE(44 + (i - 1) * 2)) / 32768;
    }
    let exceso = 0, notaAnterior = 0;
    for (let i = 1; i < muestras; i++) {
      const nota = Math.round(12 * (i / (muestras - 1)));
      if (nota !== notaAnterior) {
        const indiceSalto = i - 1;
        const inicio = Math.max(0, indiceSalto - 12), fin = Math.min(saltos.length, indiceSalto + 13);
        let baseLocal = 0;
        for (let j = inicio; j < fin; j++) if (j !== indiceSalto) baseLocal = Math.max(baseLocal, saltos[j]);
        exceso = Math.max(exceso, saltos[indiceSalto] - baseLocal);
        notaAnterior = nota;
      }
    }
    assert.ok(exceso < 0.08, `${efecto.id}: exceso de salto en cambio de nota ${exceso.toFixed(6)} FS`);
  }
});

test('la API es compatible y solo fabrica un AudioContext', () => {
  AudioContextFalso.fabricados = 0;
  AudioContextFalso.instancias = [];
  const m = motor();
  assert.equal(AudioContextFalso.fabricados, 0, 'no se crea antes de la interacción');
  for (const nombre of ['activar', 'reproducir', 'alternar', 'cerrar', 'pausar', 'reanudar']) assert.equal(typeof m[nombre], 'function', nombre);
  for (let i = 0; i < 5; i++) m.activar();
  assert.equal(AudioContextFalso.fabricados, 1);
  assert.equal(m.estado().definicionesCargadas, true);
  const mixer = crearMezclador(new AudioContextFalso(), DEFINICIONES().mezclador, { storage: new AlmacenFalso() });
  assert.ok(mixer.compresor, 'compresor moderado presente');
  assert.equal(mixer.compresor.ratio.value, 3);
  assert.equal(mixer.compresor.knee.value, 12);
});

test('los eventos semánticos se resuelven y suenan con buffers en caché', async () => {
  let reloj = 0;
  const m = motor({ now: () => reloj });
  const g = m.gestor();
  assert.equal(g.resolver('disparo'), 'weapon-basic');
  assert.equal(g.resolver('rizo'), 'engine-loop');
  assert.ok(g.resolver('jefe:fase'));
  assert.ok(g.resolver('jefe:cualquier-evento-nuevo'), 'comodín jefe:*');
  assert.ok(g.resolver('avion:ghost'));
  assert.ok(g.resolver('premio:vida'));
  assert.ok(g.resolver('arma:laser'));
  const ctx = m.activar();
  for (const id of ['weapon-basic', 'weapon-laser', 'engine-loop', 'jefe:fase', 'avion:ghost', 'premio:vida'].map(e => g.resolver(e))) await m.cargarBuffer(RUTA_WAV(id));
  for (const evento of ['disparo', 'arma:laser', 'rizo', 'jefe:fase', 'avion:ghost', 'premio:vida']) {
    reloj += 100;
    assert.equal(m.reproducir(evento), true, evento);
  }
  assert.ok(ctx.inicios.length >= 6);
  const antes = ctx.inicios.length;
  await m.cargarBuffer(RUTA_WAV('weapon-basic'));
  m.reproducir('disparo', ['arma:laser']);
  assert.equal(ctx.inicios.length, antes, 'el disparo común calla si hay arma propia');
  await m.reproducirAsync('explosion:grande');
  assert.ok(ctx.inicios.length > antes);
});

test('límite de voces con descarte por prioridad', async () => {
  let reloj = 0;
  const m = motor({ now: () => reloj, maxVoces: 4 });
  m.activar();
  for (const id of ['env-waves', 'env-jungle', 'env-wind', 'env-rain', 'damage-player', 'boss-warning']) await m.cargarBuffer(RUTA_WAV(id));
  for (const id of ['env-waves', 'env-jungle', 'env-wind', 'env-rain']) { reloj += 100; m.reproducir(id); }
  assert.equal(m.estado().vocesActivas, 4);
  reloj += 100;
  m.reproducir('damage-player');
  const e = m.estado();
  assert.equal(e.vocesActivas, 4);
  assert.ok(e.descartes >= 1, 'descartó una voz ambiental');
  assert.ok(m.estado().configuracion, 'el mezclador sigue vivo');
  reloj += 100;
  m.reproducir('boss-warning');
  assert.equal(m.estado().vocesActivas, 4, 'nunca supera el límite');
  reloj += 100;
  m.reproducir('env-thunder');
  assert.equal(m.estado().vocesActivas, 4, 'una voz baja no desplaza a una prioritaria');
});

test('persistencia versionada: migratedo, corrupto, futuro y fuera de rango', () => {
  const defs = DEFINICIONES();
  const legacy = new AlmacenFalso({ [CLAVE_MUDO_LEGACY]: '1' });
  const m = motor({ storage: legacy });
  assert.equal(m.mudo, true, 'migra el mute del motor anterior');
  assert.equal(m.activar(), null, 'silenciado no fabrica contexto');
  m.alternar();
  assert.equal(m.mudo, false);
  const guardado = JSON.parse(legacy.getItem(CLAVE_CONFIGURACION));
  assert.equal(guardado.version, VERSION_CONFIGURACION);
  assert.equal(legacy.getItem(CLAVE_MUDO_LEGACY), '0');

  const corrupto = new AlmacenFalso({ [CLAVE_CONFIGURACION]: '{roto' });
  const c = leerConfiguracion(corrupto, defs.mezclador);
  assert.equal(c.mudo, false);
  assert.equal(c.canales.musica.volumen, 0.48);

  const futuro = new AlmacenFalso({ [CLAVE_CONFIGURACION]: JSON.stringify({ version: 99, mudo: true, canales: { musica: { volumen: 0.01 } } }) });
  assert.equal(leerConfiguracion(futuro, defs.mezclador).mudo, false, 'versión futura se descarta');

  const v0 = new AlmacenFalso({ [CLAVE_CONFIGURACION]: JSON.stringify({ version: 0, canales: { musica: { volumen: 0.2, silencio: 'si', ganancia: 99, prioridad: 99 } } }) });
  const migrado = leerConfiguracion(v0, defs.mezclador);
  assert.equal(migrado.canales.musica.volumen, 0.2);
  assert.equal(migrado.canales.musica.silencio, false);
  assert.equal(migrado.canales.musica.ganancia, 2);
  assert.equal(migrado.canales.musica.prioridad, 5);
  assert.equal(migrado.version, VERSION_CONFIGURACION);

  const config = new AlmacenFalso();
  const m2 = motor({ storage: config });
  assert.equal(m2.volumen('musica', 0.31), true);
  assert.equal(m2.silenciar('interfaz', true), true);
  assert.equal(m2.prioridad('jefes', 5), true);
  assert.equal(m2.ganancia('eventos', 1.4), true);
  const e = m2.estado().configuracion;
  assert.equal(e.canales.musica.volumen, 0.31);
  assert.equal(e.canales.interfaz.silencio, true);
  assert.equal(e.canales.jefes.prioridad, 5);
  assert.equal(e.canales.eventos.ganancia, 1.4);
  m2.restablecer();
  assert.equal(m2.estado().configuracion.canales.musica.volumen, 0.48);
});

test('pausa y reanudación no duplican pistas ni dejan efectos de combate sonando', async () => {
  const m = motor();
  const ctx = m.activar();
  await m.cargarBuffer(RUTA_WAV('MUS-03'));
  await m.cargarBuffer(RUTA_WAV('weapon-basic'));
  assert.equal(m.musica('combate', { nivel: 1 }), true);
  assert.equal(m.reproducir('disparo'), true);
  const buclesAntes = ctx.inicios.filter(f => f.loop).length;
  assert.equal(buclesAntes, 1);
  assert.equal(m.pausar(), true);
  assert.equal(m.pausar(), false, 'pausar dos veces no hace nada');
  assert.equal(ctx.suspensiones, 1);
  assert.equal(m.reproducir('disparo'), false, 'no suenan efectos durante la pausa');
  assert.equal(ctx.inicios.filter(f => f.loop).length, buclesAntes, 'la pista sigue detenida, no se reinicia');
  assert.equal(m.reanudar(), true);
  assert.equal(m.reanudar(), false);
  assert.equal(ctx.reanudaciones, 1);
  assert.equal(ctx.inicios.filter(f => f.loop).length, buclesAntes, 'la reanudación no duplica la pista');
  assert.equal(m.cerrar(), true);
  assert.equal(ctx.cierres, 1);
  assert.equal(m.estado().vocesActivas, 0);
});

test('el paneo se limita a ±0,65 y crece con la posición x', async () => {
  const m = motor();
  const ctx = m.activar();
  await m.cargarBuffer(RUTA_WAV('weapon-basic'));
  for (const [i, x] of [-100, 120, 999].entries()) {
    m.reproducir('disparo', null, { x });
    assert.equal(ctx.panners[i].pan.value, m.panDe(x));
  }
  assert.deepEqual(ctx.panners.slice(0, 3).map(p => p.pan.value), [-0.65, 0, 0.65]);
  for (const p of ctx.panners) assert.ok(p.pan.value >= -0.65 && p.pan.value <= 0.65);
});

test('síntesis determinista por semilla, ADSR, arpegios y caché', () => {
  const ctx = new AudioContextFalso();
  const a = crearSintetizador({ ctx, semilla: 17 });
  const b = crearSintetizador({ ctx, semilla: 17 });
  const c = crearSintetizador({ ctx, semilla: 18 });
  const opciones = { frecuencia: 440, frecuenciaFinal: 660, duracion: 0.08, ganancia: 0.5, tipo: 'square', adsr: { ataque: 0.01, decaimiento: 0.02, sosten: 0.5, liberacion: 0.02 } };
  const buf1 = a.tono(opciones), buf2 = b.tono(opciones), buf3 = c.tono(opciones);
  assert.deepEqual(Array.from(buf1.getChannelData(0)), Array.from(buf2.getChannelData(0)), 'misma semilla = mismas muestras');
  assert.notDeepEqual(Array.from(buf1.getChannelData(0)), Array.from(buf3.getChannelData(0)), 'semilla distinta cambia la señal');
  assert.strictEqual(a.tono(opciones), buf1, 'la caché reutiliza el buffer');
  assert.equal(a.tamanoCache, 1);
  assert.equal(envolventeADSR(0, 0.1), 0);
  assert.ok(envolventeADSR(0.05, 0.1) > 0);
  assert.equal(envolventeADSR(0.1, 0.1), 0);
  assert.deepEqual(secuenciador([0, null, 3, 7], { paso: 0.25 }), [
    { t: 0, nota: 0, duracion: 0.225, acento: true },
    { t: 0.5, nota: 3, duracion: 0.225, acento: false },
    { t: 0.75, nota: 7, duracion: 0.225, acento: false },
  ]);
  assert.deepEqual([...Array(3)].map(() => crearAleatorio(9)()), [...Array(3)].map(() => crearAleatorio(9)()));
  const r = crearAleatorio(9);
  assert.ok([r(), r(), r()].every(v => v >= 0 && v < 1));
});

test('los estados musicales cambian por fundidos y capas, sin reiniciar la pista', () => {
  const llamadas = { reproducir: [], fundido: [], capa: [], pausar: 0, reanudar: 0, detener: [] };
  const g = crearGestorMusica(def('music'), {
    reproducir: (id, o) => { llamadas.reproducir.push([id, o]); return true; },
    fundido: (a, b, d) => { llamadas.fundido.push([a, b, d]); return true; },
    capa: (id, capa, d) => { llamadas.capa.push([id, capa, d]); return true; },
    pausarPistas: () => { llamadas.pausar++; return true; },
    reanudarPistas: () => { llamadas.reanudar++; return true; },
    detener: id => { llamadas.detener.push(id); return true; },
  });
  assert.deepEqual(g.estados(), ['menu', 'hangar', 'mision', 'combate', 'minijefe', 'jefe', 'critica', 'pausa', 'victoria', 'derrota', 'creditos']);
  assert.equal(g.cambiar('combate', { nivel: 1 }), true);
  assert.deepEqual(llamadas.reproducir.map(x => x[0]), ['MUS-03']);
  assert.equal(g.cambiar('combate', { nivel: 1 }), false, 'repetir el estado no reinicia');
  assert.equal(g.cambiar('critica'), true);
  assert.deepEqual(llamadas.capa[0].slice(0, 2), ['MUS-03', 'critica']);
  assert.equal(llamadas.reproducir.length, 1, 'la fase crítica no crea otra pista');
  assert.equal(g.cambiar('victoria', { campanaCompleta: true }), true);
  assert.equal(llamadas.fundido[0][1], 'MUS-14');
  assert.equal(g.volver(), true);
  assert.equal(g.estado().pista, 'MUS-03');
  assert.equal(g.pausar(), true);
  assert.equal(g.pausar(), false);
  assert.equal(g.reanudar(), true);
  assert.equal(llamadas.pausar, 1);
  assert.equal(llamadas.reanudar, 1);
  assert.equal(g.estado().pistasActivas, 1, 'una sola pista activa');
  g.detener();
  assert.equal(g.estado().pista, null);
});

test('medir mezcla no toca el AudioContext', () => {
  const m = motor();
  const ctx = m.activar();
  const antes = ctx.inicios.length;
  const medida = m.medirMezcla(30, 12);
  assert.equal(medida.iteraciones, 30);
  assert.equal(medida.voces, 12);
  assert.ok(medida.promedioMs >= 0 && Number.isFinite(medida.promedioMs));
  assert.ok(medida.p95Ms >= 0 && medida.maxMs >= medida.p95Ms);
  assert.equal(ctx.inicios.length, antes);
});

test('ninguna función del audio toca el estado de mundo.js', async () => {
  const j = crearJuego({ nivel: 1, semilla: 3 });
  const Q = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };
  for (let i = 0; i < 60; i++) paso(j, Q);
  const firma = () => createHash('sha256').update(JSON.stringify(j)).digest('hex');
  const antes = firma();

  const m = motor();
  m.activar();
  await m.cargar();
  await m.precargar(['weapon-basic', 'explosion-small', 'damage-player', 'MUS-03']);
  m.reproducir('disparo', ['explosion:pequena', 'dano']);
  m.reproducir('Jefe:fase', null, { x: 999 });
  m.musica('combate', { nivel: 1 });
  m.musica('critica');
  m.pausar(); m.reanudar();
  m.volumen('musica', 0.4);
  m.configurar({ volumen: { armamento: 0.5 } });
  m.medirMezcla(10, 8);
  m.panDe(17);
  m.cerrar();
  assert.equal(firma(), antes, 'el mundo es exactamente el mismo después de todas las llamadas de audio');

  const fuentes = readdirSync(join(BASE, 'engine')).filter(f => f.endsWith('.js'));
  assert.deepEqual(fuentes.sort(), ['audio-engine.js', 'mixer.js', 'music-manager.js', 'sound-manager.js', 'spatial-audio.js', 'synthesizer.js']);
  for (const nombre of fuentes) {
    const codigo = readFileSync(join(BASE, 'engine', nombre), 'utf8')
      .replace(/\/\*[\s\S]*?\*\//g, '').replace(/^\s*\/\/.*$/gm, '');
    assert.ok(!/from\s+['"][^'"]*(mundo|juego)\.js/.test(codigo), nombre + ' importa la lógica del juego');
    assert.ok(!/\b(crearJuego|actualizarJuego|paso)\s*\(/.test(codigo), nombre + ' llama a la simulación');
    assert.ok(!/Math\.random|eval\s*\(|new Function/.test(codigo), nombre + ' usa azar no determinista o eval');
  }
});
