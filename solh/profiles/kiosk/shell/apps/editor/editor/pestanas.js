import { conectarOrdenPestanas } from '../../../navegador-orden.js';

/** Renderizado y navegación por teclado de las pestañas del editor. */
export function crearPestanas({ E, tabs, h, ico, categoria, ICONO, activar, cerrarPestana, pintarInicio, abrirVistaWeb, editarDireccionWeb, barraWeb, menuPestana, menuNuevo, guardarSesion = () => {} }) {
  const orden = conectarOrdenPestanas(tabs, {
    pestanas: () => E.pestanas, selector: '.ed-tab', clave: t => t.ruta,
    claseBase: 'ed-orden', tipoMime: 'application/x-solh-editor-tab',
    ignorar: '.ed-tab-x, .ed-tab-enlace, input, textarea, [contenteditable="true"]',
    alTerminar: () => { pintarTabs(); pintarInicio(); guardarSesion(); },
  });
  function pintarTabs() {
    // Preserve the native drag source while titles, dirty indicators or web state update.
    if (orden.enCurso) return;
    const focoWeb = barraWeb.contains(document.activeElement) ? document.activeElement : null;
    tabs.replaceChildren(...E.pestanas.map(t => {
      const esWeb = t.tipo === 'web';
      const editando = esWeb && t === E.activa && t.editandoDireccion;
      const abrir = () => activar(t);
      const editar = esWeb ? h('button', {
        type: 'button', class: 'ed-tab-enlace', title: 'Editar dirección', 'aria-label': 'Editar dirección',
        onclick: e => { e.stopPropagation(); editarDireccionWeb(t); },
      }, ico('enlace')) : null;
      const cat = t.tipo === 'texto' ? categoria({ nombre: t.nombre, tipo: 'archivo' }) : t.tipo === 'imagen' ? 'imagen' : t.tipo === 'audio' ? 'musica' : t.tipo === 'video' ? 'video' : 'archivo';
      const b = h('div', { class: 'ed-tab' + (editando ? ' ed-tab-editando' : '') + (t === E.activa ? ' activa' : '') + (t.eliminado ? ' eliminado' : ''), role: 'tab', draggable: String(!editando), 'data-pestana': t.ruta, 'aria-selected': String(t === E.activa), tabindex: t === E.activa ? '0' : '-1', title: t.tipo === 'web' ? t.url || t.nombre : t.remoto ? `${t.remoto.conexion.perfil.nombre} · ${t.remoto.carpeta} · ${t.nombre}` : t.ruta + (t.eliminado ? ' (eliminado)' : ''), 'data-ruta': t.ruta },
        editar ?? ico(t.remoto ? 'ftp' : ICONO[cat] ?? 'archivo', 't-' + (t.remoto ? 'ftp' : cat)), editando ? barraWeb : h('span', { class: 'ed-tab-nombre', texto: t.nombre }),
        t.sucio ? h('span', { class: 'ed-punto', title: 'Cambios sin guardar', 'aria-label': 'cambios sin guardar' }) : null,
        h('button', { type: 'button', class: 'ed-tab-x', 'aria-label': `Cerrar ${t.nombre}`, tabindex: '-1', onclick: e => { e.stopPropagation(); cerrarPestana(t); } }, ico('cerrar')));
      b.addEventListener('click', e => { if (!barraWeb.contains(e.target)) abrir(); });
      b.addEventListener('contextmenu', e => { if (barraWeb.contains(e.target)) return; e.preventDefault(); menuPestana(t, e.clientX, e.clientY); });
      b.addEventListener('auxclick', e => { if (e.button === 1 && !barraWeb.contains(e.target)) { e.preventDefault(); cerrarPestana(t); } });
      b.addEventListener('keydown', e => {
        if (barraWeb.contains(e.target) || editar?.contains(e.target)) return;
        const i = E.pestanas.indexOf(t);
        if (e.key === 'ArrowRight') { e.preventDefault(); activar(E.pestanas[(i + 1) % E.pestanas.length]); tabs.querySelector('[aria-selected="true"]')?.focus(); }
        else if (e.key === 'ArrowLeft') { e.preventDefault(); activar(E.pestanas[(i - 1 + E.pestanas.length) % E.pestanas.length]); tabs.querySelector('[aria-selected="true"]')?.focus(); }
        else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); abrir(); if (esWeb) tabs.querySelector('[aria-selected="true"]')?.focus(); }
        else if (e.key === 'Delete') { e.preventDefault(); cerrarPestana(t); }
        else if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) { e.preventDefault(); const r = b.getBoundingClientRect(); menuPestana(t, r.left + 20, r.bottom); }
      });
      return b;
    }), h('button', { type: 'button', class: 'ed-tab-mas', title: 'Cargar una URL o crear un archivo de texto', 'aria-label': 'Nueva pestaña', 'aria-haspopup': 'menu', onclick: e => { const r = e.currentTarget.getBoundingClientRect(); menuNuevo(r.left, r.bottom); } }, ico('mas')));
    if (focoWeb?.isConnected) focoWeb.focus({ preventScroll: true });
    tabs.querySelector('.activa')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }
  return { pintarTabs, pintarPestanas: () => { pintarTabs(); pintarInicio(); } };
}
