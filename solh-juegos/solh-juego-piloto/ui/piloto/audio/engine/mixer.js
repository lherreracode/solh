// Mezclador de la etapa 17: diez canales, compresión moderada y configuración versionada.
// No importa nada del juego: solo recibe un AudioContext (o un doble en las pruebas) y datos.
export const CLAVE_CONFIGURACION = 'solh.games.v1.piloto.audio17';
export const CLAVE_MUDO_LEGACY = 'solh.games.v1.piloto.mute';
export const VERSION_CONFIGURACION = 1;

const CANALES_BASE = [
  { id: 'master', etiqueta: 'General', volumen: 0.85, silencio: false, ganancia: 1, prioridad: 0 },
  { id: 'musica', etiqueta: 'Música', volumen: 0.48, silencio: false, ganancia: 1, prioridad: 1 },
  { id: 'armamento', etiqueta: 'Armamento', volumen: 0.7, silencio: false, ganancia: 1, prioridad: 2 },
  { id: 'explosiones', etiqueta: 'Explosiones', volumen: 0.72, silencio: false, ganancia: 1, prioridad: 3 },
  { id: 'motores', etiqueta: 'Motores', volumen: 0.28, silencio: false, ganancia: 1, prioridad: 2 },
  { id: 'ambiente', etiqueta: 'Ambiente', volumen: 0.32, silencio: false, ganancia: 1, prioridad: 1 },
  { id: 'interfaz', etiqueta: 'Interfaz', volumen: 0.52, silencio: false, ganancia: 1, prioridad: 2 },
  { id: 'habilidades', etiqueta: 'Habilidades', volumen: 0.62, silencio: false, ganancia: 1, prioridad: 4 },
  { id: 'jefes', etiqueta: 'Jefes', volumen: 0.64, silencio: false, ganancia: 1, prioridad: 4 },
  { id: 'eventos', etiqueta: 'Eventos', volumen: 0.66, silencio: false, ganancia: 1, prioridad: 4 },
];
const COMPRESOR_BASE = { umbral: -16, rodilla: 12, relacion: 3, ataque: 0.004, liberacion: 0.18 };
const LIMITES_BASE = { maxVoces: 24, panMaximo: 0.65, antiRepeticionMs: 40, anchoLogico: 240 };

const clip = (v, min, max) => Math.min(max, Math.max(min, v));
const numero = (v, fallback, min, max) => {
  const n = Number(v);
  return Number.isFinite(n) ? clip(n, min, max) : fallback;
};

export function definicionesCanales(definiciones = {}) {
  const canales = Array.isArray(definiciones.canales) && definiciones.canales.length ? definiciones.canales : CANALES_BASE;
  return canales.filter(c => c && typeof c.id === 'string').map(c => ({
    id: c.id,
    etiqueta: typeof c.etiqueta === 'string' ? c.etiqueta : c.id,
    volumen: numero(c.volumen, 0.6, 0, 1),
    silencio: c.silencio === true,
    ganancia: numero(c.ganancia, 1, 0, 2),
    prioridad: Math.round(numero(c.prioridad, 2, 0, 5)),
  }));
}

export function configuracionPorOmision(definiciones = {}) {
  const canales = definicionesCanales(definiciones);
  return { version: VERSION_CONFIGURACION, mudo: false, canales: Object.fromEntries(canales.map(c => [c.id, c])) };
}

function almacenSeguro(storage) {
  if (storage) return storage;
  try { return globalThis.localStorage ?? null; } catch { return null; }
}

/** Lee la configuración sin confiar en ella: datos corruptos, versiones futuras y valores fuera de rango vuelven a los defaults. */
export function leerConfiguracion(storage, definiciones = {}) {
  const base = configuracionPorOmision(definiciones);
  const almacen = almacenSeguro(storage);
  let legacy = false;
  try { legacy = almacen?.getItem(CLAVE_MUDO_LEGACY) === '1'; } catch { /* sin almacenamiento */ }
  if (legacy) base.mudo = true;
  let crudo;
  try { crudo = almacen?.getItem(CLAVE_CONFIGURACION); } catch { return base; }
  if (!crudo) return base;
  let datos;
  try { datos = JSON.parse(crudo); } catch { return base; }
  if (!datos || typeof datos !== 'object' || Array.isArray(datos)) return base;
  // v0 no tenía `version`: se migra conservando solo los campos reconocidos.
  if (datos.version !== undefined && datos.version !== VERSION_CONFIGURACION && datos.version !== 0) return base;
  if (datos.version === VERSION_CONFIGURACION || datos.version === 0) {
    if (typeof datos.mudo === 'boolean') base.mudo = datos.mudo || legacy;
    if (datos.canales && typeof datos.canales === 'object' && !Array.isArray(datos.canales)) {
      for (const [id, canal] of Object.entries(base.canales)) {
        const guardado = datos.canales[id];
        if (!guardado || typeof guardado !== 'object') continue;
        canal.volumen = numero(guardado.volumen, canal.volumen, 0, 1);
        canal.silencio = guardado.silencio === true;
        canal.ganancia = numero(guardado.ganancia, canal.ganancia, 0, 2);
        canal.prioridad = Math.round(numero(guardado.prioridad, canal.prioridad, 0, 5));
      }
    }
  }
  return base;
}

