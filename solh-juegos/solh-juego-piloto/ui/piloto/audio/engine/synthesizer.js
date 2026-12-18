// Síntesis procedural de la etapa 17: buffers originales generados por código, sin Math.random y sin dependencias.
// Todo se calcula una vez por clave y se guarda en caché; nunca se ejecuta por fotograma.
const DOS_PI = Math.PI * 2;

/** PRNG xorshift32: la misma semilla produce siempre la misma secuencia. */
export function crearAleatorio(semilla = 17) {
  let x = (Number(semilla) >>> 0) || 0x9e3779b9;
  return function siguiente() {
    x ^= x << 13; x ^= x >>> 17; x ^= x << 5;
    x >>>= 0;
    return x / 4294967296;
  };
}

/** Envolvente ADSR normalizada; devuelve 0 fuera de la duración. */
export function envolventeADSR(t, duracion, { ataque = 0.01, decaimiento = 0.08, sosten = 0.7, liberacion = 0.12 } = {}) {
  if (!(duracion > 0) || t < 0 || t >= duracion) return 0;
  const a = Math.min(Math.max(ataque, 0), duracion * 0.4);
  const d = Math.min(Math.max(decaimiento, 0), duracion * 0.4);
  const r = Math.min(Math.max(liberacion, 0), duracion * 0.6);
  const nivelSosten = Math.min(1, Math.max(0, sosten));
  if (t < a) return t / a;
  if (t < a + d) return 1 - (1 - nivelSosten) * ((t - a) / d);
  if (t < duracion - r) return nivelSosten;
  return nivelSosten * Math.max(0, (duracion - t) / r);
}

function forma(tipo, fase) {
  switch (tipo) {
    case 'square': return fase < Math.PI ? 1 : -1;
    case 'triangle': return (2 / Math.PI) * Math.asin(Math.sin(fase));
    case 'sawtooth': return 2 * (fase / DOS_PI - Math.floor(0.5 + fase / DOS_PI));
    default: return Math.sin(fase);
  }
}

function bufer(ctx, duracion, sampleRate) {
  const n = Math.max(1, Math.floor(Math.max(0.001, duracion) * sampleRate));
  const b = ctx.createBuffer(1, n, sampleRate);
  return { b, datos: b.getChannelData(0), n };
}

/** Tono con deslizamiento de frecuencia, envolvente ADSR y filtro paso bajo opcional. */
export function generarTono(ctx, opciones = {}) {
  const sr = opciones.sampleRate ?? ctx?.sampleRate ?? 22050;
  const duracion = Math.max(0.01, Math.min(8, Number(opciones.duracion) || 0.2));
  const f0 = Math.max(20, Math.min(8000, Number(opciones.frecuencia) || 440));
  const f1 = Math.max(20, Math.min(8000, Number(opciones.frecuenciaFinal) || f0));
  const ganancia = Math.max(0, Math.min(1, Number(opciones.ganancia ?? 0.5)));
  const { datos, n, b } = bufer(ctx, duracion, sr);
  const adsr = opciones.adsr ?? {}, aleatorio = crearAleatorio(opciones.semilla ?? 17);
  const corte = opciones.filtro > 0 ? Math.min(sr / 2 - 100, opciones.filtro) : 0;
  const alfa = corte ? 1 - Math.exp((-DOS_PI * corte) / sr) : 1;
  const lfoFrec = Math.max(0, Number(opciones.modulacion?.frecuencia) || 0);
  const lfoCantidad = Math.max(0, Math.min(1, Number(opciones.modulacion?.cantidad) || 0));
  let fase = 0, filtrado = 0;
  for (let i = 0; i < n; i++) {
    const t = i / sr, u = i / (n - 1 || 1);
    const lfo = lfoFrec ? Math.sin(DOS_PI * lfoFrec * t) * lfoCantidad : 0;
    const f = (f0 + (f1 - f0) * u) * (1 + lfo);
    fase = (fase + DOS_PI * f / sr) % DOS_PI;
    const senal = forma(opciones.tipo ?? 'sine', fase) * (1 + 0.004 * (aleatorio() * 2 - 1));
    filtrado += alfa * (senal - filtrado);
    datos[i] = (corte ? filtrado : senal) * ganancia * envolventeADSR(t, duracion, adsr);
  }
  return b;
}

/** Ruido coloreado con la misma semilla; sirve para percusión, explosiones y ambiente. */
export function generarRuido(ctx, opciones = {}) {
  const sr = opciones.sampleRate ?? ctx?.sampleRate ?? 22050;
  const duracion = Math.max(0.01, Math.min(8, Number(opciones.duracion) || 0.2));
  const ganancia = Math.max(0, Math.min(1, Number(opciones.ganancia ?? 0.4)));
  const { datos, n, b } = bufer(ctx, duracion, sr);
  const aleatorio = crearAleatorio(opciones.semilla ?? 17);
  const corte = opciones.filtro > 0 ? Math.min(sr / 2 - 100, opciones.filtro) : sr / 2;
  const alfa = 1 - Math.exp((-DOS_PI * corte) / sr);
  const adsr = opciones.adsr ?? {};
  let filtrado = 0;
  for (let i = 0; i < n; i++) {
    const t = i / sr;
    filtrado += alfa * ((aleatorio() * 2 - 1) - filtrado);
    datos[i] = filtrado * ganancia * envolventeADSR(t, duracion, adsr);
  }
  return b;
}

