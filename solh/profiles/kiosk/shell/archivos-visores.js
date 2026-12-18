// Ver archivos desde el gestor: propiedades, abrir en el Editor, vista previa y vista de datos.
// Recibe `P`, el contexto del panel (estado, nodos y funciones de archivos.js), y lo usa siempre como `P.nombre` al momento de
// llamar: así ve los valores actuales aunque cambien.
import { api, urlVer } from './api.js';
import { h, bytes } from './dom.js';
import { extension, categoria, etiquetaTipo, unir, fechaCorta, ordenar } from './archivos-tipos.js';
import { esImagenVisible, mostrarImagen } from './archivos-visor.js';

export function crearVisores(P) {
  async function propiedades() {
    if (P.soloLocal()) return;
    const [e, otro] = P.seleccion();
    if (!e || otro) return;
    const ruta = unir(P.S.ruta, e.nombre);
    const datos = await P.ejecutar(() => api('/api/archivos/propiedades', { params: { ruta } }));
    const lineas = [
      ['Ubicación', ruta], ['Tipo', etiquetaTipo(e)], ['Tamaño', e.tipo === 'carpeta' ? 'Carpeta' : bytes(e.tamano)],
      ['Modificado', fechaCorta.format(new Date(e.modificado * 1000))],
    ];
    if (datos) lineas.push(['Permisos', datos.permisos], ['UID y GID', `${datos.uid} · ${datos.gid}`]);
    if (datos?.enlace) lineas.push(['Destino del enlace', datos.enlace]);
    await P.dialogos.modal({ titulo: e.nombre, cuerpoNodo: h('dl', { class: 'fm-propiedades' },
      lineas.flatMap(([label, valor]) => [h('dt', { texto: label }), h('dd', { texto: valor })])),
      botones: [{ texto: 'Cerrar', valor: null }] });
  }

  const abrirEditor = (ruta, proyecto = false) => document.dispatchEvent(new CustomEvent('solh:abrir-editor', { detail: { ruta, proyecto } }));

  async function verArchivo(entrada, ruta) {
    if (P.soloLocal()) return;
    if (entrada.tipo !== 'archivo' || entrada.roto) return;
    const cat = categoria(entrada);
    if (cat === 'codigo' || cat === 'script' || ['txt', 'md', 'log', 'csv'].includes(extension(entrada.nombre))) {
      abrirEditor(ruta);
      return;
    }
    // Hojas abre XLSX, XLS y ODS, y Documentos DOCX, ODT y DOC (los XLS, ODS y DOC los importa el motor de oficina).
    if (['docx', 'odt', 'doc', 'xlsx', 'xls', 'ods'].includes(extension(entrada.nombre))) {
      document.dispatchEvent(new CustomEvent('solh:abrir-oficina', { detail: { ruta } }));
      return;
    }
    if ((cat === 'video' || cat === 'musica') && ['mp3', 'ogg', 'oga', 'opus', 'wav', 'm4a', 'aac', 'flac', 'mp4', 'm4v', 'webm', 'mkv'].includes(extension(entrada.nombre))) {
      document.dispatchEvent(new CustomEvent('solh:reproducir', { detail: { ruta } }));
      return;
    }
    // Los PDF se ven en el Visor de PDF, una ventana del shell (visor-pdf.js).
    if (extension(entrada.nombre) === 'pdf') {
      document.dispatchEvent(new CustomEvent('solh:ver-pdf', { detail: { ruta } }));
      return;
    }
    if (esImagenVisible(entrada)) {
      const imagenes = ordenar(P.S.entradas.filter(e => esImagenVisible(e) && (P.S.ocultos || !e.oculto || e === entrada)), P.S.orden);
      mostrarImagen(P.S.ruta, imagenes, imagenes.indexOf(entrada));
      return;
    }
    const src = urlVer(ruta);
    let visor;
    if (cat === 'video' || cat === 'musica') {
      visor = h(cat === 'video' ? 'video' : 'audio', { src, controls: true, preload: 'metadata' });
    } else {
      // Sin una app asignada para este tipo: se abre en el editor (hex y texto siguen en el menú contextual).
      abrirEditor(ruta);
      return;
    }
    const problema = h('p', { class: 'aviso-texto', role: 'status', hidden: true, texto: 'No se pudo mostrar el archivo con este visor.' });
    visor.addEventListener('error', () => { problema.hidden = false; });
    const marco = h('div', { class: 'fm-multimedia' }, visor, problema);
    const pantalla = h('button', { type: 'button', class: 'boton-chico', texto: 'Pantalla completa', onclick: () => marco.requestFullscreen().catch(() => {}) });
    await P.dialogos.modal({ titulo: entrada.nombre, ancho: 880,
      cuerpoNodo: h('div', { class: 'fm-vista-archivo' }, marco, h('div', { class: 'fm-vista-botones' }, pantalla)),
      botones: [{ texto: 'Cerrar', valor: null }] });
  }

  async function vistaDatos(ruta, nombre, modo) {
    if (P.soloLocal()) return;
    const r = await P.ejecutar(() => api('/api/archivos/datos', { params: { ruta, modo } }));
    if (!r) return;
    const opcion = await P.dialogos.modal({ titulo: nombre, ancho: 780, cuerpoNodo: h('div', { class: 'fm-vista-archivo' },
      r.parcial ? h('p', { class: 'aviso-texto', texto: 'Vista parcial del archivo.' }) : null,
      h('pre', { class: 'fm-datos', texto: r.texto })), botones: [
      { texto: 'Cerrar', valor: null }, { texto: modo === 'hex' ? 'Ver como texto' : 'Ver en hexadecimal', valor: 'cambiar' },
    ] });
    if (opcion === 'cambiar') vistaDatos(ruta, nombre, modo === 'hex' ? 'texto' : 'hex');
  }
  return { propiedades, abrirEditor, verArchivo, vistaDatos };
}
