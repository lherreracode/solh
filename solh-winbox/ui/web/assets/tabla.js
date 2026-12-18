'use strict';
// winbox-lh — tabla de filas: celdas, orden y acciones por fila. Script clásico: comparte el ámbito global con app.js (state, api, $…), que se carga después; aquí solo hay declaraciones.

// ---------- tabla ----------
function cell(row, col) {
  let v = row[col];
  if (v === undefined) return '';
  if (col === 'disabled' || col === 'running' || col === 'active' || col === 'static'
      || col === 'dynamic' || col === 'published' || col === 'allow-remote-requests') {
    const yes = v === 'true';
    const pos = (col === 'disabled') ? !yes : yes;
    return `<span class="badge ${pos ? 'yes' : 'no'}">${esc(v)}</span>`;
  }
  if ((col.endsWith('byte') || col.includes('memory') || col.includes('hdd')) && /^\d+$/.test(v)) {
    return `<span title="${esc(v)} bytes">${human(parseInt(v, 10))}</span>`;
  }
  return esc(v);
}

function human(n) {
  const u = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  let i = 0;
  while (n >= 1024 && i < u.length - 1) { n /= 1024; i++; }
  return `${n.toFixed(i ? 1 : 0)} ${u[i]}`;
}

const rowCollator = new Intl.Collator('es', { numeric: true, sensitivity: 'base' });
const numericValue = /^-?\d+(\.\d+)?$/;
function sortRows(rows, column, direction) {
  return rows.map((row) => {
    const value = row[column];
    const empty = value === undefined || value === null || value === '';
    const text = String(value);
    const numeric = !empty && numericValue.test(text);
    return { row, empty, text, numeric, number: numeric ? Number(text) : 0 };
  }).sort((a, b) => {
    if (a.empty || b.empty) {
      const r = a.empty === b.empty ? 0 : a.empty ? 1 : -1;
      return direction * r;
    }
    const r = a.numeric && b.numeric ? a.number - b.number : rowCollator.compare(a.text, b.text);
    return direction * r;
  }).map((x) => x.row);
}
function sortBy(column) {
  if (state.sortColumn === column) state.sortDirection *= -1;
  else { state.sortColumn = column; state.sortDirection = 1; }
  renderTable();
}
function renderTable() {
  const def = state.current;
  if (!def) return;
  const filter = $('#filter').value.toLowerCase();
  let rows = filter
    ? state.rows.filter((_, i) => state.searchValues[i]?.some((v) => v.includes(filter)))
    : [...state.rows];
  if (state.sortColumn !== null) {
    rows = sortRows(rows, state.sortColumn, state.sortDirection);
  }
  state.viewRows = rows;
  const hasActions = def.edit || def.toggle || def.remove;
  const cols = state.cols;
  const heading = (column, label) => {
    const active = state.sortColumn === column;
    const order = active ? (state.sortDirection === 1 ? 'ascending' : 'descending') : 'none';
    return `<th aria-sort="${order}" scope="col"><button class="sort-heading" data-sort="${esc(column)}" title="Ordenar por ${esc(label)}">${esc(label)}<span class="sort-indicator" aria-hidden="true">${active ? (state.sortDirection === 1 ? '↑' : '↓') : '↕'}</span></button></th>`;
  };
  let h = `<table><thead><tr>${heading('.id', '#')}`;
  cols.forEach((c) => (h += heading(c, c)));
  if (hasActions) h += '<th>Acciones</th>';
  h += '</tr></thead><tbody>';
  rows.forEach((r, i) => {
    const dis = r.disabled === 'true';
    h += `<tr class="${dis ? 'disabled' : ''}">`;
    h += `<td>${r['.id'] ? esc(r['.id']) : i}</td>`;
    cols.forEach((c) => (h += `<td>${cell(r, c)}</td>`));
    if (hasActions) {
      h += '<td class="rowactions">';
      if (def.edit && r['.id']) {
        h += `<button data-act="edit" data-idx="${i}" aria-label="Editar elemento" title="Editar elemento">${icon("edit")}</button>`;
      }
      if (def.toggle && r['.id']) {
        h += `<button data-act="toggle" data-id="${esc(r['.id'])}" data-dis="${dis}">${icon("power")} ${dis ? 'Habilitar' : 'Deshabilitar'}</button>`;
      }
      if (def.remove && r['.id']) {
        h += `<button class="del" data-act="remove" data-id="${esc(r['.id'])}" aria-label="Eliminar elemento" title="Eliminar elemento">${icon("trash")}</button>`;
      }
      h += '</td>';
    }
    h += '</tr>';
  });
  h += '</tbody></table>';
  if (!rows.length) h = `<div class="welcome"><div class="welcome-symbol" aria-hidden="true">≡</div><h1>${filter ? 'Sin coincidencias' : 'Sin elementos'}</h1><p>${filter ? 'Prueba con otro término o borra el filtro.' : 'Esta sección todavía no tiene registros.'}</p></div>`;
  $('#tablewrap').innerHTML = h;
  $$('#tablewrap [data-sort]').forEach(b => b.addEventListener('click', () => sortBy(b.dataset.sort)));
  setStatus(`${rows.length} de ${state.rows.length} elementos · ${new Date().toLocaleTimeString()}`);

  $$('#tablewrap button[data-act]').forEach((b) => b.addEventListener('click', onRowAction));
}

async function onRowAction(e) {
  const { act, id, dis, idx } = e.currentTarget.dataset;
  const def = state.current;
  try {
    if (act === 'edit') {
      openEdit(state.viewRows[parseInt(idx, 10)]);
      return;
    }
    if (act === 'toggle') {
      await api('exec', { method: 'POST', body: {
        menu: def.id, verb: dis === 'true' ? 'enable' : 'disable', id,
      }});
    } else if (act === 'remove') {
      if (!await ask('¿Borrar este elemento?', { okLabel: 'Borrar' })) return;
      await api('exec', { method: 'POST', body: { menu: def.id, verb: 'remove', id } });
    }
    await loadData();
  } catch (err) {
    setStatus(err.message, true);
  }
}
