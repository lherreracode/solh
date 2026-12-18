// «¿Deseas abandonar el sitio?»: el aviso de una página con cambios sin guardar (`beforeunload`), con el estilo del shell. El visor manda `solh:salir`
// `{pedido, recarga}` y espera `{pedido, salir}` por el canal `salir` (ver visor/src/dialogo_salir.rs). Esc o un clic fuera = quedarse.

import { h } from './dom.js';
import { enviar, escuchar } from './puente.js';

export function iniciarDialogoSalir({ modal }) {
  // Chromium canceló el aviso por su cuenta: se cierra el diálogo como si se hubiera pulsado Esc (la respuesta que mande ya no cuenta para el visor).
  escuchar('salir-cerrar', d => {
    const velo = document.querySelector(`[data-pedido-salir="${Number(d?.pedido)}"]`)?.closest('dialog');
    velo?.dispatchEvent(new Event('cancel', { cancelable: true }));
  });
  escuchar('salir', async d => {
    if (!Number.isInteger(d?.pedido)) return;
    const recarga = d.recarga === true;
    let salir = false;
    try {
      salir = await modal({
        titulo: recarga ? '¿Deseas recargar el sitio?' : '¿Deseas abandonar el sitio?', pantalla: true,
        cuerpoNodo: h('p', { class: 'ed-modal-texto', 'data-pedido-salir': String(d.pedido), texto: 'Es posible que los cambios que implementaste no se puedan guardar.' }),
        botones: [
          { texto: 'Cancelar', valor: false },
          { texto: recarga ? 'Recargar' : 'Abandonar', valor: true, principal: true, peligro: true },
        ],
        enfocar: caja => caja.querySelector('button'),
      }) === true;
    } catch (e) { console.error('Diálogo de salida:', e); }
    enviar('salir', { pedido: d.pedido, salir });
  });
}
