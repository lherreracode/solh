// Gestor centralizado de pantallas: valida ids, mantiene el historial, decide cuándo hay pausa real y
// notifica entrada/salida para que el motor se detenga antes de mostrar cualquier menú. Sin DOM.
import { PANTALLAS, PANTALLAS_MENU } from '../datos.js';
import { crearHistorial } from './historial.js';

const IDS = new Set(PANTALLAS);
const MENUS = new Set(PANTALLAS_MENU);

/** Las pantallas de juego son las únicas en las que puede haber simulación; un menú encima siempre pausa. */
export const esMenu = id => MENUS.has(id);
export const esPantallaValida = id => IDS.has(id);

export function crearNavegacion({
  inicio = 'splash',
  alSalir = () => {},
  alEntrar = () => {},
  alPausar = () => {},
  alReanudar = () => {},
  historial = crearHistorial({ inicio }),
} = {}) {
  if (!esPantallaValida(inicio)) throw new Error(`Pantalla inicial desconocida: ${inicio}`);
  // Arrancar en un menú ya implica pausa real: no se crea ningún bucle de simulación detrás.
  let pausado = esMenu(inicio);
  if (pausado) alPausar(inicio);

  function aplicarPausa(id) {
    const debePausar = esMenu(id);
    if (debePausar === pausado) return;
    pausado = debePausar;
    (pausado ? alPausar : alReanudar)(id);
  }

  function ir(id, datos = {}, { reemplazar = false, forzar = false } = {}) {
    if (!esPantallaValida(id)) return false;
    const anterior = historial.actual;
    if (anterior === id && !forzar) return false;
    alSalir(anterior, id, datos);
    if (reemplazar) historial.reemplazar(id);
    else historial.empujar(id);
    aplicarPausa(id);
    alEntrar(id, anterior, datos);
    return true;
  }

  function volver() {
    const anterior = historial.actual;
    const destino = historial.retroceder();
    if (!destino || destino === anterior) return null;
    alSalir(anterior, destino, { volver: true });
    aplicarPausa(destino);
    alEntrar(destino, anterior, { volver: true });
    return destino;
  }

  function reiniciar(id = inicio) {
    if (!esPantallaValida(id)) return false;
    const anterior = historial.actual;
    alSalir(anterior, id, { reiniciar: true });
    historial.vaciar(id);
    aplicarPausa(id);
    alEntrar(id, anterior, { reiniciar: true });
    return true;
  }

  return {
    ir, volver, reiniciar,
    get actual() { return historial.actual; },
    get pausado() { return pausado; },
    get historial() { return historial.entradas; },
    get longitudHistorial() { return historial.longitud; },
    esMenu: id => esMenu(id ?? historial.actual),
    cerrar() { alSalir(historial.actual, null, { cerrar: true }); historial.vaciar(); },
  };
}
