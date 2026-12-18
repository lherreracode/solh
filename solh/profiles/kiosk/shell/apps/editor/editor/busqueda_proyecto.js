import { puntajePreparado } from './busqueda.js';

/** Búsqueda rápida de archivos y búsqueda de texto en el proyecto. */
export function crearBusqueda({ E, api, h, base, dirDe, puntajeArchivo, unir, modal, raiz, decir, abrirCarpetaDialogo, abrirArchivo, buscarPanel }) {
  async function abrirRapido() {
    if (!E.proyecto) { decir('Abre una carpeta para buscar sus archivos.'); return abrirCarpetaDialogo(); }
    if (!E.indice) { try { E.indice = (await api('/api/editor/archivos', { params: { raiz: E.proyecto } })); } catch (e) { decir(e.message, 'error'); return; } }
    const campo = h('input', { class: 'aj-campo ed-campo', type: 'text', placeholder: 'Escribe parte del nombre…', 'aria-label': 'Ir a archivo', spellcheck: 'false', autocomplete: 'off' });
    const lista = h('div', { class: 'ed-rapido-lista', role: 'listbox' });
    let sel = 0, items = [];
    // El índice no cambia mientras el diálogo está abierto: normalizamos cada ruta una sola vez.
    const archivos = E.indice.archivos.map(r => ({ ruta: r, minuscula: r.toLowerCase(), nombre: base(r).toLowerCase() }));
    const pintar = () => {
      const consulta = campo.value.trim().toLowerCase();
      const mejores = [];
      for (const archivo of archivos) {
        const puntaje = puntajePreparado(consulta, archivo.ruta, archivo.minuscula, archivo.nombre);
        if (puntaje < 0) continue;
        let i = mejores.findIndex(x => x.puntaje < puntaje);
        if (i < 0) i = mejores.length;
        if (i < 40) {
          mejores.splice(i, 0, { ruta: archivo.ruta, puntaje });
          if (mejores.length > 40) mejores.pop();
        }
      }
      items = mejores.map(x => x.ruta);
      sel = Math.min(sel, Math.max(0, items.length - 1));
      lista.replaceChildren(...(items.length ? items.map((r, i) => h('div', { class: 'ed-rapido-item' + (i === sel ? ' sel' : ''), role: 'option', 'aria-selected': String(i === sel), onclick: () => elegir(r) },
        h('b', { texto: base(r) }), h('small', { texto: dirDe(r) === '/' ? '' : dirDe(r) }))) : [h('p', { class: 'ed-vacio', texto: 'Ningún archivo coincide.' })]));
      lista.querySelector('.sel')?.scrollIntoView({ block: 'nearest' });
    };
    let cerrar;
    const elegir = r => { cerrar(null); abrirArchivo(unir(E.proyecto, r)); };
    campo.addEventListener('input', () => { sel = 0; pintar(); });
    campo.addEventListener('keydown', e => {
      if (e.key === 'ArrowDown') { e.preventDefault(); sel = Math.min(items.length - 1, sel + 1); pintar(); }
      else if (e.key === 'ArrowUp') { e.preventDefault(); sel = Math.max(0, sel - 1); pintar(); }
      else if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); if (items[sel]) elegir(items[sel]); }
    });
    pintar();
    const p = modal({ titulo: 'Ir a archivo', cuerpoNodo: h('div', {}, campo, lista), botones: [{ texto: 'Cerrar', valor: null }], enfocar: () => campo });
    cerrar = v => raiz.querySelectorAll('.ed-velo').forEach(x => x.remove());
    await p;
  }

  let ultimaBusqueda = { q: '', mayus: false, resultados: null };
  function pintarBuscar() {
    const campo = h('input', { class: 'aj-campo ed-campo', type: 'search', value: ultimaBusqueda.q, placeholder: 'Buscar en los archivos…', 'aria-label': 'Buscar en los archivos', spellcheck: 'false', autocomplete: 'off' });
    const mayus = h('input', { type: 'checkbox', id: 'ed-mayus', checked: ultimaBusqueda.mayus });
    const lista = h('div', { class: 'ed-resultados', role: 'list' });
    const ejecutar = async () => {
      const q = campo.value.trim();
      if (!E.proyecto) { lista.replaceChildren(h('p', { class: 'ed-vacio', texto: 'Abre una carpeta para buscar.' })); return; }
      if (q.length < 2) { lista.replaceChildren(h('p', { class: 'ed-vacio', texto: 'Escribe al menos 2 caracteres.' })); return; }
      lista.replaceChildren(h('p', { class: 'ed-vacio', texto: 'Buscando…' }));
      try {
        const d = await api('/api/editor/buscar', { params: { raiz: E.proyecto, q, mayusculas: mayus.checked ? '1' : '0' } });
        ultimaBusqueda = { q, mayus: mayus.checked, resultados: d };
        mostrarResultados(lista, d);
      } catch (e) { lista.replaceChildren(h('p', { class: 'ed-vacio error', texto: e.message })); }
    };
    campo.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); ejecutar(); } });
    buscarPanel.replaceChildren(h('div', { class: 'ed-buscar-bar' }, campo, h('label', { class: 'ed-check', for: 'ed-mayus' }, mayus, 'Distinguir mayúsculas'), h('button', { type: 'button', class: 'aj-boton principal', texto: 'Buscar', onclick: ejecutar })), lista);
    if (ultimaBusqueda.resultados) mostrarResultados(lista, ultimaBusqueda.resultados);
  }
  function mostrarResultados(lista, d) {
    if (!d.resultados.length) { lista.replaceChildren(h('p', { class: 'ed-vacio', texto: 'Sin resultados.' })); return; }
    const porArchivo = new Map();
    for (const r of d.resultados) { if (!porArchivo.has(r.ruta)) porArchivo.set(r.ruta, []); porArchivo.get(r.ruta).push(r); }
    lista.replaceChildren(h('p', { class: 'ed-resumen', texto: `${d.resultados.length}${d.truncado ? '+' : ''} coincidencias en ${porArchivo.size} archivos${d.truncado ? ' (se muestran las primeras 500)' : ''}.` }),
      ...[...porArchivo].map(([ruta, rs]) => h('div', { class: 'ed-res-archivo' }, h('div', { class: 'ed-res-nombre', title: ruta, texto: ruta }),
        ...rs.map(r => h('button', { type: 'button', class: 'ed-res-linea', onclick: () => abrirArchivo(unir(E.proyecto, ruta), { linea: r.linea, columna: r.columna }) }, h('span', { class: 'ed-res-n', texto: String(r.linea) }), h('span', { class: 'ed-res-t', texto: r.texto }))))));
  }


  return { abrirRapido, pintarBuscar };
}
