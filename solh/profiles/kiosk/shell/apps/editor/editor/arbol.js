import { bytes } from '../../../dom.js';
/** Explorador de proyecto: árbol, acciones de archivo, menú contextual y teclado. */
export function crearExplorador({ E, api, h, ico, categoria, ICONO, unir, collator, arbol, raiz, decir, guardarSesion, abrirCarpetaDialogo, abrirArchivo, pintarTabs, pintarEstado, cerrarPestana, confirmar, pedirTexto, crearNuevo, base, dirDe, letraCambio, claseCambio, tituloCambio, menus, cerrarMenu }) {
  async function cargarCarpeta(ruta, forzar = false) {
    if (!forzar && E.arbol.get(ruta)?.hijos) return;
    const d = await api('/api/archivos/lista', { params: { ruta } });
    const hijos = d.entradas.filter(e => e.nombre !== '.git').sort((a, b) => (a.tipo === 'carpeta') !== (b.tipo === 'carpeta') ? (a.tipo === 'carpeta' ? -1 : 1) : collator.compare(a.nombre, b.nombre));
    E.arbol.set(ruta, { hijos });
  }

  function pintarArbol() {
    if (!E.proyecto) {
      arbol.replaceChildren(h('div', { class: 'ed-vacio' }, h('p', { texto: 'No hay una carpeta abierta.' }),
        h('button', { type: 'button', class: 'aj-boton principal', texto: 'Abrir carpeta…', onclick: () => abrirCarpetaDialogo() })));
      return;
    }
    const filas = [];
    const agregar = (dir, nivel) => {
      for (const e of E.arbol.get(dir)?.hijos ?? []) {
        const r = unir(dir, e.nombre), esDir = e.tipo === 'carpeta', abierta = esDir && E.abiertas.has(r);
        const cat = categoria(e);
        const g = E.gitMapa.get(r) ?? (esDir ? [...E.gitMapa].find(([k]) => k.startsWith(r + '/'))?.[1] : null);
        const marca = g ? letraCambio(g) : '';
        const fila = h('div', { class: 'ed-nodo' + (E.activa?.ruta === r ? ' activa' : '') + (e.oculto ? ' oculto' : '') + (marca ? ' git-' + claseCambio(marca) : ''), role: 'treeitem', 'data-ruta': r, 'data-tipo': e.tipo,
          'data-subible': String((e.tipo === 'archivo' || esDir) && !e.enlace),
          'aria-level': String(nivel + 1), 'aria-expanded': esDir ? String(abierta) : null, tabindex: '-1', title: r },
          esDir ? ico('chevron', 'ed-chev' + (abierta ? ' abierto' : '')) : h('span', { class: 'ed-chev-hueco' }),
          ico(ICONO[cat] ?? 'archivo', 't-' + cat), h('span', { class: 'ed-nodo-nombre', texto: e.nombre }),
          !esDir && e.tipo === 'archivo' ? h('span', { class: 'ed-nodo-tam', texto: bytes(e.tamano) }) : null,
          marca ? h('span', { class: 'ed-git-marca', title: tituloCambio(marca), texto: esDir ? '•' : marca }) : null);
        fila.style.paddingLeft = (8 + nivel * 14) + 'px';
        filas.push(fila);
        if (abierta) agregar(r, nivel + 1);
      }
    };
    agregar(E.proyecto, 0);
    if (!filas.length) filas.push(h('p', { class: 'ed-vacio', texto: 'La carpeta está vacía.' }));
    arbol.replaceChildren(...filas);
    const primero = arbol.querySelector('.ed-nodo.activa') ?? arbol.querySelector('.ed-nodo');
    if (primero) primero.tabIndex = 0;
  }

  async function alternarCarpeta(ruta) {
    if (E.abiertas.has(ruta)) E.abiertas.delete(ruta);
    else { E.abiertas.add(ruta); try { await cargarCarpeta(ruta); } catch (e) { E.abiertas.delete(ruta); decir(e.message, 'error'); } }
    pintarArbol(); guardarSesion();
  }

  arbol.addEventListener('click', e => {
    const n = e.target.closest('.ed-nodo'); if (!n) return;
    n.focus();
    if (n.dataset.tipo === 'carpeta') alternarCarpeta(n.dataset.ruta); else abrirArchivo(n.dataset.ruta);
  });
  arbol.addEventListener('contextmenu', e => { e.preventDefault(); menuContextual(e.target.closest('.ed-nodo'), e.clientX, e.clientY); });
  arbol.addEventListener('keydown', e => {
    const nodos = [...arbol.querySelectorAll('.ed-nodo')];
    const n = e.target.closest('.ed-nodo'); const i = nodos.indexOf(n);
    const ir = j => { const x = nodos[Math.max(0, Math.min(nodos.length - 1, j))]; if (x) { nodos.forEach(y => { y.tabIndex = -1; }); x.tabIndex = 0; x.focus(); } };
    if (e.key === 'ArrowDown') { e.preventDefault(); ir(i + 1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); ir(i - 1); }
    else if (e.key === 'Home') { e.preventDefault(); ir(0); }
    else if (e.key === 'End') { e.preventDefault(); ir(nodos.length - 1); }
    else if (!n) return;
    else if (e.key === 'ArrowRight' && n.dataset.tipo === 'carpeta') { e.preventDefault(); if (!E.abiertas.has(n.dataset.ruta)) alternarCarpeta(n.dataset.ruta).then(() => reenfocar(n.dataset.ruta)); else ir(i + 1); }
    else if (e.key === 'ArrowLeft') { e.preventDefault(); if (n.dataset.tipo === 'carpeta' && E.abiertas.has(n.dataset.ruta)) alternarCarpeta(n.dataset.ruta).then(() => reenfocar(n.dataset.ruta)); else { const p = nodos.slice(0, i).reverse().find(x => Number(x.getAttribute('aria-level')) < Number(n.getAttribute('aria-level'))); if (p) ir(nodos.indexOf(p)); } }
    else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); n.click(); }
    else if (e.key === 'F2') { e.preventDefault(); renombrar(n.dataset.ruta); }
    else if (e.key === 'Delete') { e.preventDefault(); papelera(n.dataset.ruta); }
    else if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) { e.preventDefault(); const r = n.getBoundingClientRect(); menuContextual(n, r.left + 30, r.bottom); }
  });
  const reenfocar = ruta => { const x = [...arbol.querySelectorAll('.ed-nodo')].find(y => y.dataset.ruta === ruta); if (x) { x.tabIndex = 0; x.focus(); } };

  function menuContextual(nodo, x, y) {
    cerrarMenu();
    const ruta = nodo?.dataset.ruta, esDir = nodo?.dataset.tipo === 'carpeta';
    const destino = !nodo ? E.proyecto : esDir ? ruta : dirDe(ruta);
    const items = [];
    if (E.proyecto) {
      items.push(['Nuevo archivo…', () => crearNuevo('archivo', destino)], ['Nueva carpeta…', () => crearNuevo('carpeta', destino)]);
      if (nodo) items.push(null, ['Renombrar', () => renombrar(ruta), 'F2'], ['Enviar a la papelera', () => papelera(ruta), 'Supr'], null, ['Copiar ruta', () => navigator.clipboard?.writeText(ruta).then(() => decir('Ruta copiada.'), () => decir('No se pudo copiar.', 'error'))]);
      // En una carpeta, la abre en Archivos; en un archivo, abre la carpeta que lo contiene. Sin nodo, la carpeta del proyecto.
      items.push(null, [esDir || !nodo ? 'Abrir en Archivos' : 'Mostrar en Archivos', () => document.dispatchEvent(new CustomEvent('solh:ubicar-archivos', { detail: destino }))]);
      items.push(['Actualizar', () => refrescarArbol()]);
    }
    if (!items.length) return;
    const m = h('div', { class: 'menu ed-menu', role: 'menu' }, items.map(it => it === null ? h('div', { class: 'ed-menu-sep', role: 'separator' }) :
      h('button', { type: 'button', role: 'menuitem', onclick: () => { cerrarMenu(); it[1](); } }, h('span', { texto: it[0] }), it[2] ? h('kbd', { texto: it[2] }) : null)));
    const r = raiz.getBoundingClientRect();
    m.style.left = Math.min(x - r.left, r.width - 210) + 'px'; m.style.top = Math.min(y - r.top, r.height - 40 - items.length * 28) + 'px';
    raiz.append(m); menus.abierto = m; m.querySelector('button')?.focus();
    m.addEventListener('keydown', e => { const bs = [...m.querySelectorAll('button')], i = bs.indexOf(document.activeElement);
      if (e.key === 'Escape') { e.preventDefault(); cerrarMenu(); (nodo ?? arbol).focus?.(); }
      else if (e.key === 'ArrowDown') { e.preventDefault(); bs[(i + 1) % bs.length].focus(); } else if (e.key === 'ArrowUp') { e.preventDefault(); bs[(i - 1 + bs.length) % bs.length].focus(); } });
  }
  document.addEventListener('pointerdown', e => { if (menus.abierto && !menus.abierto.contains(e.target)) cerrarMenu(); }, true);

  async function refrescarArbol() {
    if (!E.proyecto) return;
    for (const r of [E.proyecto, ...E.abiertas]) { try { await cargarCarpeta(r, true); } catch { E.abiertas.delete(r); } }
    E.indice = null; pintarArbol();
  }

  /** Crea el elemento con el nombre ya decidido; la ruta y el nombre se piden en `crearNuevo`. */
  async function nuevo(dir, nombre, tipo) {
    try {
      const r = await api('/api/editor/crear', { metodo: 'POST', params: { ruta: unir(dir, nombre), tipo } });
      E.abiertas.add(dir); await cargarCarpeta(dir, true); E.indice = null; pintarArbol();
      if (tipo === 'archivo') await abrirArchivo(r.ruta);
      decir(tipo === 'archivo' ? 'Archivo creado.' : 'Carpeta creada.', 'ok');
      return r.ruta;
    } catch (e) { decir(e.message, 'error'); await confirmar('No se pudo crear', e.message, [{ texto: 'Aceptar', valor: 1, principal: true }]); }
  }
  async function renombrar(ruta) {
    const nuevoNombre = await pedirTexto('Renombrar', `Nuevo nombre para «${base(ruta)}»:`, base(ruta), 'Renombrar');
    if (!nuevoNombre || nuevoNombre === base(ruta)) return;
    try {
      const r = await api('/api/editor/renombrar', { metodo: 'POST', params: { ruta, nuevo: nuevoNombre } });
      for (const t of E.pestanas) {
        if (t.ruta === ruta || t.ruta.startsWith(ruta + '/')) { t.ruta = r.ruta + t.ruta.slice(ruta.length); t.nombre = base(t.ruta); }
      }
      const abiertasNuevas = new Set([...E.abiertas].map(a => (a === ruta || a.startsWith(ruta + '/')) ? r.ruta + a.slice(ruta.length) : a));
      E.abiertas = abiertasNuevas; E.arbol.delete(ruta);
      await cargarCarpeta(dirDe(ruta), true); E.indice = null; pintarArbol(); pintarTabs(); pintarEstado(); guardarSesion();
      decir('Renombrado.', 'ok');
    } catch (e) { await confirmar('No se pudo renombrar', e.message, [{ texto: 'Aceptar', valor: 1, principal: true }]); }
  }
  async function papelera(ruta) {
    const r = await confirmar('Enviar a la papelera', `«${base(ruta)}» irá a la papelera. Podrás restaurarlo desde el gestor de archivos.`, [{ texto: 'Cancelar', valor: null }, { texto: 'Enviar a la papelera', valor: 'ok', peligro: true, principal: true }]);
    if (r !== 'ok') return;
    try {
      await api('/api/editor/papelera', { metodo: 'POST', params: { ruta } });
      for (const t of [...E.pestanas]) if (t.ruta === ruta || t.ruta.startsWith(ruta + '/')) { if (t.sucio) { t.eliminado = true; } else await cerrarPestana(t, true); }
      E.abiertas.delete(ruta); E.arbol.delete(ruta);
      await cargarCarpeta(dirDe(ruta), true); E.indice = null; pintarArbol(); pintarTabs(); guardarSesion();
      decir('Enviado a la papelera.', 'ok');
    } catch (e) { await confirmar('No se pudo enviar a la papelera', e.message, [{ texto: 'Aceptar', valor: 1, principal: true }]); }
  }


  return { cargarCarpeta, pintarArbol, alternarCarpeta, refrescarArbol, nuevo, renombrar, papelera, reenfocar, menuContextual };
}
