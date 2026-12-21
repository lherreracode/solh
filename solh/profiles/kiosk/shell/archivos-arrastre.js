// Arrastrar y soltar en el gestor de archivos: mover o copiar entre carpetas, lugares y paneles.
// Recibe `P`, el contexto del panel (estado, nodos y funciones de archivos.js), y lo usa siempre como `P.nombre` al momento de
// llamar: así ve los valores actuales aunque cambien.
import { h, SOLTAR_RUTAS, ARRASTRE_SOBRE, ARRASTRE_FIN } from './dom.js';
import { unir } from './archivos-tipos.js';

export function despacharSuelta(destino, detalle) {
  if (!destino) return;
  const objetivo = destino.closest('.fm-lista, .fm-lugares');
  if (objetivo) {
    objetivo.dispatchEvent(new CustomEvent('solh:archivos-soltar', { detail: { destino, ...detalle } }));
  } else {
    const { rutas, carpetas, x, y } = detalle;
    destino.dispatchEvent(new CustomEvent(SOLTAR_RUTAS, { bubbles: true, detail: { rutas, carpetas, x, y } }));
  }
}

export function crearArrastre(P) {
  // Arrastre propio con el puntero (no HTML5). La captura mantiene el gesto en la lista de origen; al soltar se mira qué hay
  // debajo del cursor: una lista o los lugares de cualquier gestor reciben `solh:archivos-soltar`; cualquier otra cosa
  // (terminal, Editor, agentes) recibe `SOLTAR_RUTAS`, que burbujea hasta quien lo atienda.
  let arrastre = null;
  let omitirClic = false;

  // The element that showed its own feedback for the drag (see ARRASTRE_SOBRE), told when the drag leaves it or ends.
  let receptor = null;
  function cambiarReceptor(nuevo) {
    if (receptor === nuevo) return;
    receptor?.dispatchEvent(new CustomEvent(ARRASTRE_FIN));
    receptor = nuevo;
  }
  function avisarSobre(x, y) {
    const n = arrastre.rutas.length - arrastre.carpetas.length;
    const debajo = n > 0 ? document.elementFromPoint(x, y) : null;
    const detail = { x, y, n, receptor: null };
    if (debajo && !debajo.dispatchEvent(new CustomEvent(ARRASTRE_SOBRE, { bubbles: true, cancelable: true, detail }))) cambiarReceptor(detail.receptor);
    else cambiarReceptor(null);
  }

  function terminarArrastre() {
    if (!arrastre) return;
    const { id, globo } = arrastre;
    arrastre = null;
    cambiarReceptor(null);
    globo?.remove();
    if (P.lista.hasPointerCapture(id)) P.lista.releasePointerCapture(id);
  }

  P.lista.addEventListener('pointerdown', e => {
    omitirClic = false;
    if (arrastre || P.S.cargando || !e.isPrimary || e.button !== 0 || e.pointerType !== 'mouse') return;
    const fila = e.target.closest('[data-i]');
    if (fila) arrastre = { id: e.pointerId, x: e.clientX, y: e.clientY, fila, conexion: P.remoto };
  });
  window.addEventListener('pointermove', e => {
    if (arrastre?.id !== e.pointerId) return;
    if (!(e.buttons & 1)) { terminarArrastre(); return; }
    if (!arrastre.globo) {
      if (Math.hypot(e.clientX - arrastre.x, e.clientY - arrastre.y) < 6) return;
      if (!arrastre.fila.isConnected || P.remoto !== arrastre.conexion || P.S.cargando) { terminarArrastre(); return; }
      P.lista.setPointerCapture(e.pointerId);
      const i = Number(arrastre.fila.dataset.i);
      if (!P.S.sel.has(i)) P.seleccionar(i);
      if (arrastre.conexion) {
        // Desde un servidor: las rutas no son de este equipo, así que solo sirven para descargar.
        arrastre.remoto = { conexion: arrastre.conexion, ruta: P.S.ruta,
          elementos: P.seleccion().map(e => ({ nombre: e.nombre, carpeta: e.tipo === 'carpeta' })) };
      } else {
        arrastre.rutas = P.rutasSeleccion();
        arrastre.carpetas = P.seleccion().filter(e => e.tipo === 'carpeta').map(e => unir(P.S.ruta, e.nombre));
        arrastre.local = P.S.ruta;
        arrastre.subibles = P.seleccion().every(e => (e.tipo === 'archivo' || e.tipo === 'carpeta') && !e.enlace);
      }
      const icono = arrastre.fila.querySelector('.ico')?.cloneNode(true);
      arrastre.globo = h('div', { class: 'fm-arrastre', 'aria-hidden': 'true' }, icono,
        P.S.sel.size > 1 ? h('span', { texto: String(P.S.sel.size) }) : null);
      document.body.append(arrastre.globo);
      omitirClic = true;
    }
    arrastre.globo.style.left = e.clientX + 'px';
    arrastre.globo.style.top = e.clientY + 'px';
    if (arrastre.rutas) avisarSobre(e.clientX, e.clientY);
  }, { capture: true, signal: P.signal });
  for (const evento of ['pointercancel', 'lostpointercapture']) {
    window.addEventListener(evento, e => { if (arrastre?.id === e.pointerId) terminarArrastre(); }, { capture: true, signal: P.signal });
  }
  function soltarArrastre(e) {
    const { globo, rutas, carpetas, local, subibles, remoto } = arrastre;
    terminarArrastre();
    if (!globo) return;
    const destino = document.elementFromPoint(e.clientX, e.clientY);
    if (remoto) destino?.closest('.fm-lista')?.dispatchEvent(new CustomEvent('solh:archivos-bajar', { detail: { destino, ...remoto } }));
    else despacharSuelta(destino, { rutas, carpetas, local, subibles, x: e.clientX, y: e.clientY });
  }
  window.addEventListener('pointerup', e => {
    if (arrastre?.id === e.pointerId && e.button === 0) soltarArrastre(e);
  }, { capture: true, signal: P.signal });
  // Con otro botón aún presionado, soltar el izquierdo emite mouseup sin pointerup.
  window.addEventListener('mouseup', e => {
    if (arrastre && e.button === 0) soltarArrastre(e);
  }, { capture: true, signal: P.signal });
  P.lista.addEventListener('click', e => {
    if (!omitirClic || !e.detail) return;
    omitirClic = false;
    e.stopImmediatePropagation();
  }, true);
  window.addEventListener('blur', terminarArrastre, { signal: P.signal });
  document.addEventListener('keydown', e => {
    if (e.key !== 'Escape' || !arrastre?.globo) return;
    e.preventDefault();
    e.stopPropagation();
    terminarArrastre();
  }, { capture: true, signal: P.signal });
  P.signal.addEventListener('abort', terminarArrastre, { once: true });

  P.lugares.addEventListener('solh:archivos-soltar', ({ detail: { destino, rutas, carpetas } }) => {
    if (destino.closest('li')?.querySelector('[data-lugar="papelera"]')) {
      if (!P.enPapelera()) P.trabajo('Enviando a la papelera', { accion: 'papelera', rutas });
      return;
    }
    for (const ruta of carpetas) P.anclar(ruta);
  });
  P.lista.addEventListener('solh:archivos-soltar', ({ detail: { destino, rutas, carpetas, local, subibles, x, y } }) => {
    if (P.S.cargando || P.enPapelera()) return;
    // En una conexión FTP/SFTP, soltar sube a la carpeta que se está viendo (igual que Copiar y Pegar).
    if (P.remoto) { P.subirArchivos({ rutas, carpetas, cortar: false, local, subibles }); return; }
    const fila = destino.closest('[data-i]');
    const entrada = fila ? P.S.visibles[Number(fila.dataset.i)] : null;
    preguntarAlSoltar(x, y, rutas, entrada?.tipo === 'carpeta' ? P.rutaDe(entrada) : P.S.ruta);
  });
  // Lo arrastrado desde un panel remoto y soltado en una lista local se descarga ahí (o en la carpeta sobre la que se suelta).
  P.lista.addEventListener('solh:archivos-bajar', ({ detail: { destino, conexion, ruta, elementos } }) => {
    if (P.remoto || P.S.cargando || P.enPapelera()) return;
    const fila = destino.closest('[data-i]');
    const entrada = fila ? P.S.visibles[Number(fila.dataset.i)] : null;
    P.bajarArchivos({ conexion, ruta, elementos }, entrada?.tipo === 'carpeta' ? P.rutaDe(entrada) : P.S.ruta);
  });
  /** Al soltar archivos o carpetas en una carpeta, un menú en el punto de suelta pregunta si copiarlos o moverlos (Esc o un clic fuera cancela). */
  function preguntarAlSoltar(x, y, rutas, destino) {
    if (!rutas?.length || !destino) return;
    const padre = r => r.slice(0, r.lastIndexOf('/')) || '/';
    // Soltar en la misma carpeta de origen, o una carpeta dentro de sí misma, no hace nada.
    if (rutas.every(r => padre(r) === destino) || rutas.some(r => destino === r || destino.startsWith(r + '/'))) return;
    const n = rutas.length === 1 ? (rutas[0].split('/').pop() || rutas[0]) : `${rutas.length} elementos`;
    P.menu.replaceChildren(
      h('div', { class: 'fm-menu-titulo', texto: n, title: `${n} → ${destino}` }),
      ...[['Copiar aquí', () => P.transferir(rutas, destino, false)], ['Mover aquí', () => P.transferir(rutas, destino, true)], ['Cancelar', () => {}]]
        .map(([texto, accion]) => h('button', { type: 'button', role: 'menuitem', texto, onclick: () => { P.menu.hidden = true; P.lista.focus(); accion(); } })));
    P.menu.style.maxHeight = '';
    P.menu.hidden = false;
    P.menu.style.left = Math.max(5, Math.min(x, window.innerWidth - P.menu.offsetWidth - 5)) + 'px';
    P.menu.style.top = Math.max(5, Math.min(y, window.innerHeight - P.menu.offsetHeight - 5)) + 'px';
    P.menu.querySelector('button')?.focus();
  }
  // En `document`: también avisan los paneles de otras ventanas de Archivos.
  document.addEventListener('solh:archivos-cambio', e => {
    if (e.detail !== P.contenedor && !P.contenedor.hidden) P.refrescar();
  }, { signal: P.signal });
  return { terminarArrastre, soltarArrastre, preguntarAlSoltar };
}
