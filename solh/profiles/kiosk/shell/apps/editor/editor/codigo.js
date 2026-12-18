/** Acciones sobre el código con el servidor de lenguaje: ir a la definición, buscar referencias, renombrar y formatear.
 *  No usa los comandos de @codemirror/lsp-client para saltar entre archivos: el Editor tiene una sola vista que cambia de
 *  estado por pestaña, así que los resultados en otros archivos se abren en su pestaña con `abrirArchivo`. */
import { CM, claveLenguaje } from '../editor-cm.js';

const MAX_FORMATEAR_SIN_PREGUNTAR = 100 * 1024;

/** `file:///a/b%20c` → `/a/b c`. Solo se aceptan rutas locales absolutas. */
export function rutaDeUri(uri) {
  if (typeof uri !== 'string' || !uri.startsWith('file:///')) return null;
  try { const r = decodeURIComponent(uri.slice(7)); return r.includes('\0') ? null : r; } catch { return null; }
}
/** Posición LSP ({line, character}, UTF-16 como CodeMirror) → desplazamiento en el documento, acotado. */
export function desplazamiento(doc, p) {
  const l = doc.line(Math.max(1, Math.min(doc.lines, (p?.line ?? 0) + 1)));
  return Math.min(l.to, l.from + Math.max(0, p?.character ?? 0));
}
const aPosicion = (doc, pos) => { const l = doc.lineAt(pos); return { line: l.number - 1, character: pos - l.from }; };
/** TextEdit[] de LSP → cambios de CodeMirror, ordenados y sin solaparse. */
export function cambiosDe(doc, edits) {
  const c = (edits ?? []).map(e => ({ from: desplazamiento(doc, e.range.start), to: desplazamiento(doc, e.range.end), insert: e.newText ?? '' }))
    .sort((a, b) => a.from - b.from || a.to - b.to);
  for (let i = 1; i < c.length; i++) if (c[i].from < c[i - 1].to) throw new Error('El servidor devolvió cambios que se superponen.');
  return c;
}
/** WorkspaceEdit → Map(ruta → TextEdit[]). Rechaza crear, mover o borrar archivos. */
export function edicionesPorRuta(we) {
  const m = new Map();
  const sumar = (uri, edits) => { const r = rutaDeUri(uri); if (!r) throw new Error('El servidor quiere cambiar algo que no es un archivo local.'); m.set(r, [...(m.get(r) ?? []), ...edits]); };
  if (we?.documentChanges) {
    for (const d of we.documentChanges) {
      if (d.kind) throw new Error('El cambio también crea, mueve o borra archivos: no se aplica automáticamente.');
      sumar(d.textDocument.uri, d.edits ?? []);
    }
  } else for (const [uri, edits] of Object.entries(we?.changes ?? {})) sumar(uri, edits);
  return m;
}

