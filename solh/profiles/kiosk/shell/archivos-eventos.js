// Eventos del panel de Archivos: ratón y teclado sobre la lista (selección, abrir, atajos, búsqueda por escritura), la barra de ruta y el filtro.
// Como el resto de los módulos archivos-*.js, recibe `P`, el contexto del panel, y lee sus nombres como P.nombre al momento de usarlos.
export function crearEventos(P) {
  // Búsqueda por escritura: lo tecleado seguido salta al primer nombre que empieza así.
  let escritura = '';
  let temporizadorEscritura = null;
  P.lista.addEventListener('click', e => {
    const cab = e.target.closest('.fm-cab button[data-campo]');
    if (cab) {
      const campo = cab.dataset.campo;
      P.S.orden = { campo, asc: P.S.orden.campo === campo ? !P.S.orden.asc : campo !== 'modificado' };
      P.S.sel.clear(); P.S.activa = -1;
      P.repintar();
      return;
    }
    const n = e.target.closest('[data-i]');
    if (!n) { P.S.sel.clear(); P.S.activa = -1; P.marcarSeleccion(); return; }
    P.seleccionar(Number(n.dataset.i), { extender: e.shiftKey, alternar: e.ctrlKey || e.metaKey });
  });
  P.lista.addEventListener('dblclick', e => { const n = e.target.closest('[data-i]'); if (n) P.abrir(Number(n.dataset.i)); });
  P.lista.addEventListener('keydown', e => {
    const total = P.S.visibles.length;
    const mover = destino => {
      e.preventDefault();
      if (!total) return;
      P.seleccionar(Math.max(0, Math.min(total - 1, destino)), { extender: e.shiftKey });
    };
    const actual = P.S.activa >= 0 ? P.S.activa : -1;
    if (e.altKey && e.key === 'Enter') { e.preventDefault(); P.propiedades(); return; }
    if (e.altKey) return; // Alt+flechas las atiende el gestor entero
    const control = e.ctrlKey || e.metaKey;
    const tecla = e.key.toLowerCase();
    if (control && ['c', 'x', 'v'].includes(tecla)) {
      e.preventDefault();
      if (tecla === 'v') P.pegar();
      else P.guardarSeleccion(tecla === 'x');
      return;
    }
    if (e.key === 'F2' || e.key === 'Delete' || e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
      e.preventDefault();
      if (e.key === 'F2') P.renombrar();
      else if (e.key === 'Delete') P.descartar();
      else { const r = P.lista.getBoundingClientRect(); P.abrirMenu(r.left + 12, r.top + 12); }
      return;
    }
    const c = P.columnas();
    switch (e.key) {
      case 'ArrowDown': mover(actual < 0 ? 0 : actual + c); return;
      case 'ArrowUp': mover(actual < 0 ? 0 : actual - c); return;
      case 'ArrowRight': if (P.S.vista !== 'detalles') { mover(actual < 0 ? 0 : actual + 1); return; } break;
      case 'ArrowLeft': if (P.S.vista !== 'detalles') { mover(actual < 0 ? 0 : actual - 1); return; } break;
      case 'Home': mover(0); return;
      case 'End': mover(total - 1); return;
      case 'PageDown': mover(actual + 10); return;
      case 'PageUp': mover(actual - 10); return;
      case 'Enter': e.preventDefault(); if (actual >= 0) P.abrir(actual); return;
      case 'Backspace': e.preventDefault(); P.subir(); return;
      case 'Escape':
        e.preventDefault();
        if (P.S.filtro) { P.S.filtro = ''; P.campoFiltro.value = ''; P.repintar(); } else { P.S.sel.clear(); P.S.activa = -1; P.marcarSeleccion(); }
        return;
      default:
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') { e.preventDefault(); P.S.sel = new Set(P.S.visibles.map((_, i) => i)); P.marcarSeleccion(); return; }
    // Escribir un nombre salta al primer elemento que empiece así
    if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      escritura += e.key.toLowerCase();
      clearTimeout(temporizadorEscritura);
      temporizadorEscritura = setTimeout(() => { escritura = ''; }, 700);
      const desde = escritura.length === 1 ? actual + 1 : actual;
      const orden = [...P.S.visibles.keys()];
      const rotado = [...orden.slice(Math.max(0, desde)), ...orden.slice(0, Math.max(0, desde))];
      const hallado = rotado.find(i => P.S.visibles[i].nombre.toLowerCase().startsWith(escritura));
      if (hallado !== undefined) P.seleccionar(hallado);
    }
  });
  // Atajos que valen desde cualquier parte del gestor (también con el foco en la ubicación o el filtro)
  const atajos = e => {
    const ctrl = e.ctrlKey || e.metaKey;
    if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); P.irIndice(P.S.i - 1); }
    else if (e.altKey && e.key === 'ArrowRight') { e.preventDefault(); P.irIndice(P.S.i + 1); }
    else if (e.altKey && e.key === 'ArrowUp') { e.preventDefault(); P.subir(); }
    else if (e.key === 'F5') { e.preventDefault(); P.refrescar(); }
    else if (e.key === 'F3') { e.preventDefault(); control.ciclar(P.indice, P.S.ruta); }
    else if (ctrl && e.key.toLowerCase() === 'h') { e.preventDefault(); P.alternarOcultos(); }
    else if (ctrl && e.shiftKey && e.key.toLowerCase() === 'n') { e.preventDefault(); if (!P.enPapelera()) P.crear('carpeta'); }
    else if (ctrl && e.key.toLowerCase() === 'f') { e.preventDefault(); P.buscarArchivos(e.shiftKey); }
    else if (ctrl && e.key.toLowerCase() === 'l') { e.preventDefault(); P.editarRuta(); }
  };
  for (const zona of [P.raiz, P.barra, P.lugares]) zona.addEventListener('keydown', atajos);
  P.campoRuta.addEventListener('keydown', async e => {
    if (e.key === 'Enter') {
      e.preventDefault();
      let destino = P.campoRuta.value.trim();
      const casa = P.S.lugares.find(l => l.id === 'casa')?.ruta;
      if (casa && (destino === '~' || destino.startsWith('~/'))) destino = casa + destino.slice(1);
      if (await P.ir(destino)) P.lista.focus(); else P.campoRuta.select();
    } else if (e.key === 'Escape') { e.preventDefault(); P.campoRuta.value = P.S.ruta ?? ''; P.lista.focus(); }
  });
  P.campoRuta.addEventListener('blur', () => { P.campoRuta.value = P.S.ruta ?? ''; P.cajaRuta.classList.remove('editando'); P.pintarMigas(); });
  P.migas.addEventListener('click', e => { if (e.target === P.migas) P.editarRuta(); });
  P.campoFiltro.addEventListener('input', () => { P.S.filtro = P.campoFiltro.value; P.S.sel.clear(); P.S.activa = -1; P.repintar(); });
  P.campoFiltro.addEventListener('keydown', e => {
    if (e.key === 'Escape') { e.preventDefault(); P.S.filtro = ''; P.campoFiltro.value = ''; P.repintar(); P.lista.focus(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); P.lista.focus(); if (P.S.visibles.length) P.seleccionar(0); }
  });
}