/** Percusión: cuerpo tonal + ruido breve, con el ataque recortado para no saturar. */
export function generarPercusion(ctx, opciones = {}) {
  const sr = opciones.sampleRate ?? ctx?.sampleRate ?? 22050;
  const duracion = Math.max(0.02, Math.min(2, Number(opciones.duracion) || 0.16));
  const { datos, n, b } = bufer(ctx, duracion, sr);
  const aleatorio = crearAleatorio(opciones.semilla ?? 17);
  const f = Math.max(40, Number(opciones.frecuencia) || 120);
  const cuerpo = Math.max(0, Math.min(1, Number(opciones.cuerpo) || 0.5));
  for (let i = 0; i < n; i++) {
    const t = i / sr;
    const env = Math.exp(-t / (duracion * 0.22)) * Math.min(1, t / 0.002);
    datos[i] = (cuerpo * Math.sin(DOS_PI * (f - 60 * t / duracion) * t) + (1 - cuerpo) * (aleatorio() * 2 - 1)) * env * 0.7;
  }
  return b;
}

/** Arpegio original a partir de una escala de semitonos; `notas` puede ser [0,3,7,10,...]. */
export function generarArpegio(ctx, opciones = {}) {
  const sr = opciones.sampleRate ?? ctx?.sampleRate ?? 22050;
  const notas = Array.isArray(opciones.notas) && opciones.notas.length ? opciones.notas : [0, 3, 7, 12];
  const paso = Math.max(0.03, Number(opciones.paso) || 0.16);
  const duracionNota = Math.max(0.03, Math.min(paso, Number(opciones.duracionNota) || paso * 0.9));
  const total = Math.max(0.05, (Number(opciones.repeticiones) || 1) * notas.length * paso);
  const { datos, n, b } = bufer(ctx, total, sr);
  const raiz = Math.max(40, Number(opciones.raiz) || 220);
  for (let k = 0; k < Math.ceil(total / paso); k++) {
    const frec = raiz * Math.pow(2, (notas[k % notas.length] + (opciones.octava ?? 0) * 12) / 12);
    const inicio = Math.floor(k * paso * sr), fin = Math.min(n, Math.floor((k * paso + duracionNota) * sr));
    let fase = 0;
    for (let i = inicio; i < fin; i++) {
      const t = (i - inicio) / sr;
      fase = (fase + DOS_PI * frec / sr) % DOS_PI;
      const env = envolventeADSR(t, duracionNota, { ataque: 0.008, decaimiento: 0.04, sosten: 0.4, liberacion: 0.06 });
      datos[i] = Math.min(1, datos[i] + Math.sin(fase) * env * 0.24 * (opciones.ganancia ?? 1));
    }
  }
  return b;
}

/** Secuenciador musical: devuelve eventos con tiempo absoluto, sin depender de reloj ni del bucle del juego. */
export function secuenciador(patron, opciones = {}) {
  const pulsos = Array.isArray(patron) ? patron : [];
  const paso = Math.max(0.02, Number(opciones.paso) || 0.25);
  const eventos = [];
  for (let i = 0; i < pulsos.length; i++) {
    if (pulsos[i] === null || pulsos[i] === undefined || pulsos[i] === false) continue;
    eventos.push({ t: +(i * paso).toFixed(6), nota: pulsos[i], duracion: +(paso * (opciones.figura ?? 0.9)).toFixed(6), acento: i % 4 === 0 });
  }
  return eventos;
}

/** Instrumento retro de bajo: onda triangular/senoidal con deslizamiento corto. */
export function generarBajo(ctx, opciones = {}) {
  return generarTono(ctx, {
    ...opciones,
    tipo: opciones.tipo ?? 'triangle',
    ataque: opciones.ataque ?? 0.006,
    decaimiento: opciones.decaimiento ?? 0.05,
    sosten: opciones.sosten ?? 0.55,
    liberacion: opciones.liberacion ?? 0.09,
    filtro: opciones.filtro ?? 900,
    frecuenciaFinal: opciones.frecuenciaFinal ?? Math.max(30, (opciones.frecuencia ?? 110) * 0.92),
  });
}

/** Fábrica con caché: la misma petición devuelve el mismo AudioBuffer. */
export function crearSintetizador(opciones = {}) {
  const ctx = opciones.ctx ?? null;
  const semilla = opciones.semilla ?? 17;
  const cache = new Map();
  function buffer(tipo, parametros = {}) {
    const clave = JSON.stringify([tipo, semilla, ctx?.sampleRate ?? 22050, parametros]);
    if (cache.has(clave)) return cache.get(clave);
    let resultado;
    if (tipo === 'ruido') resultado = generarRuido(ctx, { ...parametros, semilla: parametros.semilla ?? semilla });
    else if (tipo === 'percusion') resultado = generarPercusion(ctx, { ...parametros, semilla: parametros.semilla ?? semilla });
    else if (tipo === 'arpegio') resultado = generarArpegio(ctx, parametros);
    else if (tipo === 'bajo') resultado = generarBajo(ctx, { ...parametros, semilla: parametros.semilla ?? semilla });
    else resultado = generarTono(ctx, { ...parametros, semilla: parametros.semilla ?? semilla });
    cache.set(clave, resultado);
    return resultado;
  }
  return {
    ctx, semilla, buffer,
    tono: p => buffer('tono', p),
    ruido: p => buffer('ruido', p),
    percusion: p => buffer('percusion', p),
    arpegio: p => buffer('arpegio', p),
    bajo: p => buffer('bajo', p),
    secuenciador,
    envolventeADSR,
    crearAleatorio,
    get tamanoCache() { return cache.size; },
    limpiar() { cache.clear(); },
  };
}
