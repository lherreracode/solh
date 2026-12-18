/** Integración Git del editor: estado, staging, commits, ramas y sincronización. */
export function crearGit({ E, modal, raiz, api, unir, h, ico, base, dirDe, letraCambio, claseCambio, tituloCambio, gitPanel, decir, confirmar, papelera, abrirArchivo, alternarDiff, recargar, pintarLateral, pintarArbol, pintarEstado, aplicarDiff, pedirTexto, menus, cerrarMenu, refrescarArbol, verificarExternos, hace }) {
  async function refrescarGit() {
    if (!E.proyecto) { E.git = null; E.gitMapa = new Map(); pintarGit(); return; }
    try { E.git = await api('/api/git/estado', { params: { raiz: E.proyecto } }); } catch (e) { E.git = { repo: false, error: e.message }; }
    E.gitMapa = new Map((E.git.cambios ?? []).map(c => [unir(E.git.raiz, c.ruta), c]));
    pintarLateral(); pintarGit(); pintarArbol(); pintarEstado();
    for (const t of E.pestanas) if (t.diff) await aplicarDiff(t, true);
  }

  const llamarGit = async (ruta, params, texto, exito) => {
    try { const r = await api(ruta, { metodo: 'POST', params, texto }); if (exito) decir(exito, 'ok'); return r; }
    catch (e) { e.mensaje = e.message; throw e; }
  };
  async function accionGit(ruta, params, texto, exito) {
    try { await llamarGit(ruta, { raiz: E.git.raiz, ...params }, texto, exito); }
    catch (e) { await confirmar('Git', e.message, [{ texto: 'Aceptar', valor: 1, principal: true }]); }
    await refrescarGit();
  }
  const rutasAbs = lista => lista.map(c => unir(E.git.raiz, c.ruta)).join('\n');

  function filaCambio(c, tipo) {
    const l = tipo === 'preparado' ? (c.x === 'A' ? 'A' : c.x) : letraCambio(c), abs = unir(E.git.raiz, c.ruta);
    const botones = [];
    if (tipo === 'preparado') botones.push(h('button', { type: 'button', class: 'ed-git-btn', title: 'Quitar de lo preparado', 'aria-label': `Quitar ${c.ruta} de lo preparado`, onclick: e => { e.stopPropagation(); accionGit('/api/git/quitar', {}, abs); } }, '−'));
    else {
      botones.push(h('button', { type: 'button', class: 'ed-git-btn', title: 'Preparar para el commit', 'aria-label': `Preparar ${c.ruta}`, onclick: e => { e.stopPropagation(); accionGit('/api/git/preparar', {}, abs); } }, '+'));
      botones.push(h('button', { type: 'button', class: 'ed-git-btn peligro', title: tipo === 'nuevo' ? 'Enviar a la papelera' : 'Descartar los cambios', 'aria-label': `${tipo === 'nuevo' ? 'Enviar a la papelera' : 'Descartar'} ${c.ruta}`,
        onclick: async e => { e.stopPropagation(); await descartarCambio(c, tipo); } }, tipo === 'nuevo' ? '🗑' : '↶'));
    }
    return h('div', { class: 'ed-git-fila', role: 'listitem', title: c.ruta, onclick: () => abrirArchivo(abs).then(t => { if (l !== 'D' && l !== 'U') alternarDiff(t, true); }) },
      h('span', { class: 'ed-git-letra git-' + claseCambio(l), title: tituloCambio(l), texto: l }),
      h('span', { class: 'ed-git-nombre', texto: base(c.ruta) }), h('span', { class: 'ed-git-dir', texto: dirDe(c.ruta) === '/' || !c.ruta.includes('/') ? '' : dirDe(c.ruta) }),
      h('span', { class: 'ed-git-botones' }, ...botones));
  }

  async function descartarCambio(c, tipo) {
    const abs = unir(E.git.raiz, c.ruta);
    if (tipo === 'nuevo') { await papelera(abs); await refrescarGit(); return; }
    const r = await confirmar('Descartar los cambios', `Se perderán los cambios sin preparar de «${base(c.ruta)}». Esto no se puede deshacer.`, [{ texto: 'Cancelar', valor: null }, { texto: 'Descartar', valor: 'ok', peligro: true, principal: true }]);
    if (r !== 'ok') return;
    await accionGit('/api/git/descartar', { ruta: abs }, undefined, 'Cambios descartados.');
    const t = E.pestanas.find(x => x.ruta === abs);
    if (t && t.tipo === 'texto') await recargar(t);
  }

  /** Descarta los cambios sin preparar de todos los archivos con seguimiento (lo preparado y los archivos nuevos no se tocan). */
  async function descartarTodo(lista) {
    if (!lista.length) return;
    const nombres = lista.map(c => base(c.ruta)).slice(0, 5).join(', ') + (lista.length > 5 ? '…' : '');
    const abiertas = E.pestanas.filter(t => t.sucio && lista.some(c => unir(E.git.raiz, c.ruta) === t.ruta));
    const r = await confirmar('Descartar todos los cambios', `Se perderán los cambios sin preparar de ${lista.length} archivo${lista.length === 1 ? '' : 's'} (${nombres}). Lo preparado y los archivos nuevos no se tocan. Esto no se puede deshacer.${abiertas.length ? ` También se perderá lo que no guardaste en ${abiertas.map(t => t.nombre).join(', ')}.` : ''}`,
      [{ texto: 'Cancelar', valor: null }, { texto: `Descartar ${lista.length}`, valor: 'ok', peligro: true, principal: true }]);
    if (r !== 'ok') return;
    const raizGit = E.git.raiz, fallos = [];
    for (const c of lista) {
      try { await api('/api/git/descartar', { metodo: 'POST', params: { raiz: raizGit, ruta: unir(raizGit, c.ruta) } }); }
      catch (e) { fallos.push(`${c.ruta}: ${e.message}`); }
    }
    for (const c of lista) { const t = E.pestanas.find(x => x.ruta === unir(raizGit, c.ruta)); if (t && t.tipo === 'texto') await recargar(t); }
    await refrescarGit();
    if (fallos.length) await confirmar('Algunos cambios no se descartaron', fallos.slice(0, 5).join('\n'), [{ texto: 'Aceptar', valor: 1, principal: true }]);
    else decir(`Cambios descartados en ${lista.length} archivo${lista.length === 1 ? '' : 's'}.`, 'ok');
  }

  function pintarGit() {
    const g = E.git;
    if (!E.proyecto) { gitPanel.replaceChildren(h('p', { class: 'ed-vacio', texto: 'Abre una carpeta para ver sus cambios.' })); return; }
    if (!g) { gitPanel.replaceChildren(h('p', { class: 'ed-vacio', texto: 'Cargando…' })); return; }
    if (!g.repo) {
      gitPanel.replaceChildren(h('p', { class: 'ed-vacio', texto: g.error ?? 'Esta carpeta no es un repositorio de git.' }),
        ...(g.error || !E.proyecto ? [] : [h('button', { type: 'button', class: 'aj-boton principal ed-git-iniciar', texto: 'Iniciar repositorio', title: 'Ejecuta «git init» en la carpeta del proyecto', onclick: async () => {
          try { await api('/api/git/iniciar', { metodo: 'POST', params: { raiz: E.proyecto } }); decir('Repositorio creado.', 'ok'); await refrescarGit(); pintarGit(); pintarLateral(); pintarArbol(); }
          catch (e) { decir(e.message, 'error'); }
        } })]));
      return;
    }
    const preparados = g.cambios.filter(c => c.x !== ' ' && c.x !== '?'), sin = g.cambios.filter(c => c.y !== ' ' && c.y !== '?'), nuevos = g.cambios.filter(c => c.x === '?');
    const grupo = (titulo, lista, tipo, acciones) => lista.length ? h('section', { class: 'ed-git-grupo' }, h('h4', {}, titulo, h('span', { class: 'ed-contador', texto: String(lista.length) }), h('span', { class: 'ed-git-botones' }, ...(acciones ?? []))),
      h('div', { role: 'list' }, ...lista.map(c => filaCambio(c, tipo)))) : null;
    const mensaje = h('textarea', { class: 'ed-git-mensaje', placeholder: 'Mensaje del commit', 'aria-label': 'Mensaje del commit', rows: '3', spellcheck: 'true' });
    mensaje.value = E.mensajeCommit ?? '';
    const pendientes = sin.length; // cambios con seguimiento sin preparar: el commit puede prepararlos todos
    const sePuede = () => (preparados.length || pendientes) && !!(E.mensajeCommit ?? '').trim();
    mensaje.addEventListener('input', () => { E.mensajeCommit = mensaje.value; boton.disabled = !sePuede(); });
    mensaje.addEventListener('keydown', e => { if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') { e.preventDefault(); hacerCommit(); } });
    const boton = h('button', { type: 'button', class: 'aj-boton principal ed-git-commit', texto: `Commit${preparados.length ? ` (${preparados.length})` : ''}`, title: 'Ctrl+Intro', disabled: !sePuede(), onclick: () => hacerCommit() });
    async function hacerCommit(yaPreparado = false) {
      const texto = (E.mensajeCommit ?? '').trim();
      if (!texto || (!preparados.length && !pendientes)) return;
      if (!preparados.length && !yaPreparado) {
        // Como en codelh: sin nada preparado, se ofrece preparar todos los cambios con seguimiento (no los archivos nuevos).
        const r = await confirmar('No hay cambios preparados', `¿Preparar los ${pendientes} cambio${pendientes === 1 ? '' : 's'} pendiente${pendientes === 1 ? '' : 's'} y hacer el commit con todos?${nuevos.length ? ` Los ${nuevos.length} archivo${nuevos.length === 1 ? '' : 's'} sin seguimiento no se incluyen.` : ''}`,
          [{ texto: 'Cancelar', valor: null }, { texto: 'Preparar todo y hacer commit', valor: 'ok', principal: true }]);
        if (r !== 'ok') return;
        try { await llamarGit('/api/git/preparar', { raiz: g.raiz }, rutasAbs(sin)); }
        catch (e) { await confirmar('No se pudieron preparar los cambios', e.message, [{ texto: 'Aceptar', valor: 1, principal: true }]); await refrescarGit(); return; }
      }
      try { await llamarGit('/api/git/commit', { raiz: g.raiz }, texto, 'Commit hecho.'); E.mensajeCommit = ''; E.historial = null; }
      catch (e) {
        if (e.estado === 412) { if (await pedirIdentidad()) return hacerCommit(true); await refrescarGit(); return; }
        await confirmar('No se pudo hacer el commit', e.message, [{ texto: 'Aceptar', valor: 1, principal: true }]); return;
      }
      await refrescarGit(); cargarHistorial();
    }
    gitPanel.replaceChildren(...[
      h('div', { class: 'ed-git-cab' },
        h('button', { type: 'button', class: 'ed-rama grande', title: 'Cambiar de rama', onclick: () => menuRamas() }, ico('rama'), g.rama + (g.remoto ? '' : ' (sin remoto)')),
        h('span', { class: 'ed-git-botones' },
          h('button', { type: 'button', class: 'fm-btn', title: `Bajar cambios${g.atras ? ` (${g.atras} nuevos)` : ''}`, 'aria-label': 'Bajar cambios', disabled: !g.remoto, onclick: () => sincronizar(false) }, ico('subir', 'ed-giro'), g.atras ? h('small', { texto: String(g.atras) }) : null),
          h('button', { type: 'button', class: 'fm-btn', title: `Subir commits${g.adelante ? ` (${g.adelante})` : ''}`, 'aria-label': 'Subir commits', disabled: !g.remoto, onclick: () => sincronizar(true) }, ico('subir'), g.adelante ? h('small', { texto: String(g.adelante) }) : null),
          h('button', { type: 'button', class: 'fm-btn', title: 'Actualizar', 'aria-label': 'Actualizar el estado de git', onclick: () => refrescarGit() }, ico('actualizar')))),
      h('div', { class: 'ed-git-commit-caja' }, mensaje, boton),
      grupo('Preparados', preparados, 'preparado', [h('button', { type: 'button', class: 'ed-git-btn', title: 'Quitar todo de lo preparado', onclick: () => accionGit('/api/git/quitar', {}, rutasAbs(preparados)) }, '−')]),
      grupo('Cambios', sin, 'sin', [
        h('button', { type: 'button', class: 'ed-git-btn peligro', title: 'Descartar todos los cambios', 'aria-label': 'Descartar todos los cambios', onclick: () => descartarTodo(sin) }, '↶'),
        h('button', { type: 'button', class: 'ed-git-btn', title: 'Preparar todo', onclick: () => accionGit('/api/git/preparar', {}, rutasAbs(sin)) }, '+')]),
      grupo('Sin seguimiento', nuevos, 'nuevo', [h('button', { type: 'button', class: 'ed-git-btn', title: 'Preparar todo', onclick: () => accionGit('/api/git/preparar', {}, rutasAbs(nuevos)) }, '+')]),
      !g.cambios.length ? h('p', { class: 'ed-vacio', texto: 'Sin cambios: todo coincide con el último commit.' }) : null,
      h('section', { class: 'ed-git-grupo' }, h('h4', { texto: 'Historial' }), h('div', { class: 'ed-historial', role: 'list' }, ...historialNodos())),
    ].filter(Boolean));
  }
  const historialNodos = () => !E.historial ? [h('p', { class: 'ed-vacio', texto: 'Cargando…' })] : !E.historial.length ? [h('p', { class: 'ed-vacio', texto: 'Todavía no hay commits.' })] :
    E.historial.map(c => h('div', { class: 'ed-commit', role: 'listitem', title: `${c.hash}\n${c.autor}` }, h('span', { class: 'ed-commit-msg', texto: c.mensaje }), h('span', { class: 'ed-commit-meta', texto: `${c.corto} · ${c.autor} · ${hace(Date.now() - c.cuando * 1000)}` })));
  async function cargarHistorial() {
    if (!E.git?.repo) return;
    try { E.historial = (await api('/api/git/historial', { params: { raiz: E.git.raiz } })).commits; } catch { E.historial = []; }
    if (E.lateral === 'git') pintarGit();
  }

  async function pedirIdentidad() {
    const actual = await api('/api/git/identidad').catch(() => ({ nombre: '', correo: '' }));
    const n = h('input', { class: 'aj-campo ed-campo', type: 'text', value: actual.nombre, 'aria-label': 'Tu nombre', placeholder: 'Tu nombre', autocomplete: 'off' });
    const c = h('input', { class: 'aj-campo ed-campo', type: 'email', value: actual.correo, 'aria-label': 'Tu correo', placeholder: 'tu@correo.com', autocomplete: 'off' });
    const r = await modal({ titulo: 'Quién firma los commits', cuerpoNodo: h('div', {}, h('p', { class: 'ed-modal-texto', texto: 'Git guarda tu nombre y correo en cada commit. Se guardan solo en este equipo.' }), n, h('div', { class: 'ed-sep' }), c),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Guardar', valor: 'ok', principal: true }], enfocar: () => n });
    if (r !== 'ok') return false;
    try { await api('/api/git/identidad', { metodo: 'POST', params: { nombre: n.value, correo: c.value } }); return true; }
    catch (e) { await confirmar('No se pudo guardar', e.message, [{ texto: 'Aceptar', valor: 1, principal: true }]); return false; }
  }

  async function sincronizar(subir) {
    decir(subir ? 'Subiendo commits…' : 'Bajando cambios…');
    try { await api(subir ? '/api/git/subir' : '/api/git/bajar', { metodo: 'POST', params: { raiz: E.git.raiz } }); decir(subir ? 'Commits subidos.' : 'Al día.', 'ok'); }
    catch (e) { await confirmar(subir ? 'No se pudo subir' : 'No se pudo bajar', e.message + (e.estado === 502 ? '\n\nSOLH no pide contraseñas por terminal: el repositorio debe poder accederse sin ellas (clave SSH o credenciales ya guardadas).' : ''), [{ texto: 'Aceptar', valor: 1, principal: true }]); }
    await refrescarGit(); cargarHistorial(); await verificarExternos();
  }

  async function menuRamas() {
    if (!E.git?.repo) return;
    cerrarMenu();
    let ramas = [];
    try { ramas = (await api('/api/git/ramas', { params: { raiz: E.git.raiz } })).ramas; } catch (e) { decir(e.message, 'error'); return; }
    const cambiar = async (nombre, crear) => {
      try { await api('/api/git/rama', { metodo: 'POST', params: { raiz: E.git.raiz, nombre, crear: crear ? '1' : '0' } }); decir(`Rama «${nombre}».`, 'ok'); }
      catch (e) { await confirmar('No se pudo cambiar de rama', e.message, [{ texto: 'Aceptar', valor: 1, principal: true }]); }
      await refrescarGit(); await refrescarArbol(); cargarHistorial(); verificarExternos();
    };
    const m = h('div', { class: 'menu ed-menu ed-menu-ramas', role: 'menu' },
      ...ramas.map(r => h('button', { type: 'button', role: 'menuitem', onclick: () => { cerrarMenu(); if (!r.actual) cambiar(r.nombre, false); } }, h('span', { texto: (r.actual ? '✓ ' : '   ') + r.nombre }))),
      h('div', { class: 'ed-menu-sep', role: 'separator' }),
      h('button', { type: 'button', role: 'menuitem', onclick: async () => { cerrarMenu(); const n = await pedirTexto('Nueva rama', 'Nombre de la rama nueva:', '', 'Crear'); if (n) cambiar(n, true); } }, h('span', { texto: 'Nueva rama…' })));
    m.style.left = '8px'; m.style.bottom = '30px';
    raiz.append(m); menus.abierto = m; m.querySelector('button')?.focus();
    m.addEventListener('keydown', e => { const bs = [...m.querySelectorAll('button')], i = bs.indexOf(document.activeElement);
      if (e.key === 'Escape') { e.preventDefault(); cerrarMenu(); }
      else if (e.key === 'ArrowDown') { e.preventDefault(); bs[(i + 1) % bs.length].focus(); } else if (e.key === 'ArrowUp') { e.preventDefault(); bs[(i - 1 + bs.length) % bs.length].focus(); } });
  }


  return { refrescarGit, pintarGit, cargarHistorial, menuRamas, sincronizar, accionGit };
}
