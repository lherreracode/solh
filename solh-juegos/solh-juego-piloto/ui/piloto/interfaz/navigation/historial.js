// Historial de navegación puro: sin DOM, sin temporizadores y determinista para las pruebas.
/** Pila con tope para no crecer sin límite en sesiones largas. */
export function crearHistorial({ limite = 40, inicio = null } = {}) {
  const pila = [];
  if (inicio !== null) pila.push(inicio);
  return {
    get actual() { return pila.at(-1) ?? null; },
    get longitud() { return pila.length; },
    get entradas() { return [...pila]; },
    empujar(id) {
      if (pila.at(-1) === id) return false;
      pila.push(id);
      if (pila.length > limite) pila.shift();
      return true;
    },
    reemplazar(id) {
      if (!pila.length) pila.push(id);
      else pila[pila.length - 1] = id;
    },
    retroceder() {
      if (pila.length <= 1) return null;
      pila.pop();
      return pila.at(-1);
    },
    vaciar(id = null) { pila.length = 0; if (id !== null) pila.push(id); },
  };
}
