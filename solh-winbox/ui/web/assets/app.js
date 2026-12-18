'use strict';
// winbox-lh — frontend. Habla con el backend Rust mediante invoke('api').

const $ = (s, el = document) => el.querySelector(s);
const $$ = (s, el = document) => [...el.querySelectorAll(s)];

// Dentro de la app de escritorio el backend es Rust: mismas acciones que tenía api.php.
async function api(action, { body = null, query = {} } = {}) {
  try {
    return await window.__TAURI__.core.invoke('api', { action, query, body });
  } catch (err) {
    const status = err && err.status;
    if (status === 401 && action !== 'connect' && action !== 'session') {
      handleSessionExpired();         // sin sesion: reabrir login sin perder el menu
    }
    throw Object.assign(new Error((err && err.error) || String(err)), { status });
  }
}

/**
 * Diálogo de confirmación propio (los confirm/prompt nativos no son fiables en el webview).
 * Devuelve true/false, o el texto escrito (null si se cancela) cuando `input` es true.
 */
function ask(message, { input = false, okLabel = 'Aceptar' } = {}) {
  return new Promise((resolve) => {
    const modal = document.createElement('div');
    modal.className = 'modal open';
    modal.innerHTML = `
      <form class="dialog edit" role="dialog" aria-modal="true">
        <h2>Confirmar</h2>
        <p class="dialog-description"></p>
        ${input ? '<div class="fields"><label><input name="answer" autocomplete="off"></label></div>' : ''}
        <div class="actions">
          <button type="button" class="btn ghost" data-cancel>Cancelar</button>
          <button type="submit" class="btn primary"></button>
        </div>
      </form>`;
    modal.querySelector('.dialog-description').textContent = message;
    modal.querySelector('[type="submit"]').textContent = okLabel;
    const previous = document.activeElement;
    const finish = (value) => { modal.remove(); previous?.focus(); resolve(value); };
    const cancel = () => finish(input ? null : false);
    modal.querySelector('form').addEventListener('submit', (e) => {
      e.preventDefault();
      finish(input ? modal.querySelector('[name="answer"]').value : true);
    });
    modal.querySelector('[data-cancel]').addEventListener('click', cancel);
    modal.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.stopPropagation(); cancel(); } });
    document.body.appendChild(modal);
    modal.querySelector(input ? '[name="answer"]' : '[type="submit"]').focus();
  });
}

// Sesion expirada en el router/PHP: detener timers y pedir reconexion
function handleSessionExpired() {
  stopTool();
  clearInterval(state.autoTimer); state.autoTimer = null;
  if ($('#connectModal').classList.contains('open')) return;
  state.resumeMenu = state.current ? state.current.id : null;
  const host = state.menus.length && $('#connectForm')?.host?.value;
  if (host) $('#connectForm').host.value = host;
  $('#connectErr').textContent = 'La sesión expiró. Vuelve a conectar para continuar.';
  openModal('connectModal');
}

const state = {
  menus: [],
  current: null,     // definicion del menu activo
  cols: [],
  rows: [],
  searchValues: [],
  autoTimer: null,
  loading: false,
  sortColumn: null,
  sortDirection: 1,
};

// ---------- conexion ----------
async function refreshSession() {
  const s = await api('session');
  if (s.connected) {
    await showWorkspace(s.host);
  } else {
    openModal('connectModal');
  }
}

// Cambiar el cifrado cambia el puerto, salvo que se haya escrito otro.
$('#connectForm').tls.addEventListener('change', (e) => {
  const port = e.target.form.port;
  if (['8728', '8729', ''].includes(port.value)) port.value = e.target.checked ? '8729' : '8728';
  $('#sinCifrar').hidden = e.target.checked;
});
// La confianza en un certificado nuevo vale solo para el router al que se le ofreció.
const olvidarOferta = () => { $('#confiarFila').hidden = true; $('#connectForm').confiar.checked = false; };
$('#connectForm').host.addEventListener('input', olvidarOferta);

$('#connectForm').addEventListener('submit', async (e) => {
  e.preventDefault();
  const f = e.target;
  const submit = f.querySelector('[type="submit"]');
  submit.disabled = true;
  submit.textContent = 'Conectando…';
  $('#connectErr').textContent = '';
  const payload = {
    host: f.host.value.trim(),
    user: f.user.value.trim(),
    pass: f.pass.value,
    port: parseInt(f.port.value || '8728', 10),
    tls: f.tls.checked,
    confiar_certificado: f.confiar.checked,
  };
  try {
    const r = await api('connect', { method: 'POST', body: payload });
    olvidarOferta();
    closeModal('connectModal');
    await showWorkspace(payload.host, r);
    if (state.resumeMenu) {               // reconexion: volver al menu donde estaba
      const resume = state.resumeMenu; state.resumeMenu = null;
      if (state.menus.some((m) => m.id === resume)) selectMenu(resume);
    }
  } catch (err) {
    $('#connectErr').textContent = err.message;
    if (err.status === 409) $('#confiarFila').hidden = false;
  } finally {
    submit.disabled = false;
    submit.innerHTML = `Conectar al router ${icon("arrow")}`;
  }
});

