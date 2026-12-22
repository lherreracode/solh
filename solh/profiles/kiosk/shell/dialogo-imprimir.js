// El diálogo de impresión de SOLH. CEF no trae uno en Linux: cuando una página o el visor de PDF piden imprimir, el visor manda `solh:imprimir`
// `{pedido}` y espera por el canal `imprimir` `{pedido, opciones}` (`opciones: null` cancela). Ver visor/src/imprimir.rs.

import { h } from './dom.js';
import { api } from './api.js';
import { enviar, escuchar } from './puente.js';
import { elegirRutas } from './dialogo-archivos.js';

const CARAS = [['', 'Como diga la impresora'], ['one-sided', 'Una cara'], ['two-sided-long-edge', 'Doble faz, borde largo'], ['two-sided-short-edge', 'Doble faz, borde corto']];
export const MAX_COPIAS = 99;

/** Nombre del PDF: el título de la página si se pide y hay (sin caracteres que un nombre de archivo no admite), si no `pagina.pdf`. */
export function nombrePdf(titulo, usarTitulo = true) {
  const t = String(titulo ?? '').replace(/[\u0000-\u001f\u007f/\\:*?"<>|]+/g, ' ').replace(/\s+/g, ' ').trim().replace(/^\.+/, '').slice(0, 80).trim();
  return usarTitulo && t ? `${t}.pdf` : 'pagina.pdf';
}

/** `1-3, 5` → `1-3,5` (vacío: todas); null si no se entiende. */
export function paginas(texto) {
  const t = String(texto ?? '').replace(/\s/g, '');
  if (!t) return '';
  const bien = t.split(',').every(tramo => {
    const m = /^(\d{1,6})(?:-(\d{1,6}))?$/.exec(tramo);
    return m !== null && Number(m[1]) >= 1 && (m[2] === undefined || Number(m[2]) >= Number(m[1]));
  });
  return bien ? t : null;
}

/** `region()`: el rectángulo del monitor donde está la ventana que imprime (con varios monitores); sin él, el diálogo va a la pantalla principal. */
export function iniciarDialogoImprimir({ modal, region = () => undefined }) {
  escuchar('imprimir', async d => {
    if (!Number.isInteger(d?.pedido)) return;
    let opciones = null;
    try { opciones = await preguntar(typeof d.titulo === 'string' ? d.titulo : ''); } catch (e) { console.error('Diálogo de impresión:', e); }
    enviar('imprimir', { pedido: d.pedido, opciones });
  });

  /** «Guardar como PDF»: el usuario elige dónde con el selector de archivos del shell; el visor copia ahí el PDF que genera CEF. */
  async function guardarPdf(nombre) {
    const [ruta] = await elegirRutas({ region: region(), modo: 'guardar', titulo: 'Guardar como PDF', nombre, boton: 'Guardar', filtros: [{ descripcion: 'Documentos PDF', extensiones: ['.pdf'] }] }) ?? [];
    return ruta ? { pdf: ruta } : null;
  }

  async function preguntar(tituloPagina = '') {
    const estado = await api('/api/ajustes/impresoras').catch(e => ({ disponible: false, motivo: e.message }));
    const colas = estado.disponible ? estado.colas : [];
    const titulo = 'Imprimir';
    if (!colas.length) {
      const motivo = estado.disponible ? 'No hay ninguna impresora configurada. Agrégala en Ajustes → Impresoras.' : `No se puede imprimir: ${estado.motivo ?? 'el servicio de impresión no responde.'}`;
      await modal({ titulo, ancho: 440, pantalla: true, region: region(), cuerpoNodo: h('p', { texto: motivo }), botones: [{ texto: 'Cerrar', valor: null }] });
      return null;
    }
    const elegir = (nombre, opciones) => h('select', { class: 'aj-select', name: nombre }, ...opciones.map(([valor, texto, elegida]) => h('option', { value: valor, texto, selected: Boolean(elegida) })));
    const impresora = elegir('impresora', colas.map(c => [c.nombre, c.descripcion || c.nombre.replaceAll('_', ' '), c.predeterminada]));
    const copias = h('input', { class: 'aj-campo', name: 'copias', type: 'number', min: '1', max: String(MAX_COPIAS), value: '1' });
    const cuales = h('input', { class: 'aj-campo', name: 'paginas', type: 'text', placeholder: 'Todas (ejemplo: 1-3, 5)', spellcheck: 'false', autocomplete: 'off' });
    const caras = elegir('caras', CARAS);
    const grises = h('input', { type: 'checkbox', name: 'grises' });
    // Solo si la página tiene título: con la casilla marcada el PDF se llama como la página; sin marcar, `pagina.pdf`.
    const conTitulo = h('input', { type: 'checkbox', name: 'titulo' });
    conTitulo.checked = true;
    const error = h('p', { class: 'aj-aviso', role: 'alert', hidden: true });
    const fila = (texto, control) => h('label', { class: 'imp-fila' }, h('span', { texto }), control);
    const elegido = () => ({ impresora: impresora.value, copias: Number(copias.value), paginas: paginas(cuales.value), caras: caras.value, grises: grises.checked });
    const validar = () => {
      const o = elegido();
      error.textContent = !Number.isInteger(o.copias) || o.copias < 1 || o.copias > MAX_COPIAS ? `Las copias van de 1 a ${MAX_COPIAS}.`
        : o.paginas === null ? 'Escribe las páginas como 1-3, 5.' : '';
      error.hidden = !error.textContent;
      return error.hidden;
    };
    const r = await modal({ titulo, ancho: 440, pantalla: true, region: region(), enfocar: () => impresora,
      cuerpoNodo: h('div', { class: 'imp-form' }, fila('Impresora', impresora), fila('Copias', copias), fila('Páginas', cuales), fila('Caras', caras), fila('En blanco y negro', grises), tituloPagina ? fila('Título como nombre del PDF', conTitulo) : null, error),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Guardar como PDF', valor: 'pdf' }, { texto: 'Imprimir', valor: 'imprimir', principal: true, validar }] });
    if (r === 'pdf') return guardarPdf(nombrePdf(tituloPagina, conTitulo.checked));
    return r === 'imprimir' ? elegido() : null;
  }
}
