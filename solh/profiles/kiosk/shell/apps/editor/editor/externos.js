// Cambios hechos por otros programas: comprueba la versión en el disco de las pestañas abiertas y vigila la carpeta del proyecto
// (inotify en solhd) para recargar, avisar si hay cambios sin guardar y refrescar el explorador y Git.

export function crearExternos({ E, api, raiz, aviso, h, decir, dirDe, recargar, pintarTabs, pintarArbol, cargarCarpeta, refrescarArbol, empezarCombinar, refrescarGit, signal }) {
  async function verificarExternos(soloRutas = null) {
    if (!soloRutas && !raiz.getClientRects().length) return; // el editor no está a la vista
    for (const t of E.pestanas) {
      if (t.tipo !== 'texto' || t.remoto || !t.version || (soloRutas && !soloRutas.has(t.ruta))) continue;
      if (t.eliminado && !soloRutas) continue;
      try {
        const v = (await api('/api/editor/version', { params: { ruta: t.ruta } })).version;
        if (t.eliminado) { t.eliminado = false; pintarTabs(); }
        if (v !== t.version) {
          if (!t.sucio) { await recargar(t); decir(`«${t.nombre}» cambió en el disco y se recargó.`); }
          else if (!t.externo && !t.combinar) { t.externo = true; avisarCambioExterno(t); }
        }
      } catch (e) { if (e.estado === 404 && !t.eliminado) { t.eliminado = true; pintarTabs(); decir(`«${t.nombre}» ya no existe en el disco.`, 'error'); } }
    }
  }
  /** Otro programa cambió un archivo que tiene cambios sin guardar: se ofrece qué hacer sin tocar la edición. */
  function avisarCambioExterno(t) {
    if (!aviso.hidden) { decir(`«${t.nombre}» cambió en el disco: al guardar te pediré qué hacer.`, 'error'); return; }
    aviso.hidden = false;
    aviso.replaceChildren(h('span', { texto: `«${t.nombre}» cambió en el disco y tienes cambios sin guardar.` }),
      h('button', { type: 'button', class: 'aj-boton principal', texto: 'Comparar y combinar', onclick: () => { aviso.hidden = true; empezarCombinar(t); } }),
      h('button', { type: 'button', class: 'aj-boton', texto: 'Recargar del disco', onclick: () => { aviso.hidden = true; recargar(t); } }),
      h('button', { type: 'button', class: 'aj-boton', texto: 'Ignorar', title: 'Al guardar se te volverá a preguntar', onclick: () => { aviso.hidden = true; } }));
  }

  // Vigilancia en vivo de la carpeta del proyecto (inotify en solhd): recarga pestañas sin cambios, avisa si hay cambios
  // sin guardar y refresca el explorador y Git. Si se pierden eventos, refresca todo.
  let tVigilancia = null;
  const pendientesVigilancia = { rutas: new Set(), todo: false };
  function procesarVigilancia() {
    clearTimeout(tVigilancia);
    tVigilancia = setTimeout(async () => {
      const { rutas, todo } = pendientesVigilancia;
      pendientesVigilancia.rutas = new Set(); pendientesVigilancia.todo = false;
      if (!E.proyecto) return;
      if (todo) { await refrescarArbol(); await verificarExternos(new Set(E.pestanas.map(t => t.ruta))); }
      else {
        const carpetas = new Set([...rutas].map(dirDe).filter(d => E.arbol.has(d)));
        for (const d of carpetas) { try { await cargarCarpeta(d, true); } catch { /* ya no existe */ } }
        if (carpetas.size) { E.indice = null; pintarArbol(); }
        await verificarExternos(rutas);
      }
      if (E.git?.repo || todo) refrescarGit();
    }, 250);
  }
  (async function vigilar() {
    let raizVista = null, desde = 0;
    while (!signal.aborted) {
      if (!E.proyecto) { raizVista = null; await new Promise(r => setTimeout(r, 1000)); continue; }
      if (E.proyecto !== raizVista) { raizVista = E.proyecto; desde = 0; }
      try {
        const r = await api('/api/editor/vigilar', { params: { raiz: raizVista, desde: String(desde), espera: '20' }, signal: signal });
        if (signal.aborted || E.proyecto !== raizVista) continue;
        if (desde && (r.desbordado || r.seq < desde)) pendientesVigilancia.todo = true; // eventos perdidos o vigilante nuevo
        desde = r.seq;
        for (const c of r.cambios ?? []) pendientesVigilancia.rutas.add(c);
        if (pendientesVigilancia.todo || pendientesVigilancia.rutas.size) procesarVigilancia();
      } catch (e) { if (!signal.aborted) await new Promise(r => setTimeout(r, e.estado === 404 ? 5000 : 3000)); }
    }
  })();
  addEventListener('focus', () => { verificarExternos(); if (E.proyecto && raiz.getClientRects().length) refrescarGit(); }, { signal: signal });
  function cerrar() {
    clearTimeout(tVigilancia);
    tVigilancia = null;
    pendientesVigilancia.rutas.clear();
    pendientesVigilancia.todo = false;
  }
  return { verificarExternos, cerrar };
}
