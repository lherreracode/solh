// Vista previa de impresión compartida por Documentos y Hojas. El servicio abre el PDF con la aplicación asociada en el sistema.
import { api } from '../../api.js';
import { h } from '../../dom.js';

/**
 * Panel de la vista previa de `id`. `avisar(titulo, mensaje)` muestra un error con el diálogo de la aplicación.
 * Devuelve `{ nodo, abrir }`: `abrir()` pide al sistema que muestre el PDF (se llama una vez al crear el panel y cada vez que se pulsa el botón).
 */
export function panelVistaPdf(id, avisar) {
  const estado = h('p', { class: 'of-vista-texto', role: 'status', texto: 'Abriendo la vista previa…' });
  const abrir = async () => {
    estado.textContent = 'Abriendo la vista previa…';
    try {
      await api('/api/oficina/pdf-abrir', { metodo: 'POST', params: { id } });
      estado.textContent = 'La vista previa se solicitó en una ventana separada.';
    } catch (e) {
      estado.textContent = 'No se pudo abrir la vista previa.';
      await avisar('No se pudo abrir la vista previa', e.message);
    }
  };
  const nodo = h('div', { class: 'of-vista-pdf of-vista-externa' },
    h('div', { class: 'of-vista-caja' },
      h('strong', { texto: 'Vista previa de impresión' }),
      estado,
      h('p', { class: 'of-vista-ayuda', texto: 'Las páginas se muestran tal como se guardarán en el PDF.' }),
      h('button', { type: 'button', class: 'aj-boton', texto: 'Abrir de nuevo', onclick: abrir })));
  return { nodo, abrir };
}
