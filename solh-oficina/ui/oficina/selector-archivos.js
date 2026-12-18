// Abrir y guardar archivos de Oficina con el selector único de SOLH (`elegirRutas`, del shell), y el asistente de «Nuevo» (plantilla + carpeta).
import { api } from '../../api.js';
import { h, ico } from '../../dom.js';
import { elegirRutas } from '../../dialogo-archivos.js';

function informar(raiz, titulo, mensaje) {
  const velo = h('div', { class: 'ed-velo' });
  return new Promise(resolve => {
    const cerrar = () => { velo.remove(); resolve(); };
    velo.append(h('section', { class: 'ed-modal', role: 'alertdialog', 'aria-modal': 'true', 'aria-label': titulo },
      h('h3', { texto: titulo }), h('p', { class: 'ed-modal-texto', texto: mensaje }),
      h('div', { class: 'ed-modal-botones' }, h('button', { type: 'button', class: 'aj-boton principal', texto: 'Aceptar', onclick: cerrar }))));
    raiz.append(velo);
  });
}

/** Elige el archivo a abrir (o dónde guardar, con `guardar`) en el selector de SOLH. Devuelve la ruta o null si se cancela. */
export async function seleccionarArchivo({ titulo, inicial = '', extensiones = [], guardar = false, nombre = '' }) {
  const filtros = extensiones.length ? [{ descripcion: 'Archivos compatibles', extensiones }] : [];
  const [ruta] = await elegirRutas({ modo: guardar ? 'guardar' : 'abrir', titulo, nombre, inicial, filtros }) ?? [];
  return ruta ?? null;
}

export async function crearArchivoOficina({ raiz, tipo, titulo, extension, dir, nombre }) {
  let plantillas;
  try { plantillas = (await api('/api/oficina/plantillas', { params: { tipo } })).plantillas; }
  catch (e) { await informar(raiz, 'No se pudieron leer las plantillas', e.message); return null; }
  const selector = h('select', { class: 'aj-campo', 'aria-label': 'Plantilla' }, ...(plantillas || []).map(p => h('option', { value: p.id, texto: `${p.nombre} — ${p.descripcion}` })));
  const aviso = h('p', { class: 'of-selector-error', role: 'status', hidden: true });
  return new Promise(resolve => {
    const anterior = document.activeElement;
    const cerrar = valor => {
      velo.remove();
      if (anterior?.isConnected) anterior.focus();
      resolve(valor);
    };
    const velo = h('div', { class: 'ed-velo', onkeydown: e => { if (e.key === 'Escape') cerrar(null); } });
    const caja = h('section', { class: 'ed-modal of-nueva-modal', role: 'dialog', 'aria-modal': 'true', 'aria-label': titulo },
      h('h3', {}, ico('archivo-mas'), titulo), h('label', { class: 'ed-modal-texto', texto: 'Plantilla' }), selector,
      h('p', { class: 'ed-modal-texto', texto: 'Elige la carpeta donde quieres crear el archivo.' }), aviso,
      h('div', { class: 'ed-modal-botones' },
        h('button', { type: 'button', class: 'aj-boton', texto: 'Cancelar', onclick: () => cerrar(null) }),
        h('button', { type: 'button', class: 'aj-boton principal', texto: 'Elegir carpeta…', onclick: async () => {
          const ruta = await seleccionarArchivo({ titulo: `Nuevo ${tipo === 'hoja' ? 'libro' : 'documento'}`, inicial: dir || '', guardar: true, nombre: `${nombre}.${extension}`, extensiones: [`.${extension}`] });
          if (!ruta) return;
          const destino = ruta.toLowerCase().endsWith(`.${extension}`) ? ruta : `${ruta}.${extension}`;
          try { cerrar((await api('/api/oficina/nuevo', { metodo: 'POST', params: { tipo, plantilla: selector.value, destino } })).ruta); }
          catch (e) { aviso.textContent = `No se pudo crear el archivo: ${e.message}`; aviso.hidden = false; }
        } })));
    velo.append(caja); raiz.append(velo);
    selector.focus();
  });
}
