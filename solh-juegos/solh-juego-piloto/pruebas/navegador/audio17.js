// Etapa 17 en navegador real: carga el motor, decodifica dos WAV, reproduce una muestra corta y mide la mezcla.
//   node pruebas/navegador.mjs audio17
// Si el autoplay está bloqueado se usa un AudioContext simulado; se informa del caso, no se oculta.
import { crearMotorAudio } from '/apps/piloto/piloto/audio/engine/audio-engine.js';

const errores = window.__erroresAudio17 ?? [];
const lineas = [];
const Original = window.AudioContext ?? window.webkitAudioContext;
let fabricados = 0;
const ContextoContado = Original ? class extends Original {
  constructor() { super(); fabricados++; }
} : undefined;

/** Doble mínimo para el caso en que Chromium no permite arrancar el contexto real sin gesture. */
function AudioContextSimulado() {
  const nodo = () => ({ connect: d => d, disconnect() {}, gain: { value: 1, setValueAtTime() {}, linearRampToValueAtTime() {}, exponentialRampToValueAtTime() {} }, pan: { value: 0 }, frequency: { value: 440 }, playbackRate: { value: 1 } });
  this.state = 'running'; this.currentTime = 0; this.sampleRate = 22050;
  this.destination = nodo(); this.inicios = 0;
  this.createGain = nodo; this.createStereoPanner = nodo; this.createBiquadFilter = nodo;
  this.createDynamicsCompressor = () => Object.assign(nodo(), { threshold: { value: 0 }, knee: { value: 0 }, ratio: { value: 0 }, attack: { value: 0 }, release: { value: 0 } });
  this.createBufferSource = () => Object.assign(nodo(), { buffer: null, loop: false, onended: null, start() { this.inicios++; }, stop() {} });
  this.createBuffer = (c, n, sr) => ({ numberOfChannels: c, length: n, sampleRate: sr, getChannelData: () => new Float32Array(n) });
  this.decodeAudioData = async b => ({ decodificado: true, bytes: b.byteLength });
  this.suspend = async () => { this.state = 'suspended'; };
  this.resume = async () => { this.state = 'running'; };
  this.close = async () => { this.state = 'closed'; };
}

const real = crearMotorAudio({ AudioContext: Original ? ContextoContado : undefined });
await real.cargar();
const defs = real.definiciones();
if (!defs?.musica?.pistas?.length || !defs?.sonidos?.efectos?.length) throw new Error('no se cargaron las definiciones');
lineas.push(`definiciones: ${defs.musica.pistas.length} músicas, ${defs.sonidos.efectos.length} IDs de efecto (${defs.sonidos.efectos.filter(e => !e.reutiliza).length} WAV + ${defs.sonidos.efectos.filter(e => e.reutiliza).length} alias), ${Object.keys(defs.sonidos.eventos).length} eventos`);

const ctx = real.activar();
for (let i = 0; i < 3; i++) real.activar();
if (fabricados !== 1) throw new Error(`se fabricaron ${fabricados} AudioContext`);
const wavMuestra = defs.sonidos.efectos.find(e => e.id === 'weapon-basic').archivo;
const wavMusica = defs.musica.pistas.find(p => p.id === 'MUS-01').archivo;
if (!(await real.cargarBuffer(wavMuestra))) throw new Error('no se decodificó el WAV de muestra');
if (!(await real.cargarBuffer(wavMusica))) throw new Error('no se decodificó el WAV musical');

let motor = real, modo = 'real';
if (!ctx || ctx.state !== 'running') {
  // Autoplay bloqueado: repetimos con el doble y dejamos el contexto real pendiente hasta que se cierre la página.
  motor = crearMotorAudio({ AudioContext: AudioContextSimulado, definiciones: defs });
  motor.activar();
  await motor.cargarBuffer(wavMuestra);
  modo = 'simulado (autoplay bloqueado)';
}
const efecto = await motor.reproducirAsync('disparo', null, { x: 60 });
if (!efecto) throw new Error('no se reprodujo la muestra');
const estado = motor.estado();
lineas.push(`contexto: ${modo}; fabricados ${fabricados}; estado ${estado.contexto}; ${estado.efectos} efectos; ${estado.vocesActivas} voz activa`);
lineas.push(`muestra: weapon-basic desde ${wavMuestra} (${defs.sonidos.efectos.find(e => e.id === 'weapon-basic').duracion} s)`);
lineas.push(`paneo x=60 → ${motor.panDe(60).toFixed(3)} (límite ±0,65); x=-5 → ${motor.panDe(-5).toFixed(3)}; x=999 → ${motor.panDe(999).toFixed(3)}`);

await motor.cargarBuffer(wavMusica);
motor.musica('menu');
motor.pausar();
motor.reanudar();
if (motor.estado().musica.pistasActivas !== 1) throw new Error('la pista se duplicó al reanudar');
lineas.push(`música: ${motor.estado().musica.pista}, pistas activas ${motor.estado().musica.pistasActivas} tras pausa/reanudación`);

const medida = motor.medirMezcla(400, 24);
lineas.push(`mezcla (${medida.iteraciones} iteraciones, ${medida.voces} voces): media ${medida.promedioMs} ms, p95 ${medida.p95Ms} ms, máx ${medida.maxMs} ms`);
lineas.push(`consola: ${errores.length} errores${errores.length ? ' → ' + errores.join(' | ') : ''}`);
motor.cerrar();

const informe = errores.length
  ? 'ERROR: errores de consola: ' + errores.join(' | ')
  : ['Etapa 17 (audio) en navegador: OK.', ...lineas].join('\n');
await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe }) });
