'use strict';
// winbox-lh — herramientas en vivo (trazas, acciones del sistema, ping y gráficos). Script clásico: comparte el ámbito global con app.js (state, api, $…), que se carga después; aquí solo hay declaraciones.

// ---------- herramientas en vivo ----------
function stopTool() {
  if (state.toolTimer) { clearInterval(state.toolTimer); state.toolTimer = null; }
}

function renderTool(tool) {
  if (tool === 'ping') return renderPing();
  if (tool === 'traceroute') return renderTrace();
  if (tool === 'traffic') return renderGraph('traffic');
  if (tool === 'resource') return renderGraph('resource');
  if (tool === 'sysaction') return renderSysAction();
}

function renderTrace() {
  $('#tablewrap').innerHTML = `
    <div class="tool-panel">
      <form id="traceForm" class="tool-bar">
        <input id="traceAddr" placeholder="Host o IP (ej. 8.8.8.8)" value="8.8.8.8" autocomplete="off">
        <button class="btn primary" type="submit">Traceroute</button>
      </form>
      <div id="traceSummary" class="tool-summary"></div>
      <div class="tablewrap-inner"><table id="traceTable"><thead><tr>
        <th>Salto</th><th>Dirección</th><th>Pérdida</th><th>Último</th><th>Prom.</th><th>Mejor</th><th>Peor</th><th>Estado</th>
      </tr></thead><tbody></tbody></table></div>
    </div>`;
  $('#traceForm').addEventListener('submit', async (e) => {
    e.preventDefault();
    const address = $('#traceAddr').value.trim();
    if (!address) return;
    const btn = $('#traceForm button');
    btn.disabled = true; btn.textContent = 'Trazando…';
    $('#traceTable').querySelector('tbody').innerHTML = '';
    $('#traceSummary').textContent = 'Trazando ruta hacia ' + address + '…';
    try {
      const { rows } = await api('traceroute', { method: 'POST', body: { address, count: 1 } });
      const tb = $('#traceTable').querySelector('tbody');
      rows.forEach((r, i) => {
        const dead = !r.address || r.status === 'timeout';
        tb.insertAdjacentHTML('beforeend',
          `<tr class="${dead ? 'disabled' : ''}"><td>${i + 1}</td>`
          + `<td>${r.address ? esc(r.address) : '<span class="badge no">* * *</span>'}</td>`
          + `<td>${esc(r.loss || '')}</td><td>${esc(r.last || '')}</td><td>${esc(r.avg || '')}</td>`
          + `<td>${esc(r.best || '')}</td><td>${esc(r.worst || '')}</td><td>${esc(r.status || '')}</td></tr>`);
      });
      const reached = rows.some((r) => r.address === address);
      $('#traceSummary').innerHTML = `Saltos <b>${rows.length}</b> · `
        + (reached ? '<span class="badge yes">destino alcanzado</span>' : 'destino no confirmado');
    } catch (err) {
      $('#traceSummary').innerHTML = `<span class="badge no">${esc(err.message)}</span>`;
    } finally {
      btn.disabled = false; btn.textContent = 'Traceroute';
    }
  });
}

function renderSysAction() {
  $('#tablewrap').innerHTML = `
    <div class="tool-panel">
      <div class="tool-hint">Acciones de sistema del router. Requieren doble confirmación.</div>
      <div class="sysaction-grid">
        <div class="sysaction-card">
          <div class="sysaction-head">${icon('refresh')}<b>Reiniciar</b></div>
          <p>Reinicia RouterOS. La conexión se cortará unos segundos.</p>
          <button class="btn danger" data-sys="reboot">Reiniciar router</button>
        </div>
        <div class="sysaction-card">
          <div class="sysaction-head">${icon('power')}<b>Apagar</b></div>
          <p>Apaga el router. Hará falta acceso físico para encenderlo.</p>
          <button class="btn danger" data-sys="shutdown">Apagar router</button>
        </div>
      </div>
      <div id="sysMsg" class="tool-summary"></div>
    </div>`;
  const labels = { reboot: 'REINICIAR', shutdown: 'APAGAR' };
  $$('#tablewrap button[data-sys]').forEach((b) => b.addEventListener('click', async () => {
    const what = b.dataset.sys;
    if (!await ask(`¿Seguro que quieres ${what === 'reboot' ? 'reiniciar' : 'apagar'} el router?`)) return;
    const typed = await ask(`Confirmación final: escribe ${labels[what]} para continuar.`, { input: true });
    if (typed !== labels[what]) { $('#sysMsg').innerHTML = '<span class="badge no">Cancelado</span>'; return; }
    b.disabled = true;
    try {
      const r = await api('sysaction', { method: 'POST', body: { do: what } });
      $('#sysMsg').innerHTML = `<span class="badge yes">${esc(r.msg || 'Hecho')}</span>`;
    } catch (err) {
      $('#sysMsg').innerHTML = `<span class="badge no">${esc(err.message)}</span>`;
    } finally {
      b.disabled = false;
    }
  }));
}

