import { h, SOLTAR_RUTAS } from '../../../dom.js';
import { despacharSuelta } from '../../../archivos-arrastre.js';
/** Arrastrar y soltar en el Editor:
 *  - dentro del explorador, soltar sobre una carpeta (o en el hueco, la raíz del proyecto) mueve el elemento;
 *  - desde Archivos de SOLH, soltar en el explorador copia al proyecto;
 *  - soltar un archivo sobre el código lo abre en una pestaña.
 *  Usa la misma operación en segundo plano que Archivos (`/api/archivos/operacion`), con su control de conflictos. */
/** ¿Mover `origen` a `destino` lo metería dentro de sí mismo (o lo dejaría donde ya está)? */
export function movimientoInvalido(origen, destino, dirDe) {
  return destino === origen || destino.startsWith(origen + '/') || dirDe(origen) === destino;
}

export function crearArrastre({ E, api, arbol, cuerpo, abrirArchivo, cargarCarpeta, pintarArbol, pintarTabs, pintarEstado, guardarSesion, decir, confirmar, base, dirDe, signal }) {
  let marcado = null;
  const marcar = n => { if (marcado === n) return; marcado?.classList.remove('ed-soltar'); marcado = n; n?.classList.add('ed-soltar'); };
  let arrastre = null;
  let omitirClic = false;
  const opciones = { capture: true, signal };
  const destinoDe = objetivo => {
    const nodo = objetivo.closest('.ed-nodo');
    if (!nodo) return { nodo: arbol, ruta: E.proyecto };
    return { nodo, ruta: nodo.dataset.tipo === 'carpeta' ? nodo.dataset.ruta : dirDe(nodo.dataset.ruta) };
  };

  function terminarArrastre() {
    if (!arrastre) return;
    const { id, globo } = arrastre;
    arrastre = null;
    globo?.remove();
    marcar(null);
    if (arbol.hasPointerCapture(id)) arbol.releasePointerCapture(id);
  }

  arbol.addEventListener('pointerdown', e => {
    omitirClic = false;
    if (arrastre || !e.isPrimary || e.button !== 0 || e.pointerType !== 'mouse') return;
    const nodo = e.target.closest('.ed-nodo');
    if (nodo) arrastre = { id: e.pointerId, x: e.clientX, y: e.clientY, nodo, proyecto: E.proyecto };
  }, { signal });

  window.addEventListener('pointermove', e => {
    if (arrastre?.id !== e.pointerId) return;
    if (!(e.buttons & 1) || arrastre.proyecto !== E.proyecto) { terminarArrastre(); return; }
    if (!arrastre.globo) {
      if (Math.hypot(e.clientX - arrastre.x, e.clientY - arrastre.y) < 6) return;
      if (!arrastre.nodo.isConnected) { terminarArrastre(); return; }
      arbol.setPointerCapture(e.pointerId);
      const icono = arrastre.nodo.querySelector('.ico:not(.ed-chev)')?.cloneNode(true);
      arrastre.globo = h('div', { class: 'fm-arrastre', 'aria-hidden': 'true' }, icono);
      document.body.append(arrastre.globo);
      omitirClic = true;
    }
    arrastre.globo.style.left = e.clientX + 'px';
    arrastre.globo.style.top = e.clientY + 'px';
    const objetivo = document.elementFromPoint(e.clientX, e.clientY);
    const destino = arbol.contains(objetivo) ? destinoDe(objetivo) : null;
    marcar(destino?.ruta && !movimientoInvalido(arrastre.nodo.dataset.ruta, destino.ruta, dirDe) ? destino.nodo : null);
  }, opciones);

  function soltarArrastre(e) {
    const { nodo, globo, proyecto } = arrastre;
    terminarArrastre();
    if (!globo || proyecto !== E.proyecto) return;
    const objetivo = document.elementFromPoint(e.clientX, e.clientY);
    const ruta = nodo.dataset.ruta;
    if (arbol.contains(objetivo)) {
      const destino = destinoDe(objetivo).ruta;
      if (destino && !movimientoInvalido(ruta, destino, dirDe)) transferir([ruta], destino, true);
      return;
    }
    despacharSuelta(objetivo, {
      rutas: [ruta], carpetas: nodo.dataset.tipo === 'carpeta' ? [ruta] : [],
      local: dirDe(ruta), subibles: nodo.dataset.subible === 'true', x: e.clientX, y: e.clientY,
    });
  }

  window.addEventListener('pointerup', e => {
    if (arrastre?.id === e.pointerId && e.button === 0) soltarArrastre(e);
  }, opciones);
  // Si queda otro botón presionado, soltar el izquierdo solo emite mouseup.
  window.addEventListener('mouseup', e => {
    if (arrastre && e.button === 0) soltarArrastre(e);
  }, opciones);
  for (const evento of ['pointercancel', 'lostpointercapture']) {
    window.addEventListener(evento, e => { if (arrastre?.id === e.pointerId) terminarArrastre(); }, opciones);
  }
  arbol.addEventListener('click', e => {
    if (!omitirClic || !e.detail) return;
    omitirClic = false;
    e.stopImmediatePropagation();
  }, opciones);
  window.addEventListener('blur', terminarArrastre, { signal });
  window.addEventListener('keydown', e => {
    if (e.key !== 'Escape' || !arrastre?.globo) return;
    e.preventDefault();
    e.stopPropagation();
    terminarArrastre();
  }, opciones);
  signal.addEventListener('abort', terminarArrastre, { once: true });

  arbol.addEventListener(SOLTAR_RUTAS, e => {
    e.stopPropagation();
    const { ruta: destino } = destinoDe(e.target);
    if (destino && e.detail.rutas.length) transferir(e.detail.rutas, destino, false);
  }, { signal });

  async function transferir(rutas, destino, mover) {
    try {
      const previa = await api('/api/archivos/conflictos', { metodo: 'POST', texto: JSON.stringify({ rutas, destino, mover }) });
      let politica = {};
      if (previa.coincidencias?.length) {
        const r = await confirmar('Ya existe en el destino', `${previa.coincidencias.map(c => `«${base(c.ruta ?? c)}»`).slice(0, 4).join(', ')} ya existe en «${base(destino)}».`,
          [{ texto: 'Cancelar', valor: null }, { texto: 'Conservar los dos', valor: 'conservar', principal: true }, { texto: 'Reemplazar', valor: 'reemplazar', peligro: true }]);
        if (!r) return;
        politica = r === 'conservar' ? { conservar: true } : { reemplazar: true };
      }
      if (mover && E.pestanas.some(t => t.sucio && rutas.some(r => t.ruta === r || t.ruta.startsWith(r + '/')))) {
        decir('Guarda los archivos abiertos antes de moverlos.', 'error'); return;
      }
      const { id } = await api('/api/archivos/operacion', { metodo: 'POST', texto: JSON.stringify({ accion: mover ? 'mover' : 'copiar', rutas, destino, ...politica }) });
      decir(mover ? 'Moviendo…' : 'Copiando…');
      let r;
      for (;;) { r = await api('/api/archivos/estado', { params: { id } }); if (r.terminado) break; await new Promise(x => setTimeout(x, 250)); }
      if (r.error) throw new Error(r.error);
      if (mover) {
        // Las pestañas abiertas siguen al archivo a su nuevo lugar (salvo que se haya conservado con otro nombre).
        for (const t of E.pestanas) for (const o of rutas) {
          if (t.ruta === o || t.ruta.startsWith(o + '/')) { t.ruta = destino + '/' + base(o) + t.ruta.slice(o.length); t.nombre = base(t.ruta); }
        }
        E.abiertas = new Set([...E.abiertas].filter(a => !rutas.some(o => a === o || a.startsWith(o + '/'))));
        for (const o of rutas) await cargarCarpeta(dirDe(o), true).catch(() => {});
      }
      E.abiertas.add(destino);
      await cargarCarpeta(destino, true).catch(() => {});
      E.indice = null; pintarArbol(); pintarTabs(); pintarEstado(); guardarSesion();
      const errores = r.resultado?.errores ?? [];
      decir(errores.length ? `Terminó con errores: ${errores[0]}` : mover ? 'Movido.' : 'Copiado al proyecto.', errores.length ? 'error' : 'ok');
    } catch (e) { decir(e.message, 'error'); }
  }

  // La zona del documento también recibe archivos cuando no hay una pestaña abierta.
  cuerpo.addEventListener(SOLTAR_RUTAS, async e => {
    e.stopPropagation();
    const carpetas = new Set(e.detail.carpetas);
    for (const r of e.detail.rutas.filter(r => !carpetas.has(r)).slice(0, 10)) await abrirArchivo(r);
  }, { signal });

  return { transferir };
}
