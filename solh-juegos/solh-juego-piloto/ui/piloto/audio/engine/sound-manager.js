// Gestor de efectos: normaliza sounds.json, resuelve los nombres de evento del juego y no toca ningún AudioContext.

const VALORES = new Set(['master', 'musica', 'armamento', 'explosiones', 'motores', 'ambiente', 'interfaz', 'habilidades', 'jefes', 'eventos']);
const PREFIJOS = ['arma:', 'jefe:', 'avion:', 'premio:', 'ui:', 'ambiente:', 'impacto:', 'explosion:', 'mision:'];

function numero(v, fallback, min, max) {
  const n = Number(v);
  return Number.isFinite(n) ? Math.min(max, Math.max(min, n)) : fallback;
}

export function crearGestorSonidos(definiciones = {}) {
  const lista = Array.isArray(definiciones.efectos) ? definiciones.efectos : [];
  const porId = new Map();
  for (const e of lista) {
    if (!e || typeof e.id !== 'string' || !e.id || typeof e.archivo !== 'string') continue;
    porId.set(e.id, {
      id: e.id,
      archivo: e.archivo,
      fuente: e.fuente ?? e.archivo,
      categoria: e.categoria ?? '',
      canal: VALORES.has(e.canal) ? e.canal : 'eventos',
      prioridad: Math.round(numero(e.prioridad, 2, 0, 5)),
      ganancia: numero(e.ganancia, 0.5, 0, 1),
      duracion: numero(e.duracion, 0.2, 0.001, 60),
      bucle: e.bucle === true,
      reutiliza: typeof e.reutiliza === 'string' ? e.reutiliza : null,
      descripcion: typeof e.descripcion === 'string' ? e.descripcion : '',
    });
  }
  const eventos = definiciones.eventos && typeof definiciones.eventos === 'object' ? { ...definiciones.eventos } : {};
  const canon = [...porId.values()].filter(e => !e.reutiliza);
  const alias = [...porId.values()].filter(e => e.reutiliza);

  function resolver(evento) {
    if (typeof evento !== 'string' || !evento) return null;
    if (Object.prototype.hasOwnProperty.call(eventos, evento)) {
      const id = eventos[evento];
      return typeof id === 'string' && porId.has(id) ? id : null;
    }
    if (porId.has(evento)) return evento;
    for (const prefijo of PREFIJOS) {
      if (evento.startsWith(prefijo)) {
        const comodin = eventos[prefijo + '*'];
        if (typeof comodin === 'string' && porId.has(comodin)) return comodin;
      }
    }
    return null;
  }

  /** Resuelve todos los eventos de un paso; el motor decide después cuáles se descartan. */
  function resolverPasada(evento, lista = null) {
    const ids = [];
    const entrada = Array.isArray(lista) ? [evento, ...lista] : [evento];
    for (const e of entrada) {
      const id = resolver(e);
      if (id && !ids.includes(id)) ids.push(id);
    }
    return ids;
  }

  function validar() {
    const errores = [];
    if (!porId.size) errores.push('sin efectos definidos');
    if (canon.length !== 80) errores.push(`efectos canónicos: ${canon.length} (esperados 80)`);
    if (alias.length !== 16) errores.push(`alias: ${alias.length} (esperados 16)`);
    for (const e of porId.values()) {
      if (!e.archivo.startsWith('sfx/') || !e.archivo.endsWith('.wav')) errores.push(`${e.id}: archivo no WAV`);
      if (!VALORES.has(e.canal)) errores.push(`${e.id}: canal desconocido`);
      if (!(e.duracion > 0)) errores.push(`${e.id}: duración inválida`);
      if (e.reutiliza && !porId.has(e.reutiliza)) errores.push(`${e.id}: reutiliza un id inexistente`);
    }
    for (const [evento, id] of Object.entries(eventos)) {
      if (!porId.has(id)) errores.push(`evento ${evento}: id ${id} inexistente`);
    }
    return { ok: errores.length === 0, errores };
  }

  return {
    definiciones, porId, eventos, canon, alias,
    get ids() { return [...porId.keys()]; },
    definicion: id => porId.get(id) ?? null,
    resolver, resolverPasada, validar,
    rutas: () => [...new Set([...porId.values()].map(e => e.archivo))],
  };
}
