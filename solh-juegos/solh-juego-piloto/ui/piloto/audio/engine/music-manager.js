// Música dinámica: once estados, selección por capítulo/jefe y transiciones con fundidos o cambio de capa.
// Nunca reinicia la pista para cambiar de fase: solo sustituye la capa cuando la base es la misma.
const ESTADOS_BASE = ['menu', 'hangar', 'mision', 'combate', 'minijefe', 'jefe', 'critica', 'pausa', 'victoria', 'derrota', 'creditos'];

export function crearGestorMusica(definiciones = {}, opciones = {}) {
  const pistas = Array.isArray(definiciones.pistas) ? definiciones.pistas : [];
  const porId = new Map(pistas.filter(p => p && typeof p.id === 'string').map(p => [p.id, p]));
  const estados = (Array.isArray(definiciones.estados) && definiciones.estados.length ? definiciones.estados : ESTADOS_BASE.map(id => ({ id })))
    .filter(e => e && typeof e.id === 'string');
  const porEstado = new Map(estados.map(e => [e.id, e]));
  const ctrl = {
    reproducir: opciones.reproducir ?? (() => false),
    detener: opciones.detener ?? (() => false),
    fundido: opciones.fundido ?? (() => false),
    capa: opciones.capa ?? (() => false),
    pausarPistas: opciones.pausarPistas ?? (() => false),
    reanudarPistas: opciones.reanudarPistas ?? (() => false),
  };
  let actual = null, capa = 'base', estado = null, pausado = false, pendiente = null, transiciones = 0;
  const historial = [];

  function pistaDeCapitulo(nivel) {
    const n = Number(nivel);
    if (n >= 16) return 'MUS-06';
    if (n >= 11) return 'MUS-05';
    if (n >= 6) return 'MUS-04';
    return 'MUS-03';
  }
  function pistaDeJefe(contexto) {
    const id = typeof contexto.jefe === 'string' ? contexto.jefe : '';
    const nivel = Number(contexto.nivel);
    const indice = ['b01', 'b02', 'b03', 'b04'].findIndex(p => id.startsWith(p));
    const n = indice >= 0 ? indice : Math.max(0, Math.min(3, Math.floor((nivel - 1) / 5)));
    return ['MUS-08', 'MUS-09', 'MUS-10', 'MUS-11'][n];
  }

  function elegir(idEstado, contexto = {}) {
    const def = porEstado.get(idEstado);
    if (!def) return null;
    if (def.hereda) return contexto.id ?? actual?.id ?? null;
    if (def.suspende) return null;
    if (typeof def.pista === 'string') {
      if (idEstado === 'victoria' && contexto.campanaCompleta && def.alternativa) return def.alternativa;
      return def.pista;
    }
    if (Array.isArray(def.pista)) {
      if (def.seleccion === 'jefe') return pistaDeJefe(contexto);
      return pistaDeCapitulo(contexto.nivel);
    }
    return null;
  }

  function cambiar(idEstado, contexto = {}) {
    const def = porEstado.get(idEstado);
    if (!def) return false;
    if (idEstado === 'pausa') return pausar();
    if (pausado) { pendiente = { idEstado, contexto }; return true; }
    const id = elegir(idEstado, contexto);
    const nuevaCapa = contexto.capa ?? def.capa ?? 'base';
    const prioridad = Number(def.prioridad) || 0;
    const prioridadActual = actual ? Number(porEstado.get(estado)?.prioridad) || 0 : -1;
    if (id && prioridad < prioridadActual && !contexto.forzar) return false;
    if (!id) return false;
    if (!porId.has(id)) return false;
    if (actual && actual.id === id) {
      if (capa === nuevaCapa) return false;
      ctrl.capa(id, nuevaCapa, contexto.fundido ?? 0.25);
      capa = nuevaCapa; estado = idEstado; transiciones++;
      return true;
    }
    const pista = porId.get(id);
    const fundido = contexto.fundido ?? pista.fundido ?? 0.65;
    if (actual) ctrl.fundido(actual.id, id, fundido);
    else ctrl.reproducir(id, { bucle: pista.bucle !== false, ganancia: pista.ganancia ?? 0.4, capa: nuevaCapa });
    if (actual && !['victoria', 'derrota', 'creditos'].includes(estado)) historial.push({ estado, id: actual.id, capa });
    if (historial.length > 8) historial.shift();
    actual = { id }; capa = nuevaCapa; estado = idEstado; transiciones++;
    pendiente = null;
    return true;
  }

  function pausar() {
    if (pausado) return false;
    pausado = true;
    ctrl.pausarPistas();
    return true;
  }
  function reanudar() {
    if (!pausado) return false;
    pausado = false;
    ctrl.reanudarPistas();
    if (pendiente) {
      const p = pendiente; pendiente = null;
      cambiar(p.idEstado, p.contexto);
    }
    return true;
  }
  function volver() {
    while (historial.length) {
      const previo = historial.pop();
      if (cambiar(previo.estado, { forzar: true, capa: previo.capa, id: previo.id })) return true;
    }
    return false;
  }
  function detener(fundido = 0.2) {
    if (actual) ctrl.detener(actual.id, fundido);
    actual = null; estado = null; capa = 'base'; pendiente = null;
    return true;
  }

  return {
    estados: () => estados.map(e => e.id),
    pistas: () => pistas.map(p => p.id),
    cambiar, pausar, reanudar, volver, detener,
    elegir,
    estado: () => ({
      estado, pista: actual?.id ?? null, capa, pausado,
      pistasActivas: actual ? 1 : 0, transiciones, historial: [...historial],
    }),
  };
}
