// LH Piloto: efectos de sonido sintetizados con Web Audio (sin archivos). El contexto de audio se crea con la primera tecla o clic, como exige el navegador.
import { leerMudo, guardarMudo } from './puntos.js';

export function crearSonido() {
  let ctx = null, mudo = leerMudo(), disparos = 0;
  /** Último momento en que sonó cada efecto: el mismo sonido no se repite dentro de 40 ms (varios iguales a la vez solo suman ruido). */
  const ultimo = new Map();
  function audio() {
    if (mudo) return null;
    try {
      ctx ??= new (window.AudioContext || window.webkitAudioContext)();
      if (ctx.state === 'suspended') ctx.resume();
      return ctx;
    } catch { return null; }
  }
  function tono(frec, dur, { tipo = 'square', vol = 0.04, hasta = frec, retraso = 0 } = {}) {
    const a = audio();
    if (!a) return;
    const t = a.currentTime + retraso, o = a.createOscillator(), g = a.createGain();
    o.type = tipo;
    o.frequency.setValueAtTime(frec, t);
    o.frequency.exponentialRampToValueAtTime(Math.max(20, hasta), t + dur);
    g.gain.setValueAtTime(vol, t);
    g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
    o.connect(g).connect(a.destination);
    o.start(t);
    o.stop(t + dur + 0.02);
  }
  function ruido(dur, vol = 0.12, filtro = 900) {
    const a = audio();
    if (!a) return;
    const n = Math.floor(a.sampleRate * dur), buf = a.createBuffer(1, n, a.sampleRate), d = buf.getChannelData(0);
    for (let i = 0; i < n; i++) d[i] = (Math.random() * 2 - 1) * (1 - i / n);
    const s = a.createBufferSource(), f = a.createBiquadFilter(), g = a.createGain();
    s.buffer = buf; f.type = 'lowpass'; f.frequency.value = filtro; g.gain.value = vol;
    s.connect(f).connect(g).connect(a.destination);
    s.start();
  }
  const efectos = {
    disparo: () => { if (disparos++ % 2 === 0) tono(880, 0.05, { vol: 0.018, hasta: 440 }); },
    // Etapa 6: un sonido por familia de armas (el evento 'arma:<sonido>' reemplaza al disparo común en ese paso).
    'arma:canon': () => { ruido(0.12, 0.08, 500); tono(160, 0.12, { tipo: 'square', vol: 0.03, hasta: 70 }); },
    'arma:plasma': () => { if (disparos++ % 2 === 0) tono(1400, 0.07, { tipo: 'sine', vol: 0.03, hasta: 700 }); },
    'arma:laser': () => tono(500, 0.9, { tipo: 'sawtooth', vol: 0.02, hasta: 1600 }),
    'arma:misil': () => ruido(0.3, 0.05, 1500),
    'arma:pulso': () => tono(300, 0.18, { tipo: 'triangle', vol: 0.04, hasta: 900 }),
    'arma:superarma': () => [523, 784, 1046, 1568].forEach((f, i) => tono(f, 0.2, { tipo: 'triangle', vol: 0.05, retraso: i * 0.06 })),
    proyectilDestruido: () => ruido(0.12, 0.06, 1200),
    avisoBombardero: () => [196, 196, 233].forEach((f, i) => tono(f, 0.14, { tipo: 'square', vol: 0.03, retraso: i * 0.16 })),
    explosion: () => ruido(0.25, 0.1, 700),
    explosionGrande: () => { ruido(0.6, 0.18, 500); tono(120, 0.5, { tipo: 'sawtooth', vol: 0.05, hasta: 40 }); },
    muerte: () => { ruido(0.8, 0.2, 400); tono(300, 0.8, { tipo: 'triangle', vol: 0.06, hasta: 50 }); },
    premio: () => [660, 880, 1320].forEach((f, i) => tono(f, 0.09, { vol: 0.04, retraso: i * 0.07 })),
    vida: () => [523, 659, 784, 1046].forEach((f, i) => tono(f, 0.12, { tipo: 'triangle', vol: 0.06, retraso: i * 0.09 })),
    rizo: () => tono(300, 0.5, { tipo: 'triangle', vol: 0.05, hasta: 900 }),
    jefe: () => [196, 185, 175, 165].forEach((f, i) => tono(f, 0.25, { tipo: 'sawtooth', vol: 0.04, retraso: i * 0.22 })),
    jefeDerrotado: () => [392, 523, 659, 784].forEach((f, i) => tono(f, 0.18, { tipo: 'triangle', vol: 0.06, retraso: i * 0.12 })),
    // Etapa 14: eventos de los jefes experimentales; se sintetizan como el resto del audio, sin archivos ni dependencias.
    'jefe:aviso': () => [880, 660, 880].forEach((f, i) => tono(f, 0.12, { tipo: 'square', vol: 0.035, retraso: i * 0.12 })),
    'jefe:transformacion': () => [165, 220, 330, 440, 660].forEach((f, i) => tono(f, 0.2, { tipo: 'sawtooth', vol: 0.035, retraso: i * 0.09 })),
    'jefe:fase': () => [294, 370, 494].forEach((f, i) => tono(f, 0.18, { tipo: 'triangle', vol: 0.04, retraso: i * 0.1 })),
    'jefe:escudo': () => { ruido(0.18, 0.06, 2200); tono(1100, 0.25, { tipo: 'sine', vol: 0.04, hasta: 400 }); },
    'jefe:critico': () => { ruido(0.3, 0.1, 600); tono(140, 0.35, { tipo: 'sawtooth', vol: 0.05, hasta: 60 }); },
    'jefe:componente': () => { ruido(0.2, 0.08, 900); tono(260, 0.16, { tipo: 'square', vol: 0.035, hasta: 90 }); },
    'jefe:advertencia': () => [660, 660, 440].forEach((f, i) => tono(f, 0.11, { tipo: 'square', vol: 0.03, retraso: i * 0.14 })),
    'jefe:entrada': () => [110, 147, 220].forEach((f, i) => tono(f, 0.22, { tipo: 'sawtooth', vol: 0.045, retraso: i * 0.1 })),
    'jefe:presentacion': () => [330, 494, 660].forEach((f, i) => tono(f, 0.16, { tipo: 'triangle', vol: 0.035, retraso: i * 0.11 })),
    'jefe:combate': () => [196, 262, 196, 330].forEach((f, i) => tono(f, 0.16, { tipo: 'square', vol: 0.028, retraso: i * 0.09 })),
    'jefe:derrota': () => [330, 262, 196, 131].forEach((f, i) => tono(f, 0.22, { tipo: 'sawtooth', vol: 0.045, retraso: i * 0.12 })),
    'jefe:destruccion': () => { ruido(0.4, 0.12, 600); tono(100, 0.4, { tipo: 'sawtooth', vol: 0.05, hasta: 40 }); },
    'jefe:recompensa': () => [523, 784, 1046].forEach((f, i) => tono(f, 0.12, { tipo: 'triangle', vol: 0.04, retraso: i * 0.08 })),
    'jefe:finalizacion': () => [392, 523, 659, 784, 1046].forEach((f, i) => tono(f, 0.18, { tipo: 'triangle', vol: 0.05, retraso: i * 0.13 })),
    'jefe:victoria': () => [523, 659, 784, 1046, 1318].forEach((f, i) => tono(f, 0.22, { tipo: 'triangle', vol: 0.05, retraso: i * 0.14 })),
    completo: () => [523, 659, 784, 659, 1046].forEach((f, i) => tono(f, 0.14, { tipo: 'triangle', vol: 0.05, retraso: i * 0.11 })),
    fin: () => [392, 330, 262, 196].forEach((f, i) => tono(f, 0.3, { tipo: 'triangle', vol: 0.05, retraso: i * 0.25 })),
    // Etapa 8: premios (provisorios: la producción de audio es de la etapa 17). 'escudo' es el escudo que absorbe un impacto.
    'premio:premioRaro': () => [784, 988, 1318, 1568].forEach((f, i) => tono(f, 0.1, { tipo: 'triangle', vol: 0.045, retraso: i * 0.06 })),
    'premio:legendario': () => [523, 784, 1046, 1318, 1568, 2093].forEach((f, i) => tono(f, 0.18, { tipo: 'triangle', vol: 0.05, retraso: i * 0.08 })),
    'premio:escudo': () => { tono(400, 0.35, { tipo: 'sine', vol: 0.05, hasta: 1200 }); tono(800, 0.3, { tipo: 'triangle', vol: 0.02, hasta: 1600, retraso: 0.05 }); },
    'premio:laser': () => tono(300, 0.4, { tipo: 'sawtooth', vol: 0.025, hasta: 1800 }),
    'premio:expira': () => [660, 440].forEach((f, i) => tono(f, 0.1, { tipo: 'sine', vol: 0.03, retraso: i * 0.09 })),
    superbomba: () => { ruido(1, 0.22, 300); tono(90, 0.9, { tipo: 'sawtooth', vol: 0.06, hasta: 30 }); tono(1200, 0.4, { tipo: 'sine', vol: 0.03, hasta: 200 }); },
    escudo: () => { ruido(0.15, 0.06, 2500); tono(1400, 0.2, { tipo: 'sine', vol: 0.04, hasta: 300 }); },
    victoria: () => [523, 659, 784, 1046, 784, 1046, 1318].forEach((f, i) => tono(f, 0.16, { tipo: 'triangle', vol: 0.06, retraso: i * 0.13 })),
  };
  return {
    activar: audio,
    /** `eventos`: todos los del paso (si hubo un sonido de arma propio, no suena además el disparo común). */
    reproducir(evento, eventos = null) {
      if (evento === 'disparo' && eventos?.some(e => e.startsWith('arma:'))) return;
      if (!efectos[evento] || mudo) return;
      const ahora = performance.now();
      if (evento !== 'disparo' && ahora - (ultimo.get(evento) ?? -1e9) < 40) return;
      ultimo.set(evento, ahora);
      efectos[evento]();
    },
    get mudo() { return mudo; },
    /** Al cerrar el juego: libera el contexto de audio. */
    cerrar() { try { ctx?.close(); } catch { /* nada */ } ctx = null; },
    alternar() { mudo = !mudo; guardarMudo(mudo); if (mudo && ctx) ctx.suspend?.(); return mudo; },
  };
}
