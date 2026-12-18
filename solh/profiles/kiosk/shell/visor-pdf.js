// Visor de PDF: una ventana del shell, con el mismo aspecto que las demás. El PDF se pide a solhd (/api/archivos/ver, que lo sirve con
// `frame-ancestors 'self'`) en un iframe del mismo origen, y WebKitGTK lo muestra con su pdf.js (el visor lo admite en visor/src/politica.rs).
// No hay ventanas nativas: así el PDF no queda fijo por encima del escritorio como una ventana de labwc.
import { urlVer } from './api.js';
import { h } from './dom.js';

const nombreDe = ruta => ruta.slice(ruta.lastIndexOf('/') + 1) || ruta;

export function montar(contenedor) {
  const marco = h('iframe', { class: 'visor-pdf-marco', title: 'Documento PDF' });
  const vacio = h('p', { class: 'visor-pdf-vacio', texto: 'Abre un PDF desde Archivos.' });
  marco.hidden = true;
  contenedor.replaceChildren(h('div', { class: 'visor-pdf' }, marco, vacio));
  const titulo = contenedor.closest('.app')?.querySelector('.ventana-titulo');

  return {
    abrir(ruta) {
      if (typeof ruta !== 'string' || !ruta) return;
      marco.src = urlVer(ruta);
      marco.hidden = false;
      vacio.hidden = true;
      if (titulo) titulo.textContent = nombreDe(ruta);
      marco.focus();
    },
    cerrar() { marco.src = 'about:blank'; },
  };
}