export function crearAccionesCodigo({ E, vista, h, base, dirDe, abrirArchivo, activar, irA, decir, modal, confirmar, pedirTexto, pintarTabs, programarBorrador, raiz }) {
  /** Plugin del servidor de la pestaña activa, o null con un aviso de por qué no hay. */
  function servidor() {
    const t = E.activa;
    if (t?.tipo !== 'texto') return null;
    const p = CM.LSPPlugin.get(vista);
    if (!p || t.lsp?.estado !== 'listo') {
      decir(t.lsp?.estado === 'no-instalado' ? `Hace falta el servidor de ${t.lsp.srv.nombre}: instálalo desde la barra de estado.` : 'Esta acción necesita un servidor de lenguaje activo para este archivo.', 'error');
      return null;
    }
    return p;
  }
  async function pedir(metodo, extra = {}) {
    const p = servidor();
    if (!p) return undefined;
    p.client.sync();
    const pos = vista.state.selection.main.head;
    try {
      return await p.client.request(metodo, { textDocument: { uri: p.uri }, position: aPosicion(vista.state.doc, pos), ...extra });
    } catch (e) { decir(`El servidor de lenguaje no pudo responder: ${e.message ?? e}`, 'error'); return undefined; }
  }

  /** Abre (o activa) el archivo y pone el cursor en la posición LSP. */
  async function irAUbicacion(ruta, inicio) {
    if (ruta !== E.activa?.ruta) await abrirArchivo(ruta);
    if (E.activa?.ruta !== ruta || E.activa.tipo !== 'texto') return;
    irA((inicio?.line ?? 0) + 1, (inicio?.character ?? 0) + 1);
  }
  const ubicacion = l => l && (l.targetUri ? { ruta: rutaDeUri(l.targetUri), inicio: (l.targetSelectionRange ?? l.targetRange)?.start } : { ruta: rutaDeUri(l.uri), inicio: l.range?.start });

  async function definicion() {
    const r = await pedir('textDocument/definition');
    if (r === undefined) return;
    const destinos = (Array.isArray(r) ? r : r ? [r] : []).map(ubicacion).filter(x => x?.ruta);
    if (!destinos.length) { decir('No se encontró la definición de ese símbolo.'); return; }
    if (destinos.length === 1) return irAUbicacion(destinos[0].ruta, destinos[0].inicio);
    return elegirUbicacion('Definiciones', destinos);
  }

  async function referencias() {
    const r = await pedir('textDocument/references', { context: { includeDeclaration: true } });
    if (r === undefined) return;
    const lista = (r ?? []).map(ubicacion).filter(x => x?.ruta);
    if (!lista.length) { decir('No hay referencias a ese símbolo.'); return; }
    return elegirUbicacion(`${lista.length} referencia${lista.length === 1 ? '' : 's'}`, lista);
  }

  /** Lista para elegir un resultado; muestra la línea si el archivo está abierto. */
  async function elegirUbicacion(titulo, lista) {
    const texto = (ruta, ini) => {
      const t = E.pestanas.find(x => x.ruta === ruta && x.tipo === 'texto');
      const doc = t ? (t === E.activa ? vista.state.doc : t.estado.doc) : null;
      return doc && ini ? doc.line(Math.max(1, Math.min(doc.lines, ini.line + 1))).text.trim().slice(0, 160) : '';
    };
    const raizProyecto = E.proyecto ? E.proyecto + '/' : '';
    let cerrado = false;
    const caja = h('div', { class: 'ed-rapido-lista', role: 'listbox' }, ...lista.slice(0, 300).map(u =>
      h('button', { type: 'button', class: 'ed-rapido-item ed-ref', role: 'option', onclick: () => { cerrado = true; raiz.querySelectorAll('.ed-velo').forEach(x => x.remove()); irAUbicacion(u.ruta, u.inicio); } },
        h('b', { texto: `${base(u.ruta)}:${(u.inicio?.line ?? 0) + 1}` }),
        h('small', { texto: texto(u.ruta, u.inicio) || (u.ruta.startsWith(raizProyecto) ? dirDe(u.ruta.slice(raizProyecto.length)) : dirDe(u.ruta)) }))));
    const p = modal({ titulo, cuerpoNodo: h('div', {}, caja), botones: [{ texto: 'Cerrar', valor: null }], enfocar: () => caja.querySelector('button') });
    await p; return cerrado;
  }

  /** Aplica cambios al documento de una pestaña de texto (activa o no) como una sola operación que se deshace. */
  function aplicarEnPestana(t, edits) {
    const st = t === E.activa ? vista.state : t.estado;
    const changes = cambiosDe(st.doc, edits);
    if (!changes.length) return 0;
    if (t === E.activa) vista.dispatch({ changes, userEvent: 'input' });
    else { t.estado = t.estado.update({ changes, userEvent: 'input' }).state; t.sucio = true; }
    return changes.length;
  }

  async function renombrar() {
    const p = servidor();
    if (!p) return;
    const rango = vista.state.wordAt(vista.state.selection.main.head);
    if (!rango) { decir('Pon el cursor sobre el nombre que quieres cambiar.'); return; }
    const actual = vista.state.sliceDoc(rango.from, rango.to);
    const nuevo = await pedirTexto('Renombrar símbolo', `Nuevo nombre para «${actual}» en todo el proyecto:`, actual, 'Renombrar');
    if (!nuevo || nuevo === actual) return;
    if (!/^[\p{L}\p{N}_$]+$/u.test(nuevo)) { decir('El nombre solo puede tener letras, números, «_» y «$».', 'error'); return; }
    const origen = E.activa;
    const r = await pedir('textDocument/rename', { newName: nuevo });
    if (r === undefined) return;
    let porRuta;
    try { porRuta = edicionesPorRuta(r); } catch (e) { decir(e.message, 'error'); return; }
    if (!porRuta.size) { decir('El servidor no encontró nada que renombrar.'); return; }
    // Los archivos que no están abiertos se abren: todo queda como cambios sin guardar para revisarlos antes de guardar.
    for (const ruta of porRuta.keys()) if (!E.pestanas.some(t => t.ruta === ruta)) await abrirArchivo(ruta);
    if (E.activa !== origen) activar(origen);
    let total = 0, archivos = 0;
    try {
      for (const [ruta, edits] of porRuta) {
        const t = E.pestanas.find(x => x.ruta === ruta && x.tipo === 'texto');
        if (!t) continue;
        const n = aplicarEnPestana(t, edits); if (n) { total += n; archivos++; }
      }
    } catch (e) { decir(e.message, 'error'); }
    pintarTabs(); programarBorrador();
    decir(`«${actual}» → «${nuevo}»: ${total} cambio${total === 1 ? '' : 's'} en ${archivos} archivo${archivos === 1 ? '' : 's'}. Revisa y guarda (Ctrl+Alt+S guarda todo).`, 'ok');
  }

  async function formatear() {
    const t = E.activa;
    if (t?.tipo !== 'texto') return;
    if (t.soloLectura) { decir('Este archivo es de solo lectura.', 'error'); return; }
    const doc = vista.state.doc, largo = doc.length;
    if (largo > MAX_FORMATEAR_SIN_PREGUNTAR) {
      const ok = await confirmar('Formatear un archivo grande', `«${t.nombre}» tiene ${Math.round(largo / 1024)} KB. Formatearlo puede tardar y cambiar muchas líneas.`, [{ texto: 'Cancelar', valor: null }, { texto: 'Formatear', valor: 'si', principal: true }]);
      if (ok !== 'si') return;
    }
    // JSON se ordena sin servidor.
    const pSrv = t.lsp?.estado === 'listo' ? CM.LSPPlugin.get(vista) : null;
    if (['json', 'jsonc'].includes(claveLenguaje(t.nombre)) && (!pSrv || pSrv.client.hasCapability('documentFormattingProvider') === false)) {
      let valor;
      try { valor = JSON.parse(doc.toString()); } catch (e) { decir(`No es JSON válido: ${e.message}`, 'error'); return; }
      const nuevo = JSON.stringify(valor, null, 2) + (doc.toString().endsWith('\n') ? '\n' : '');
      if (nuevo === doc.toString()) { decir('Ya estaba formateado.'); return; }
      vista.dispatch({ changes: { from: 0, to: largo, insert: nuevo }, userEvent: 'input' });
      decir('JSON formateado (Ctrl+Z lo deshace).', 'ok'); return;
    }
    const p = servidor();
    if (!p) return;
    if (p.client.hasCapability('documentFormattingProvider') === false) { decir(`El servidor de ${t.lsp.srv.nombre} no sabe formatear.`, 'error'); return; }
    p.client.sync();
    const unidad = vista.state.facet(CM.indentUnit);
    let edits;
    try { edits = await p.client.request('textDocument/formatting', { textDocument: { uri: p.uri }, options: { tabSize: unidad.includes('\t') ? 4 : unidad.length, insertSpaces: !unidad.includes('\t') } }); }
    catch (e) { decir(`No se pudo formatear: ${e.message ?? e}`, 'error'); return; }
    if (E.activa !== t || vista.state.doc !== doc) { decir('El documento cambió mientras se formateaba: vuelve a intentarlo.', 'error'); return; }
    try { const n = aplicarEnPestana(t, edits ?? []); decir(n ? 'Documento formateado (Ctrl+Z lo deshace).' : 'Ya estaba formateado.', 'ok'); }
    catch (e) { decir(e.message, 'error'); }
  }

  return { definicion, referencias, renombrar, formatear };
}
