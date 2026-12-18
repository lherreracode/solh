// Selección con recuadro en el gestor de archivos: arrastrar desde un espacio vacío de la lista dibuja un rectángulo y selecciona lo que toca.
// Con Ctrl (o Shift) se suma a lo que ya estaba seleccionado. Arrastrar desde un archivo sigue siendo moverlo o copiarlo (archivos-arrastre.js).
// Recibe `P`, el contexto del panel, y lo usa siempre como `P.nombre` al momento de llamar.
import { h } from './dom.js';

const UMBRAL = 4;         // píxeles antes de que un clic se vuelva recuadro (un clic en el vacío sigue deseleccionando)
const BORDE_SCROLL = 28;  // cerca del borde de arriba o de abajo, la lista se desplaza sola
const PASO_SCROLL = 14;   // píxeles por cuadro al desplazarse

export function crearRecuadro(P) {
  let gesto = null; // { id, x0, y0, previa, caja, ultimo, cuadro }
  let omitirClic = false;

  // Coordenadas dentro del contenido de la lista (no de la ventana): así el recuadro sigue al contenido cuando la lista se desplaza.
  const enContenido = (x, y) => {
    const r = P.lista.getBoundingClientRect();
    return { x: x - r.left + P.lista.scrollLeft, y: y - r.top + P.lista.scrollTop };
  };

  P.lista.addEventListener('pointerdown', e => {
    omitirClic = false;
    if (gesto || !e.isPrimary || e.button !== 0 || e.pointerType !== 'mouse') return;
    if (e.target.closest('[data-i], .fm-cab, button, input, a')) return;
    // La barra de desplazamiento también es «la lista»: un clic ahí no empieza un recuadro.
    const r = P.lista.getBoundingClientRect();
    if (e.clientX - r.left >= P.lista.clientWidth || e.clientY - r.top >= P.lista.clientHeight) return;
    const inicio = enContenido(e.clientX, e.clientY);
    gesto = { id: e.pointerId, x0: inicio.x, y0: inicio.y, cx: e.clientX, cy: e.clientY, previa: e.ctrlKey || e.metaKey || e.shiftKey ? new Set(P.S.sel) : new Set() };
  });

  function actualizar() {
    gesto.cuadro = 0;
    const { ultimo } = gesto;
    if (!ultimo) return;
    // Cerca de los bordes la lista se desplaza sola, y el recuadro se extiende con ella.
    const r = P.lista.getBoundingClientRect();
    if (ultimo.y < r.top + BORDE_SCROLL) P.lista.scrollTop -= PASO_SCROLL;
    else if (ultimo.y > r.bottom - BORDE_SCROLL) P.lista.scrollTop += PASO_SCROLL;
    const fin = enContenido(ultimo.x, ultimo.y);
    const izq = Math.max(0, Math.min(gesto.x0, fin.x)), arr = Math.max(0, Math.min(gesto.y0, fin.y));
    const der = Math.min(P.lista.scrollWidth, Math.max(gesto.x0, fin.x)), aba = Math.min(P.lista.scrollHeight, Math.max(gesto.y0, fin.y));
    if (!gesto.caja?.isConnected) { gesto.caja = h('div', { class: 'fm-recuadro', 'aria-hidden': 'true' }); P.lista.append(gesto.caja); }
    Object.assign(gesto.caja.style, { left: izq + 'px', top: arr + 'px', width: der - izq + 'px', height: aba - arr + 'px' });
    const sel = new Set(gesto.previa);
    for (const n of P.lista.querySelectorAll('[data-i]')) {
      const c = n.getBoundingClientRect();
      const a = enContenido(c.left, c.top);
      if (a.x < der && a.x + c.width > izq && a.y < aba && a.y + c.height > arr) sel.add(Number(n.dataset.i));
    }
    P.S.sel = sel;
    P.marcarSeleccion();
    // Mientras el puntero esté en el borde, se sigue desplazando aunque no se mueva.
    if (ultimo.y < r.top + BORDE_SCROLL || ultimo.y > r.bottom - BORDE_SCROLL) gesto.cuadro = requestAnimationFrame(actualizar);
  }

  P.lista.addEventListener('pointermove', e => {
    if (gesto?.id !== e.pointerId) return;
    if (!(e.buttons & 1)) { terminar(); return; }
    if (!gesto.caja && Math.hypot(e.clientX - gesto.cx, e.clientY - gesto.cy) < UMBRAL) return;
    if (!gesto.caja) {
      try { P.lista.setPointerCapture(e.pointerId); } catch { /* sin captura: los eventos llegan mientras el puntero esté sobre la lista */ }
      // Sin elemento activo mientras se arrastra: marcarSeleccion desplaza la lista hasta el activo, y eso pelearía con el recuadro.
      P.S.activa = -1;
      omitirClic = true;
    }
    gesto.ultimo = { x: e.clientX, y: e.clientY };
    if (!gesto.cuadro) gesto.cuadro = requestAnimationFrame(actualizar);
  });

  function terminar() {
    if (!gesto) return;
    const { id, caja, cuadro } = gesto;
    if (cuadro) cancelAnimationFrame(cuadro);
    gesto = null;
    caja?.remove();
    if (P.lista.hasPointerCapture?.(id)) P.lista.releasePointerCapture(id);
    // La selección queda anclada en su primer elemento: Shift+flechas sigue desde ahí.
    if (caja) { P.S.ancla = P.S.sel.size ? Math.min(...P.S.sel) : -1; P.pintarEstado(); }
  }
  P.lista.addEventListener('pointerup', e => { if (gesto?.id === e.pointerId) { if (gesto.ultimo && gesto.caja) actualizar(); terminar(); } });
  P.lista.addEventListener('pointercancel', e => { if (gesto?.id === e.pointerId) terminar(); });
  // El clic que sigue a soltar el recuadro cae en el vacío: no tiene que borrar lo que se acaba de seleccionar.
  P.lista.addEventListener('click', e => {
    if (!omitirClic) return;
    omitirClic = false;
    e.stopImmediatePropagation();
  }, true);
  document.addEventListener('keydown', e => {
    if (e.key !== 'Escape' || !gesto?.caja) return;
    e.preventDefault();
    e.stopPropagation();
    P.S.sel = gesto.previa;
    terminar();
    P.marcarSeleccion();
  }, { capture: true, signal: P.signal });
  window.addEventListener('blur', terminar, { signal: P.signal });
  P.signal.addEventListener('abort', terminar, { once: true });
}