function renderPing() {
  $('#tablewrap').innerHTML = `
    <div class="tool-panel">
      <form id="pingForm" class="tool-bar">
        <input id="pingAddr" placeholder="Host o IP (ej. 8.8.8.8)" value="8.8.8.8" autocomplete="off">
        <input id="pingCount" type="number" min="1" max="20" value="5" title="Número de pings">
        <button class="btn primary" type="submit">Ping</button>
      </form>
      <div id="pingSummary" class="tool-summary"></div>
      <div class="tablewrap-inner"><table id="pingTable"><thead><tr>
        <th>#</th><th>Host</th><th>Tamaño</th><th>TTL</th><th>Tiempo</th></tr></thead><tbody></tbody></table></div>
    </div>`;
  $('#pingForm').addEventListener('submit', async (e) => {
    e.preventDefault();
    const address = $('#pingAddr').value.trim();
    const count = parseInt($('#pingCount').value || '5', 10);
    if (!address) return;
    const btn = $('#pingForm button');
    btn.disabled = true; btn.textContent = 'Enviando…';
    $('#pingTable').querySelector('tbody').innerHTML = '';
    $('#pingSummary').textContent = 'Haciendo ping a ' + address + '…';
    try {
      const { rows } = await api('ping', { method: 'POST', body: { address, count } });
      const tb = $('#pingTable').querySelector('tbody');
      const times = [];
      rows.forEach((r, i) => {
        const t = r.time ? parseFloat(r.time) : null;
        if (t !== null && !isNaN(t)) times.push(t);
        const lost = !r.time && (r.status || !r.ttl);
        tb.insertAdjacentHTML('beforeend',
          `<tr class="${lost ? 'disabled' : ''}"><td>${i}</td><td>${esc(r.host || address)}</td>`
          + `<td>${esc(r.size || '')}</td><td>${esc(r.ttl || '')}</td>`
          + `<td>${r.time ? esc(r.time) : '<span class="badge no">timeout</span>'}</td></tr>`);
      });
      const recv = times.length;
      const loss = Math.round((1 - recv / rows.length) * 100);
      const min = recv ? Math.min(...times).toFixed(1) : '–';
      const max = recv ? Math.max(...times).toFixed(1) : '–';
      const avg = recv ? (times.reduce((a, b) => a + b, 0) / recv).toFixed(1) : '–';
      $('#pingSummary').innerHTML = `Enviados <b>${rows.length}</b> · Recibidos <b>${recv}</b> · `
        + `Perdidos <b>${loss}%</b> · min/avg/max <b>${min}/${avg}/${max} ms</b>`;
    } catch (err) {
      $('#pingSummary').innerHTML = `<span class="badge no">${esc(err.message)}</span>`;
    } finally {
      btn.disabled = false; btn.textContent = 'Ping';
    }
  });
}

function renderGraph(kind) {
  const isTraffic = kind === 'traffic';
  $('#tablewrap').innerHTML = `
    <div class="tool-panel">
      <div class="tool-bar" id="graphBar"></div>
      <div class="graph-stats" id="graphStats"></div>
      <canvas id="graphCanvas" class="graph-canvas" width="900" height="320"></canvas>
      <div class="graph-legend" id="graphLegend"></div>
    </div>`;
  const G = { a: [], b: [], max: 1, cap: 120 }; // series rolling
  const canvas = $('#graphCanvas');
  const draw = () => drawGraph(canvas, G, isTraffic);

  const tick = async () => {
    try {
      if (isTraffic) {
        const iface = $('#graphIface')?.value;
        if (!iface) return;
        const d = await api('monitor', { query: { type: 'traffic', iface } });
        push(G, d.rx, d.tx);
        $('#graphStats').innerHTML = statPair('RX', fmtbps(d.rx), 'var(--accent)')
          + statPair('TX', fmtbps(d.tx), 'var(--info)')
          + `<span class="gstat"><small>paquetes/s</small> ${d.rxpps} / ${d.txpps}</span>`;
        $('#graphLegend').innerHTML = legend('RX (descarga)', 'var(--accent)') + legend('TX (subida)', 'var(--info)');
      } else {
        const d = await api('monitor', { query: { type: 'resource' } });
        const memPct = d['mem-total'] ? Math.round(d['mem-used'] / d['mem-total'] * 100) : 0;
        push(G, d.cpu, memPct);
        G.max = 100;
        $('#graphStats').innerHTML = statPair('CPU', d.cpu + '%', 'var(--accent)')
          + statPair('Memoria', memPct + '%', 'var(--info)')
          + `<span class="gstat"><small>uptime</small> ${esc(d.uptime || '')}</span>`;
        $('#graphLegend').innerHTML = legend('CPU %', 'var(--accent)') + legend('Memoria %', 'var(--info)');
      }
      draw();
    } catch (err) {
      setStatus(err.message, true);
    }
  };

  if (isTraffic) {
    api('read', { query: { menu: 'interfaces' } }).then(({ rows }) => {
      const opts = rows.map((r) => `<option value="${esc(r.name)}">${esc(r.name)}</option>`).join('');
      $('#graphBar').innerHTML = `<label class="tool-ilabel">Interfaz <select id="graphIface">${opts}</select></label>`
        + `<span class="tool-hint">actualización 1s</span>`;
      $('#graphIface').addEventListener('change', () => { G.a.length = 0; G.b.length = 0; });
      tick();
      state.toolTimer = setInterval(tick, 1000);
    });
  } else {
    $('#graphBar').innerHTML = `<span class="tool-hint">Monitor de CPU y memoria · actualización 1s</span>`;
    tick();
    state.toolTimer = setInterval(tick, 1000);
  }
}