export function guardarConfiguracion(configuracion, storage) {
  const almacen = almacenSeguro(storage);
  try {
    almacen?.setItem(CLAVE_CONFIGURACION, JSON.stringify({ ...configuracion, version: VERSION_CONFIGURACION }));
    // Espejo del mute antiguo para que el motor anterior y el nuevo no se peleen al sustituir uno por otro.
    almacen?.setItem(CLAVE_MUDO_LEGACY, configuracion.mudo ? '1' : '0');
    return true;
  } catch { return false; }
}

/** Crea los diez buses. `ctx` puede ser un AudioContext real o el doble de las pruebas. */
export function crearMezclador(ctx, definiciones = {}, opciones = {}) {
  const config = opciones.configuracion ?? leerConfiguracion(opciones.storage, definiciones);
  const limites = { ...LIMITES_BASE, ...(definiciones.limites ?? {}) };
  const compresorDef = { ...COMPRESOR_BASE, ...(definiciones.compresor ?? {}) };
  const maestro = ctx?.createGain?.() ?? null;
  if (maestro) maestro.gain.value = config.canales.master?.silencio || config.mudo ? 0 : (config.canales.master?.volumen ?? 0.85);
  const compresor = ctx?.createDynamicsCompressor?.() ?? null;
  if (compresor) {
    if ('threshold' in compresor) compresor.threshold.value = compresorDef.umbral;
    if ('knee' in compresor) compresor.knee.value = compresorDef.rodilla;
    if ('ratio' in compresor) compresor.ratio.value = compresorDef.relacion;
    if ('attack' in compresor) compresor.attack.value = compresorDef.ataque;
    if ('release' in compresor) compresor.release.value = compresorDef.liberacion;
  }
  if (maestro && compresor && ctx?.destination) maestro.connect(compresor).connect(ctx.destination);
  else if (maestro && ctx?.destination) maestro.connect(ctx.destination);

  const buses = new Map();
  for (const id of Object.keys(config.canales)) {
    const bus = id === 'master' ? maestro : ctx?.createGain?.() ?? null;
    if (bus && id !== 'master' && maestro) bus.connect(maestro);
    buses.set(id, bus);
  }
  const persistir = () => guardarConfiguracion(config, opciones.storage);

  function aplicar(id) {
    const canal = config.canales[id], bus = buses.get(id);
    if (!canal || !bus) return;
    const valor = config.mudo || canal.silencio ? 0 : clip(canal.volumen * canal.ganancia, 0, 2);
    if (bus.gain) bus.gain.value = valor;
  }
  function cambiar(id, campo, valor) {
    const canal = config.canales[id];
    if (!canal) return false;
    if (campo === 'silencio') canal.silencio = valor === true;
    else if (campo === 'mudo') config.mudo = valor === true;
    else if (campo in canal) {
      const maximo = campo === 'ganancia' ? 2 : campo === 'prioridad' ? 5 : 1;
      canal[campo] = numero(valor, canal[campo], 0, maximo);
    }
    else return false;
    for (const clave of Object.keys(config.canales)) aplicar(clave);
    persistir();
    return true;
  }

  return {
    config, limites, compresor, maestro,
    entrada(id) { return buses.get(id) ?? maestro; },
    ganancia(id) {
      const canal = config.canales[id];
      if (!canal || config.mudo || canal.silencio) return 0;
      return clip(canal.volumen * canal.ganancia, 0, 2);
    },
    canal(id) { return config.canales[id] ? { ...config.canales[id] } : null; },
    setVolumen(id, valor) { return cambiar(id, 'volumen', valor); },
    setSilencio(id, valor) { return cambiar(id, 'silencio', valor); },
    setGanancia(id, valor) { return cambiar(id, 'ganancia', valor); },
    setPrioridad(id, valor) { return cambiar(id, 'prioridad', valor); },
    setMudo(valor) { return cambiar('master', 'mudo', valor); },
    aplicarConfiguracion(nueva) {
      if (!nueva || typeof nueva !== 'object') return false;
      const candidata = { version: VERSION_CONFIGURACION, mudo: nueva.mudo === true, canales: {} };
      for (const [id, actual] of Object.entries(config.canales)) {
        const c = nueva.canales?.[id] ?? {};
        candidata.canales[id] = {
          ...actual,
          volumen: numero(c.volumen, actual.volumen, 0, 1),
          silencio: c.silencio === true,
          ganancia: numero(c.ganancia, actual.ganancia, 0, 2),
          prioridad: Math.round(numero(c.prioridad, actual.prioridad, 0, 5)),
        };
      }
      config.mudo = candidata.mudo;
      Object.assign(config.canales, candidata.canales);
      for (const id of Object.keys(config.canales)) aplicar(id);
      persistir();
      return true;
    },
    estado() { return JSON.parse(JSON.stringify(config)); },
    restablecer() { return this.aplicarConfiguracion(configuracionPorOmision(definiciones)); },
  };
}

/** Elige la voz a descartar cuando se agota el límite; devuelve null si la nueva no es más importante. */
export function vozDescartable(activas, prioridadNueva, maxima) {
  if (activas.length < maxima) return null;
  let elegida = null;
  for (const voz of activas) {
    if (voz.prioridad > 5 || voz.prioridad < 0) continue;
    if (!elegida || voz.prioridad < elegida.prioridad || (voz.prioridad === elegida.prioridad && voz.inicio > elegida.inicio)) elegida = voz;
  }
  if (!elegida || elegida.prioridad >= prioridadNueva) return null;
  return elegida;
}
