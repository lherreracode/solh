// Récords en el navegador del shell. Cada juego dice dónde guarda el suyo y cuál es el valor máximo válido. Si el almacenamiento falla,
// se sigue jugando sin guardar.
const almacen = () => { try { return window.localStorage; } catch { return null; } };

/** ¿Es un récord posible? Entero, no negativo y hasta el límite del juego. */
export function valido({ limite }, valor) {
  return typeof valor === 'number' && Number.isInteger(valor) && valor >= 0 && valor <= limite;
}

export function leerRecord(record, store = almacen()) {
  try {
    const v = Number(store?.getItem(record.clave));
    return valido(record, v) ? v : 0;
  } catch {
    return 0;
  }
}

/** Guarda solo si mejora. Devuelve { best, saved }: saved=false si no se pudo guardar. */
export function guardarRecord(record, puntos, store = almacen()) {
  const anterior = leerRecord(record, store);
  if (!valido(record, puntos) || puntos <= anterior) return { best: anterior, saved: true };
  try {
    if (!store) throw new Error('sin almacenamiento');
    store.setItem(record.clave, String(puntos));
    return { best: puntos, saved: true };
  } catch {
    return { best: puntos, saved: false };
  }
}
