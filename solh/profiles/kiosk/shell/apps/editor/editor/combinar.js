// Cambios contra git (marcas en el margen y «Revertir» por bloque) y «Comparar y combinar» tu versión con la del disco.

export function crearCombinar({ E, api, leerTexto, vista, CM, h, aviso, decir, activar, guardar, pintarEstado, mostrarAvisoBorradores }) {
  /** Comparación con el último commit: marca en el margen y en el texto lo agregado, cambiado y eliminado. */
  async function aplicarDiff(tab, silencioso = false) {
    const poner = ext => {
      const efecto = tab.compDiff.reconfigure(ext);
      if (tab === E.activa) vista.dispatch({ effects: efecto }); else tab.estado = tab.estado.update({ effects: efecto }).state;
    };
    if (!tab.diff) { poner([]); return; }
    try {
      const b = await api('/api/git/base', { params: { ruta: tab.ruta } });
      if (!b.existe) { tab.diff = false; poner([]); if (!silencioso) decir('Es un archivo nuevo: no hay versión anterior con la que comparar.'); return; }
      // Cada bloque cambiado tiene «Revertir»: lo devuelve a como estaba en el último commit (se deshace con Ctrl+Z).
      const controles = (tipo, accion) => tipo === 'reject'
        ? h('button', { type: 'button', title: 'Devolver este bloque a como estaba en el último commit', texto: 'Revertir', onmousedown: accion })
        : h('span', {});
      poner(CM.unifiedMergeView({ original: b.contenido, mergeControls: tab.soloLectura ? false : controles, gutter: true, highlightChanges: true, syntaxHighlightDeletions: true }));
    } catch (e) { tab.diff = false; poner([]); if (!silencioso) decir(e.message, 'error'); }
  }
  // ---- Comparar y combinar: tu versión (editable) contra la del disco, bloque por bloque.
  async function empezarCombinar(tab, textoMio) {
    let d;
    try { d = await leerTexto(tab); }
    catch (e) { decir(e.statusCode === 404 || e.estado === 404 ? 'El archivo ya no existe en el disco: guárdalo para crearlo de nuevo.' : e.message, 'error'); return; }
    if (tab !== E.activa) activar(tab);
    if (textoMio != null) vista.dispatch({ changes: { from: 0, to: vista.state.doc.length, insert: textoMio } });
    if (tab.diff) { tab.diff = false; }
    tab.combinar = { version: d.version };
    const controles = (tipo, accion) => h('button', { type: 'button', class: tipo === 'accept' ? 'principal' : '', texto: tipo === 'accept' ? 'Mantener el mío' : (tab.remoto ? 'Usar el del servidor' : 'Usar el del disco'), onmousedown: accion });
    vista.dispatch({ effects: tab.compDiff.reconfigure(CM.unifiedMergeView({ original: d.contenido, mergeControls: controles, gutter: true, highlightChanges: true, syntaxHighlightDeletions: true })) });
    pintarCombinar(tab); pintarEstado();
  }
  function bloquesPendientes(tab) { try { return CM.getChunks(tab === E.activa ? vista.state : tab.estado)?.chunks.length ?? 0; } catch { return 0; } }
  function pintarCombinar(tab) {
    if (!tab.combinar) return;
    const n = bloquesPendientes(tab);
    aviso.hidden = false;
    aviso.replaceChildren(h('span', { texto: `Combinando «${tab.nombre}» con la versión del ${tab.remoto ? 'servidor' : 'disco'}: ${n ? `${n} bloque${n === 1 ? '' : 's'} distinto${n === 1 ? '' : 's'}. En cada uno elige «Mantener el mío» o «Usar el del ${tab.remoto ? 'servidor' : 'disco'}», o edítalo a mano.` : 'ya no quedan diferencias.'}` }),
      h('button', { type: 'button', class: 'aj-boton principal', texto: 'Terminar y guardar', onclick: () => terminarCombinar(tab, true) }),
      h('button', { type: 'button', class: 'aj-boton', texto: 'Salir sin guardar', onclick: () => terminarCombinar(tab, false) }));
  }
  async function terminarCombinar(tab, guardarAhora) {
    const version = tab.combinar?.version;
    tab.combinar = null; aviso.hidden = true;
    const efecto = tab.compDiff.reconfigure([]);
    if (tab === E.activa) vista.dispatch({ effects: efecto }); else tab.estado = tab.estado.update({ effects: efecto }).state;
    if (guardarAhora) { tab.version = version; await guardar(tab); }
    pintarEstado(); mostrarAvisoBorradores();
  }

  async function alternarDiff(tab = E.activa, activar) {
    if (!tab || tab.tipo !== 'texto' || tab.remoto) return;
    if (tab.combinar) { decir('Termina primero de combinar este archivo.'); return; }
    if (!E.git?.repo) { decir('Esta carpeta no es un repositorio de git.'); return; }
    tab.diff = activar ?? !tab.diff;
    await aplicarDiff(tab);
    pintarEstado();
  }
  return { aplicarDiff, alternarDiff, empezarCombinar, pintarCombinar, terminarCombinar };
}