$('#btnDisconnect').addEventListener('click', async () => {
  await api('disconnect');
  location.reload();
});

async function showWorkspace(host, info = null) {
  $('#workspace').hidden = false;
  $('#btnDisconnect').hidden = false;
  const ci = $('#conninfo');
  ci.classList.add('live');
  ci.textContent = info
    ? `${info.identity || ''} · ${host} · RouterOS ${info.version || ''} · ${info.board || ''}`
    : `Conectado · ${host}`;
  await loadMenus();
}

// ---------- arbol de menus ----------
async function loadMenus() {
  const { menus } = await api('menus');
  state.menus = menus;
  const tree = $('#tree');
  tree.innerHTML = '';
  const groups = {};
  menus.forEach((m) => (groups[m.group] ??= []).push(m));
  // estado de colapso recordado por navegador
  let collapsed = {};
  try { collapsed = JSON.parse(localStorage.getItem('wb_collapsed') || '{}'); } catch (e) { /* noop */ }

  for (const [group, items] of Object.entries(groups)) {
    const sec = document.createElement('div');
    sec.className = 'group-sec';
    if (collapsed[group]) sec.classList.add('collapsed');

    const head = document.createElement('button');
    head.type = 'button';
    head.className = 'group';
    head.setAttribute('aria-expanded', String(!collapsed[group]));
    head.innerHTML = `${icon(({'En vivo': "power", System: "system", Interfaces: "network", IP: "globe", Firewall: "shield", PPP: "key", Queues: "sliders", Tools: "tool", Routing: "route", Log: "list"})[group], "group-icon")}<span>${esc(group)}</span><span class="chev">${icon("chevron")}</span>`;
    head.addEventListener('click', () => {
      sec.classList.toggle('collapsed');
      collapsed[group] = sec.classList.contains('collapsed');
      head.setAttribute('aria-expanded', String(!collapsed[group]));
      try { localStorage.setItem('wb_collapsed', JSON.stringify(collapsed)); } catch (e) { /* noop */ }
    });
    sec.appendChild(head);

    const body = document.createElement('div');
    body.className = 'group-body';
    items.forEach((m) => {
      const it = document.createElement('button');
      it.type = 'button';
      it.className = 'item';
      it.innerHTML = `${icon(MENU_ICONS[m.id])}<span>${esc(m.title)}</span>`;
      it.dataset.id = m.id;
      it.addEventListener('click', () => selectMenu(m.id));
      body.appendChild(it);
    });
    sec.appendChild(body);
    tree.appendChild(sec);
  }
}

async function selectMenu(id) {
  const def = state.menus.find((m) => m.id === id);
  if (!def) return;
  state.current = def;
  state.sortColumn = null;
  state.sortDirection = 1;
  $$('.tree .item').forEach((el) => {
    el.classList.toggle('active', el.dataset.id === id);
    if (el.dataset.id === id) el.setAttribute('aria-current', 'page');
    else el.removeAttribute('aria-current');
  });
  $('#welcome')?.remove();
  $('#menuTitle').textContent = def.title;
  $('#filter').value = '';
  state.rows = [];
  state.searchValues = [];
  state.cols = [];
  stopTool();
  if (def.tool) {
    clearInterval(state.autoTimer); state.autoTimer = null;
    $('#toolbar').hidden = true;
    renderTool(def.tool);
    return;
  }
  $('#toolbar').hidden = false;
  $('#btnAdd').hidden = !def.add;
  $('#tablewrap').innerHTML = '<div class="welcome"><div class="welcome-symbol" aria-hidden="true">↻</div><h1>Cargando sección…</h1><p>Consultando los datos del router.</p></div>';
  await loadData();
}

// ---------- alta / edicion ----------
const SKIP_FIELDS = new Set(['running', 'active', 'dynamic', 'rx-byte', 'tx-byte', '.id',
  'last-logged-in', 'expires-after', 'status', 'uptime', 'cpu-load', 'next-run', 'cache-used']);

$('#btnAdd').addEventListener('click', () => openEdit(null));
$('#editCancel').addEventListener('click', () => closeModal('editModal'));

// Tipo de un campo: spec del backend, o inferido del valor actual
function fieldKind(name, val) {
  const spec = (state.fields || {})[name];
  if (spec) return spec;                         // ['bool'] | ['enum',[...]] | ['num'] | ['text']
  if (val === 'true' || val === 'false') return ['bool'];
  return ['text'];
}
function normBool(v) { return (v === 'true' || v === 'yes') ? 'yes' : 'no'; }
function ctrlValue(el) { return el.dataset.kind === 'bool' ? (el.checked ? 'yes' : 'no') : el.value; }

