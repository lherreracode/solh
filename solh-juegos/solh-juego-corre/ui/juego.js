// Entrada de LH Corre y Salta en el shell de SOLH: el motor común con la definición de este juego.
import { montarJuego } from './juegos/montar.js';
import { CORREDOR } from './corredor.js';

/** Contrato de montar del shell: `senal` se dispara al cerrar la ventana. */
export function montar(contenedor, _opciones, senal) {
  return montarJuego(contenedor, CORREDOR, senal);
}