function push(G, a, b) {
  G.a.push(a); G.b.push(b);
  if (G.a.length > G.cap) { G.a.shift(); G.b.shift(); }
  const m = Math.max(1, ...G.a, ...G.b);
  G.max = G.max === 100 ? 100 : m;
}

function drawGraph(canvas, G, isTraffic) {
  const ctx = canvas.getContext('2d');
  const W = canvas.width, H = canvas.height, pad = 4;
  ctx.clearRect(0, 0, W, H);
  // rejilla
  ctx.strokeStyle = 'rgba(148,163,184,.15)'; ctx.lineWidth = 1;
  for (let i = 0; i <= 4; i++) {
    const y = pad + (H - 2 * pad) * i / 4;
    ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(W, y); ctx.stroke();
  }
  const plot = (arr, color) => {
    if (!arr.length) return;
    ctx.strokeStyle = color; ctx.lineWidth = 2; ctx.beginPath();
    arr.forEach((v, i) => {
      const x = (W) * i / (G.cap - 1);
      const y = H - pad - (H - 2 * pad) * Math.min(v, G.max) / G.max;
      i ? ctx.lineTo(x, y) : ctx.moveTo(x, y);
    });
    ctx.stroke();
    // relleno suave
    ctx.lineTo((W) * (arr.length - 1) / (G.cap - 1), H); ctx.lineTo(0, H); ctx.closePath();
    ctx.globalAlpha = 0.08; ctx.fillStyle = color; ctx.fill(); ctx.globalAlpha = 1;
  };
  const css = getComputedStyle(document.documentElement);
  const accent = css.getPropertyValue('--accent').trim() || '#22C55E';
  const info = css.getPropertyValue('--info').trim() || '#38BDF8';
  plot(G.a, accent);
  plot(G.b, info);
}

function statPair(label, val, color) {
  return `<span class="gstat"><small style="color:${color}">${label}</small> <b>${esc(val)}</b></span>`;
}
function legend(label, color) {
  return `<span class="leg"><i style="background:${color}"></i>${esc(label)}</span>`;
}
function fmtbps(bits) {
  const u = ['bps', 'Kbps', 'Mbps', 'Gbps'];
  let i = 0, n = bits;
  while (n >= 1000 && i < u.length - 1) { n /= 1000; i++; }
  return `${n.toFixed(i ? 1 : 0)} ${u[i]}`;
}

async function loadData() {
  if (!state.current || state.current.tool || state.loading) return;
  const menuId = state.current.id;
  state.loading = true;
  $('#btnAdd').disabled = true;
  $('#btnRefresh').disabled = true;
  $('#btnRefresh').innerHTML = `${icon("refresh", "spinning")} Actualizando…`;
  $('#tablewrap').setAttribute('aria-busy', 'true');
  setStatus('Cargando…');
  try {
    const { cols, rows, fields } = await api('read', { query: { menu: menuId } });
    if (state.current.id !== menuId) return;
    state.cols = cols;
    state.rows = rows;
    state.searchValues = rows.map((fila) => Object.values(fila).map((v) => String(v).toLowerCase()));
    state.fields = fields || {};
    renderTable();
  } catch (err) {
    if (state.current.id === menuId) {
      $('#tablewrap').innerHTML = '<div class="welcome"><div class="welcome-symbol" aria-hidden="true">!</div><h1>No se pudo cargar la sección</h1><p>Vuelve a intentarlo con el botón Actualizar.</p></div>';
      setStatus(err.message, true);
    }
  } finally {
    state.loading = false;
    $('#btnRefresh').disabled = false;
    $('#btnAdd').disabled = false;
    $('#btnRefresh').innerHTML = `${icon("refresh")} Actualizar`;
    $('#tablewrap').setAttribute('aria-busy', 'false');
    if (state.current.id !== menuId) loadData();
  }
}