$('#editForm').addEventListener('submit', async (e) => {
  e.preventDefault();
  const editing = state.editId != null;
  const params = {};
  $$('#editFields [data-field]').forEach((el) => {
    const name = el.dataset.field;
    const val = ctrlValue(el);
    const orig = el.dataset.orig ?? '';
    if (editing) {
      if (val !== orig) params[name] = val;        // edicion: solo lo que cambio
    } else if (el.dataset.kind === 'bool') {
      if (el.checked) params[name] = 'yes';         // alta: bool solo si marcado
    } else if (val !== '') {
      params[name] = val;                           // alta: texto/enum/num no vacio
    }
  });
  $('#editErr').textContent = '';
  if (editing && Object.keys(params).length === 0) { closeModal('editModal'); return; }
  try {
    await api('exec', { method: 'POST', body: {
      menu: state.current.id,
      verb: editing ? 'set' : 'add',
      id: editing ? state.editId : undefined,
      params,
    }});
    closeModal('editModal');
    await loadData();
  } catch (err) {
    $('#editErr').textContent = err.message;
  }
});

function openEdit(row) {
  const def = state.current;
  state.editId = row ? row['.id'] : null;
  $('#editTitle').textContent = (row ? 'Editar · ' : 'Añadir · ') + def.title;
  const box = $('#editFields');
  box.innerHTML = '';
  // orden de campos: spec del menu primero, luego el resto de la fila
  const specKeys = Object.keys(state.fields || {});
  const rowKeys = row ? Object.keys(row).filter((k) => !SKIP_FIELDS.has(k)) : [];
  const keys = [...new Set([...specKeys, ...(row ? rowKeys : state.cols)])].filter((k) => !SKIP_FIELDS.has(k));

  keys.forEach((name) => {
    const val = row ? (row[name] ?? '') : '';
    const [kind, opts] = fieldKind(name, val);
    const l = document.createElement('label');
    l.append(labelText(name));
    let ctrl;
    if (kind === 'bool') {
      ctrl = document.createElement('input');
      ctrl.type = 'checkbox';
      ctrl.checked = (val === 'true' || val === 'yes');
      ctrl.dataset.orig = normBool(val);
      l.classList.add('check');
    } else if (kind === 'enum') {
      ctrl = document.createElement('select');
      const options = opts.includes(val) ? opts : [val, ...opts];
      options.forEach((o) => {
        const op = document.createElement('option');
        op.value = o; op.textContent = o === '' ? '(ninguno)' : o;
        if (o === val) op.selected = true;
        ctrl.appendChild(op);
      });
      ctrl.dataset.orig = val;
    } else {
      ctrl = document.createElement('input');
      ctrl.type = kind === 'num' ? 'number' : 'text';
      ctrl.value = val;
      ctrl.dataset.orig = val;
    }
    ctrl.dataset.field = name;
    ctrl.dataset.kind = kind;
    ctrl.name = name;
    l.appendChild(ctrl);
    box.appendChild(l);
  });
  $('#editErr').textContent = '';
  openModal('editModal');
}

function labelText(name) {
  const span = document.createElement('span');
  span.className = 'field-label';
  span.textContent = name;
  return span;
}

// ---------- toolbar ----------
$('#btnRefresh').addEventListener('click', loadData);
$('#filter').addEventListener('input', renderTable);
function syncAutoRefresh() {
  clearInterval(state.autoTimer);
  state.autoTimer = null;
  if ($('#autoRefresh').checked) state.autoTimer = setInterval(loadData, 3000);
}
$('#autoRefresh').addEventListener('change', () => {
  syncAutoRefresh();
  if ($('#autoRefresh').checked) loadData();
});
window.addEventListener('pageshow', syncAutoRefresh);
document.addEventListener('visibilitychange', () => {
  syncAutoRefresh();
  if (!document.hidden && $('#autoRefresh').checked) loadData();
});
syncAutoRefresh();

// ---------- utilidades ----------
function setStatus(msg, isErr = false) {
  const s = $('#statusbar');
  s.textContent = msg;
  s.classList.toggle('err', isErr);
}
let modalTrigger = null;
function openModal(id) {
  modalTrigger = document.activeElement;
  const modal = $(`#${id}`);
  modal.classList.add('open');
  modal.querySelector('input, button')?.focus();
}
function closeModal(id) {
  $(`#${id}`).classList.remove('open');
  modalTrigger?.focus();
}
document.addEventListener('keydown', (e) => {
  const modal = $('.modal.open');
  if (!modal) return;
  if (e.key === 'Escape' && modal.id === 'editModal') closeModal('editModal');
  if (e.key !== 'Tab') return;
  const fields = $$('input:not([disabled]), select:not([disabled]), button:not([disabled])', modal);
  const first = fields[0], last = fields[fields.length - 1];
  if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last?.focus(); }
  else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first?.focus(); }
});
function esc(s) {
  return String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
}

refreshSession().catch((e) => {
  openModal('connectModal');
  $('#connectErr').textContent = e.message;
});
