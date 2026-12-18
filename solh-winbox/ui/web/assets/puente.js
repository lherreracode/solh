// Puente entre la interfaz de Winbox (que se escribió para una app de escritorio y llama a `invoke('api', …)`) y el servicio local de SOLH:
// cada acción es una petición a /api/winbox/<acción> de solhd, con el token de sesión del shell (mismo origen y misma pestaña).
'use strict';
(() => {
  const LECTURAS = new Set(['session', 'menus', 'read', 'monitor']); // lo demás es POST
  const token = () => { try { return sessionStorage.getItem('solh.token') || ''; } catch { return ''; } };

  async function invoke(_orden, { action, query, body } = {}) {
    const url = new URL('/api/winbox/' + encodeURIComponent(action), location.origin);
    for (const [k, v] of Object.entries(query || {})) url.searchParams.set(k, v);
    const lectura = LECTURAS.has(action);
    const opciones = { method: lectura ? 'GET' : 'POST', headers: { 'X-Solh-Token': token() }, cache: 'no-store' };
    if (!lectura) {
      opciones.body = JSON.stringify(body || {});
      opciones.headers['Content-Type'] = 'application/json';
    }
    let respuesta;
    try { respuesta = await fetch(url, opciones); }
    catch { throw { status: 0, error: 'Sin conexión con el servicio del sistema (solhd).' }; }
    let datos = null;
    try { datos = await respuesta.json(); } catch { /* sin cuerpo JSON */ }
    if (!respuesta.ok) throw { status: respuesta.status, error: (datos && datos.error) || 'Error ' + respuesta.status };
    return datos;
  }

  window.__TAURI__ = { core: { invoke } };
})();
