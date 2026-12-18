import * as LSP from '../editor-lsp.js';

/** Estados, instalación y recuperación de servidores de lenguaje en la interfaz. */
export function crearInterfazLsp({ E, dirDe, h, api, pintarEstado, decir, vista, modal, confirmar, signal }) {
  // Carpetas ya consultadas: ¿tienen Cargo.toml? (una consulta por carpeta y sesión del Editor).
  const conCargo = new Map();
  const tieneCargo = dir => {
    if (!conCargo.has(dir)) conCargo.set(dir, api('/api/archivos/propiedades', { params: { ruta: (dir === '/' ? '' : dir) + '/Cargo.toml' } }).then(() => true, () => false));
    return conCargo.get(dir);
  };
  /** rust-analyzer solo busca Cargo.toml en la raíz y un nivel más abajo: si el proyecto abierto es una carpeta que agrupa
   *  varios crates (sin workspace), falla con «Failed to discover workspace». Para Rust la raíz es la carpeta con Cargo.toml
   *  más cercana al archivo (cargo ya sube solo hasta el workspace, si lo hay). Sin ninguno, queda la raíz de siempre. */
  async function raizRust(ruta, porDefecto) {
    for (let dir = dirDe(ruta), n = 0; dir && n < 12; n++) {
      if (await tieneCargo(dir)) return dir;
      if (dir === '/' || dir === porDefecto) break;
      dir = dirDe(dir) || '/';
    }
    return porDefecto;
  }
  async function iniciarLsp(tab) {
    if (!tab || tab.tipo !== 'texto' || tab.eliminado) return;
    tab.lsp = { estado: 'iniciando' }; pintarEstado();
    tab.lspRaiz = E.proyecto && tab.ruta.startsWith(E.proyecto + '/') ? E.proyecto : dirDe(tab.ruta);
    if (tab.ruta.endsWith('.rs')) tab.lspRaiz = await raizRust(tab.ruta, tab.lspRaiz);
    if (tab.eliminado) return;
    const r = await LSP.preparar(tab.nombre, tab.ruta, tab.lspRaiz);
    if (r.estado === 'sin-soporte') { tab.lsp = { estado: 'sin-soporte' }; pintarEstado(); return; }
    tab.lsp = { estado: r.estado, srv: r.srv, clave: r.clave, mensaje: r.mensaje };
    if (r.estado === 'listo') {
      const efecto = tab.compLsp.reconfigure(r.extension);
      if (tab === E.activa) vista.dispatch({ effects: efecto }); else tab.estado = tab.estado.update({ effects: efecto }).state;
    }
    pintarEstado();
  }
  async function reiniciarLsp(tab) {
    const quitar = tab.compLsp.reconfigure([]);
    if (tab === E.activa) vista.dispatch({ effects: quitar }); else tab.estado = tab.estado.update({ effects: quitar }).state;
    if (tab.lsp?.srv) await LSP.reiniciar(tab.lsp.srv, tab.lspRaiz);
    tab.lsp = undefined; await iniciarLsp(tab);
  }
  async function dialogoErrorLsp(tab) {
    const l = tab.lsp, srv = l.srv;
    const cuerpo = h('div', {}, h('p', { class: 'ed-modal-texto', texto: `El servidor de ${srv?.nombre ?? 'lenguaje'} ${l.estado === 'error' ? 'no pudo iniciarse' : 'se detuvo'}.` }),
      l.mensaje ? h('pre', { class: 'ed-lsp-salida', texto: l.mensaje }) : null,
      srv?.manual ? h('p', { class: 'ed-modal-texto', texto: 'Si falta algo, se instala así:' }) : null, srv?.manual ? h('pre', { class: 'ed-lsp-salida', texto: srv.manual }) : null);
    const r = await modal({ titulo: `Servidor de ${srv?.nombre ?? 'lenguaje'}`, cuerpoNodo: cuerpo, botones: [{ texto: 'Cerrar', valor: null }, { texto: 'Reintentar', valor: 'otra', principal: true }] });
    if (r === 'otra') reiniciarLsp(tab);
  }
  const desuscribir = LSP.alCambiar((clave, estado, mensaje) => {
    for (const t of E.pestanas) if (t.lsp?.clave === clave && estado === 'detenido') t.lsp = { estado: 'detenido', srv: t.lsp.srv, clave, mensaje };
    pintarEstado();
  });
  signal?.addEventListener('abort', desuscribir, { once: true });

  async function actualizarDisponibilidad(id) {
    const catalogo = await LSP.cargarCatalogo(true);
    for (const t of E.pestanas) {
      if (t.lsp?.estado !== 'no-instalado' || !LSP.servidorDe(t.nombre)?.disponible) continue;
      t.lsp = undefined;
      if (t === E.activa) iniciarLsp(t);
    }
    return catalogo.find(s => s.id === id);
  }

  async function dialogoInstalar(srv) {
    try { srv = await actualizarDisponibilidad(srv.id) ?? srv; }
    catch (e) { await confirmar('No se pudo consultar el servidor', e.message, [{ texto: 'Aceptar', valor: 1, principal: true }]); return; }
    if (srv.disponible) return;
    const explicacion = `El editor puede mostrar errores y completar código de ${srv.nombre}, pero necesita su servidor de lenguaje, que no está instalado.`;
    const manual = h('div', {}, h('p', { class: 'ed-modal-texto', texto: explicacion }),
      srv.instalable ? h('p', { class: 'ed-modal-texto', texto: 'SOLH puede instalarlo ahora. Hace falta conexión a internet y puede tardar unos minutos.' })
        : h('div', {}, h('p', { class: 'ed-modal-texto', texto: srv.requiere_node ? 'Este servidor se instala con npm y este sistema no tiene Node.js. Instálalo a mano así:' : 'SOLH no puede instalarlo desde aquí. Instálalo a mano así:' }), h('pre', { class: 'ed-lsp-salida', texto: srv.manual })));
    const r = await modal({ titulo: `Servidor de ${srv.nombre}`, cuerpoNodo: manual, botones: [{ texto: 'Cerrar', valor: null }, ...(srv.instalable ? [{ texto: 'Instalar ahora', valor: 'instalar', principal: true }] : [])] });
    if (r !== 'instalar') return;
    try { await api('/api/lsp/instalar', { metodo: 'POST', params: { servidor: srv.id } }); }
    catch (e) {
      const actual = await actualizarDisponibilidad(srv.id).catch(() => null);
      if (!actual?.disponible) await confirmar('No se pudo instalar', e.message, [{ texto: 'Aceptar', valor: 1, principal: true }]);
      return;
    }
    // Mientras instala solo se ve un indicador de carga (sin el comando). Al terminar bien el diálogo se cierra solo; si falla, muestra el error y el detalle.
    const salida = h('pre', { class: 'ed-lsp-salida', hidden: true });
    const giro = h('span', { class: 'ed-lsp-giro', 'aria-hidden': 'true' });
    const estadoP = h('p', { class: 'ed-modal-texto ed-lsp-estado', role: 'status' }, giro, h('span', { texto: `Instalando el servidor de ${srv.nombre}…` }));
    const cuerpo = h('div', {}, estadoP, salida);
    let cerrado = false;
    const dialogo = modal({ titulo: `Instalando ${srv.nombre}`, cuerpoNodo: cuerpo, botones: [{ texto: 'Cerrar', valor: 1, principal: true }] }).then(() => { cerrado = true; });
    const cerrarDialogo = () => cuerpo.closest('.ed-modal')?.querySelector('button[data-valor="1"]')?.click();
    const fallo = (mensaje, detalle) => { giro.remove(); estadoP.replaceChildren(h('span', { class: 'ed-lsp-error', texto: mensaje })); if (detalle) { salida.hidden = false; salida.textContent = detalle; salida.scrollTop = salida.scrollHeight; } };
    let fin = false;
    while (!cerrado && !fin) {
      await new Promise(x => setTimeout(x, 1500));
      try {
        const e = await api('/api/lsp/instalacion', { params: { servidor: srv.id } });
        if (e.estado === 'ok') { fin = true; cerrarDialogo(); }
        else if (e.estado === 'error') { fin = true; fallo(`No se pudo instalar el servidor de ${srv.nombre}.`, e.salida || ''); }
      } catch (e) { fin = true; fallo(e.message); }
    }
    await dialogo;
    try { await actualizarDisponibilidad(srv.id); }
    catch (e) { await confirmar('No se pudo consultar el servidor', e.message, [{ texto: 'Aceptar', valor: 1, principal: true }]); }
  }


  return { iniciarLsp, reiniciarLsp, dialogoErrorLsp, dialogoInstalar };
}
