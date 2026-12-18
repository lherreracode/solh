/** Atajos de teclado del Editor (los que no son de CodeMirror): se escuchan en la raíz de la ventana. */
import { h } from '../../../dom.js';
import { abrirPaleta } from './paleta.js';

export function crearAtajos({ E, abrirCarpetaDialogo, abrirRapido, activar, alternarAjuste, alternarVistaPrevia, arbol, cambiarLateral, cerrarPestana, comandos, crearNuevo, decir, guardar, guardarComo, guardarTodo, mapa, modal, paneles, pintarLateral, raiz, vista, zoom }) {
  raiz.addEventListener('keydown', e => {
    if (e.defaultPrevented) return;
    const mod = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
    if (mod && e.shiftKey && k === 'p') { e.preventDefault(); abrirPaleta({ h, modal, raiz, comandos: comandos() }); }
    else if (mod && !e.shiftKey && k === 'p') { e.preventDefault(); abrirRapido(); }
    else if (mod && e.altKey && k === 'm') { e.preventDefault(); if (mapa.visible()) mapa.cerrar(); else mapa.abrir(); }
    else if (mod && !e.shiftKey && !e.altKey && k === 'j') { e.preventDefault(); paneles.alternarTerminal(); }
    else if (mod && !e.shiftKey && !e.altKey && k === 'i') { e.preventDefault(); paneles.alternarAgente(); }
    else if (mod && e.shiftKey && k === 'f') { e.preventDefault(); cambiarLateral('buscar'); }
    else if (mod && e.shiftKey && k === 'e') { e.preventDefault(); cambiarLateral('archivos'); arbol.querySelector('.ed-nodo[tabindex="0"]')?.focus(); }
    else if (mod && !e.shiftKey && k === 'b') { e.preventDefault(); E.panelLateral = !E.panelLateral; pintarLateral(); vista.requestMeasure(); }
    else if (mod && e.shiftKey && k === 'v') { e.preventDefault(); alternarVistaPrevia(); }
    else if (mod && e.shiftKey && k === 'g') { e.preventDefault(); cambiarLateral('git'); }
    else if (mod && !e.shiftKey && k === 'n') { e.preventDefault(); crearNuevo('archivo'); }
    else if (mod && e.shiftKey && k === 'n') { e.preventDefault(); crearNuevo('carpeta'); }
    else if (mod && !e.shiftKey && k === 'o') { e.preventDefault(); abrirCarpetaDialogo(); }
    else if (mod && e.shiftKey && k === 's' && E.activa) { e.preventDefault(); guardarComo(); }
    else if (mod && e.altKey && k === 's') { e.preventDefault(); guardarTodo().then(ok => ok && decir('Todo guardado.', 'ok')); }
    else if (mod && !e.shiftKey && k === 's' && E.activa) { e.preventDefault(); guardar(); }
    else if (mod && (k === '=' || k === '+')) { e.preventDefault(); zoom(1); }
    else if (mod && k === '-') { e.preventDefault(); zoom(-1); }
    else if (mod && k === '0') { e.preventDefault(); zoom(0); }
    else if (e.altKey && !mod && k === 'z') { e.preventDefault(); alternarAjuste(); }
    else if (mod && (e.key === 'PageDown' || e.key === 'PageUp') && E.pestanas.length > 1) { e.preventDefault(); const i = E.pestanas.indexOf(E.activa), d = e.key === 'PageDown' ? 1 : -1; activar(E.pestanas[(i + d + E.pestanas.length) % E.pestanas.length]); }
    else if (mod && !e.shiftKey && k === 'w' && E.activa) { e.preventDefault(); cerrarPestana(); }
  });
}
