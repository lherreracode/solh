import { claseTipo, iconoTipo } from './tipos.js';
/** Renderizado paginado de resultados SQL, separado del ciclo de vida de la conexión. */
export function crearRenderResultados({ h, ico, collator, numerico, pagina, exportarCsv }) {
  function tablaResultado(cols, datos, truncado, nombreCsv, edicion = null, ordenSrv = null, enlaces = null, tipos = null) {
    let orden = null, visibles = pagina, ordenadas = datos;
    const numCol = cols.map((_, i) => datos.length && datos.every(f => f[i] === null || numerico(f[i])));
    const cont = h('div', { class: 'bd-res-tabla' });
    const dibujar = () => {
      const filasOrden = ordenadas.slice(0, visibles);
      const thead = h('thead', {}, h('tr', {}, h('th', { class: 'bd-n', texto: '#' }), ...cols.map((c, i) => h('th', { class: numCol[i] ? 'num' : '', title: ordenSrv ? 'Ordenar en la base de datos (toda la tabla)' : 'Ordenar', onclick: () => {
        if (ordenSrv) { ordenSrv.alOrdenar(c); return; }
        orden = orden?.i === i ? { i, asc: !orden.asc } : { i, asc: true };
        if (numCol[i]) {
          ordenadas = datos.map(fila => ({ fila, numero: fila[i] === null ? 0 : Number(fila[i]) }))
            .sort((a, b) => {
              const x = a.fila[i], y = b.fila[i];
              if (x === null || y === null) { const r = x === y ? 0 : x === null ? -1 : 1; return orden.asc ? r : -r; }
              const r = a.numero - b.numero;
              return orden.asc ? r : -r;
            }).map(x => x.fila);
        } else {
          ordenadas = [...datos].sort((a, b) => { const x = a[i], y = b[i]; if (x === null || y === null) return x === y ? 0 : x === null ? -1 : 1; const r = collator.compare(x, y); return orden.asc ? r : -r; });
        }
        dibujar();
      } }, tipos?.[c] ? iconoTipo(h, tipos[c]) : null, c, (ordenSrv ? ordenSrv.col === c : orden?.i === i) ? h('span', { class: 'bd-ord', texto: (ordenSrv ? ordenSrv.asc : orden.asc) ? ' ▲' : ' ▼' }) : null))));
      const tbody = h('tbody', {}, ...filasOrden.map((f, k) => h('tr', {}, h('td', { class: 'bd-n', texto: String(k + 1) }), ...f.map((v, i) => v === null
        ? h('td', { class: 'nulo', texto: 'NULL' }) : enlaces?.[cols[i]] ? h('td', { class: numCol[i] ? 'num' : '' }, h('button', { type: 'button', class: 'bd-lnk bd-fk', title: `Ir a ${enlaces[cols[i]].etiqueta}`, texto: v, onclick: () => enlaces[cols[i]].ir(v) }))
          : tipos && claseTipo(tipos[cols[i]]) === 'bool' ? h('td', { class: 'bd-marca', texto: ['t', 'true', '1'].includes(String(v)) ? '[v]' : '[ ]' })
          : h('td', { class: numCol[i] ? 'num' : '', title: v.length > 40 ? v.slice(0, 600) : null, texto: v })))));
      if (edicion) {
        thead.firstElementChild.append(h('th', { class: 'bd-acc' }));
        [...tbody.rows].forEach((tr, k) => {
          const fila = filasOrden[k];
          [...tr.cells].slice(1).forEach((td, i) => { td.classList.add('editable'); td.addEventListener('dblclick', () => edicion.alEditar(fila, i)); });
          tr.append(h('td', { class: 'bd-acc' }, h('button', { type: 'button', class: 'ed-git-btn peligro', title: 'Eliminar la fila', 'aria-label': `Eliminar la fila ${k + 1}`, onclick: () => edicion.alBorrar(fila) }, ico('cerrar'))));
        });
      }
      const resto = ordenadas.length - visibles;
      cont.replaceChildren(h('div', { class: 'bd-scroll' }, h('table', { class: 'bd-grilla' }, thead, tbody)),
        ...(resto > 0 ? [h('button', { type: 'button', class: 'aj-boton bd-mas', texto: `Mostrar ${Math.min(pagina, resto)} más (${resto} sin mostrar)`, onclick: () => { visibles += pagina; dibujar(); } })] : []));
    };
    dibujar();
    return { nodo: cont, truncado, exportar: () => exportarCsv(cols, ordenadas, nombreCsv) };
  }

  function pintarRespuesta(destino, r, nombre) {
    const partes = [];
    const resumen = h('p', { class: 'bd-resumen' });
    const fallo = r.resultados.find(x => x.tipo === 'error');
    resumen.textContent = `${r.resultados.length} resultado${r.resultados.length === 1 ? '' : 's'} · ${r.ms} ms` + (r.cancelado ? ' · cancelado' : '') + (r.tiempo_agotado ? ' · tiempo máximo superado' : '');
    partes.push(resumen);
    if (r.aviso) partes.push(h('p', { class: 'aj-aviso', role: 'status', texto: r.aviso }));
    r.resultados.forEach((x, i) => {
      if (x.tipo === 'error') partes.push(h('div', { class: 'bd-error', role: 'alert' }, h('b', { texto: x.mensaje }), x.detalle ? h('span', { texto: ' ' + x.detalle }) : null, x.sentencia ? h('code', { texto: x.sentencia }) : null));
      else if (x.tipo === 'afectadas') partes.push(h('div', { class: 'bd-afectadas' }, ico('ok-marca'), x.mensaje, h('small', { texto: ` · ${x.ms} ms` })));
      else {
        const t = tablaResultado(x.columnas, x.filas, x.truncado, `${nombre}-${i + 1}`);
        partes.push(h('div', { class: 'bd-res-bloque' },
          h('div', { class: 'bd-res-cab' }, h('span', { texto: `${x.filas.length} fila${x.filas.length === 1 ? '' : 's'}${x.truncado ? '+ (hay más: sube el límite o usa LIMIT)' : ''} · ${x.columnas.length} columna${x.columnas.length === 1 ? '' : 's'} · ${x.ms} ms` }),
            h('button', { type: 'button', class: 'aj-boton', texto: 'Exportar CSV…', onclick: () => t.exportar() })), t.nodo));
      }
    });
    destino.replaceChildren(...partes);
    return !fallo;
  }

  return { tablaResultado, pintarRespuesta };
}
