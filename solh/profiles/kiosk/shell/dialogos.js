// Diálogos que viven dentro de la ventana de una aplicación (no tapan el resto del shell). Los usan las apps nuevas.
import { h, ico } from './dom.js';
import { api } from './api.js';

// Conserva el recorrido nativo de Tab y enlaza solo los extremos del diálogo.
document.addEventListener('keydown', e => {
  if (e.key !== 'Tab' || e.defaultPrevented) return;
  const caja = e.target.closest?.('[aria-modal="true"]');
  if (!caja) return;
  const controles = [...caja.querySelectorAll('button, input, select, textarea, a[href], [tabindex], [contenteditable="true"]')]
    .filter(x => x.tabIndex >= 0 && !x.matches(':disabled') && !x.closest('[inert]') && x.getClientRects().length);
  const extremo = e.shiftKey ? controles[0] : controles.at(-1);
  if (e.target !== extremo && controles.includes(e.target)) return;
  e.preventDefault();
  (e.shiftKey ? controles.at(-1) : controles[0])?.focus();
});

export function crearDialogos(raiz, devolverFoco) {
  /** Devuelve el `valor` del botón elegido, o null si se cierra con Esc o con un clic fuera. */
  function modal({ titulo, cuerpoNodo, botones, enfocar, ancho, clase, icono = 'campana', pantalla = false, region }) {
    pantalla ||= Boolean(region);
    return new Promise(resolver => {
      const previo = document.activeElement;
      const cerrar = valor => { velo.remove(); (previo?.isConnected ? previo : devolverFoco?.())?.focus?.(); resolver(valor); };
      const fila = h('div', { class: 'ed-modal-botones' }, botones.map(b => h('button', {
        type: 'button', class: 'aj-boton' + (b.principal ? ' principal' : '') + (b.peligro ? ' peligro' : ''),
        texto: b.descripcion || b.iconoSolo ? null : b.texto,
        title: b.iconoSolo ? b.texto : null, 'aria-label': b.iconoSolo ? b.texto : null, 'data-valor': String(b.valor),
        onclick: () => { if (!b.validar || b.validar()) cerrar(b.valor); },
      }, b.iconoSolo && h('span', { 'aria-hidden': 'true' }, ico(b.iconoSolo)),
      b.descripcion && h('span', { class: 'ed-modal-opcion' },
        b.icono && h('span', { class: 'dialogo-insignia', 'aria-hidden': 'true' }, ico(b.icono)),
        h('span', {},
          h('strong', { texto: b.texto }),
          h('small', { texto: b.descripcion }))))));
      const caja = h('div', { class: clase ? `ed-modal ${clase}` : 'ed-modal', role: 'dialog', 'aria-modal': 'true', 'aria-label': titulo }, h('h3', {}, h('span', { class: 'dialogo-insignia', 'aria-hidden': 'true' }, ico(icono)), titulo), cuerpoNodo, fila);
      if (ancho) caja.style.width = `min(${ancho}px, calc(100% - 32px))`;
      const velo = h(pantalla ? 'dialog' : 'div', {
        class: region ? 'ed-velo ed-velo-pantalla ed-velo-region' : pantalla ? 'ed-velo ed-velo-pantalla' : 'ed-velo',
        oncancel: e => { e.preventDefault(); cerrar(null); },
        onkeydown: e => {
        if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); cerrar(null); }
        else if (e.key === 'Enter' && !(e.target instanceof HTMLTextAreaElement) && !(e.target instanceof HTMLButtonElement) && !(e.target instanceof HTMLSelectElement)) {
          const p = botones.find(b => b.principal); if (p) { e.preventDefault(); if (!p.validar || p.validar()) cerrar(p.valor); }
        }
      }, onpointerdown: e => { if (e.target === velo) cerrar(null); } }, caja);
      if (region) {
        const { x, y, w, h } = region;
        Object.assign(velo.style, { left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${h}px` });
      }
      raiz.append(velo);
      if (pantalla) velo.showModal();
      const destino = enfocar?.(caja);
      if (destino) destino.focus();
      else if (!caja.contains(document.activeElement)) (fila.querySelector('.principal') ?? fila.lastElementChild)?.focus();
    });
  }
  const confirmar = (titulo, mensaje, botones) => modal({ titulo, cuerpoNodo: h('p', { class: 'ed-modal-texto', texto: mensaje }), botones });
  const aviso = (titulo, mensaje) => confirmar(titulo, mensaje, [{ texto: 'Aceptar', valor: 1, principal: true }]);
  async function pedirTexto(titulo, etiqueta, valor = '', ok = 'Aceptar', tipo = 'text') {
    const campo = h('input', { class: 'aj-campo ed-campo', type: tipo, value: valor, 'aria-label': etiqueta, spellcheck: 'false', autocomplete: 'off' });
    const r = await modal({ titulo, cuerpoNodo: h('div', {}, h('label', { class: 'ed-modal-texto', texto: etiqueta }), campo),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: ok, valor: 'ok', principal: true }], enfocar: () => { setTimeout(() => { campo.focus(); campo.select(); }, 0); return campo; } });
    return r === 'ok' ? campo.value : null;
  }
  /** «Nuevo»: elige una plantilla y la ruta, crea el archivo (el servidor nunca pisa uno que ya existe) y devuelve su ruta, o null si se cancela. */
  async function crearDesdePlantilla({ tipo, titulo, extension, dir, nombre }) {
    let plantillas;
    try { plantillas = (await api('/api/oficina/plantillas', { params: { tipo } })).plantillas; }
    catch (e) { await aviso('No se pudieron leer las plantillas', e.message); return null; }
    const lista = h('select', { class: 'aj-campo', 'aria-label': 'Plantilla' }, ...plantillas.map(p => h('option', { value: p.id, texto: `${p.nombre} — ${p.descripcion}` })));
    const campo = h('input', { class: 'aj-campo ed-campo', type: 'text', value: `${dir || ''}/${nombre}.${extension}`, 'aria-label': 'Ruta del archivo nuevo', spellcheck: 'false', autocomplete: 'off' });
    const r = await modal({ titulo, ancho: 560, cuerpoNodo: h('div', {}, h('label', { class: 'ed-modal-texto', texto: 'Plantilla' }), lista,
      h('label', { class: 'ed-modal-texto', texto: `Ruta del archivo nuevo, con extensión .${extension} (no se pisa ninguno)` }), campo),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Crear', valor: 'ok', principal: true }], enfocar: () => lista });
    if (r !== 'ok') return null;
    const destino = campo.value.trim();
    if (!destino) return null;
    try { return (await api('/api/oficina/nuevo', { metodo: 'POST', params: { tipo, plantilla: lista.value, destino } })).ruta; }
    catch (e) { await aviso('No se pudo crear el archivo', e.message); return null; }
  }
  /** «Nuevo»: ubicación y nombre (la extensión se escribe en el nombre) en una sola ventana. */
  async function pedirNuevo({ tipo, dir, ico }) {
    const esArchivo = tipo === 'archivo';
    const cabecera = h('div', { class: 'ed-nuevo-cab' }, h('span', { class: 'ed-nuevo-icono' }, ico(esArchivo ? 'archivo-mas' : 'carpeta-mas')),
      h('div', { class: 'ed-nuevo-cab-texto' }, h('b', { texto: esArchivo ? 'Nuevo archivo' : 'Nueva carpeta' }),
        h('small', { texto: esArchivo ? 'Elige dónde y cómo se llama; la extensión va en el nombre (por ejemplo, app.py).' : 'Elige dónde y cómo se llama.' })));
    const ubicacion = h('div', { class: 'ed-nuevo-seccion' }, h('span', { class: 'ed-nuevo-etiqueta', texto: 'Ubicación' }),
      h('div', { class: 'ed-nuevo-ruta' }, ico('carpeta', 't-carpeta'),
        h('span', { class: 'ed-nuevo-ruta-texto', texto: dir, title: dir })));
    const campo = h('input', { class: 'aj-campo ed-campo', type: 'text', 'aria-label': esArchivo ? 'Nombre del archivo, con extensión' : 'Nombre de la carpeta',
      placeholder: esArchivo ? 'nombre.ext' : 'Nombre', spellcheck: 'false', autocomplete: 'off' });
    const nombreSeccion = h('div', { class: 'ed-nuevo-seccion' },
      h('span', { class: 'ed-nuevo-etiqueta', texto: esArchivo ? 'Nombre (con extensión)' : 'Nombre de la carpeta' }), campo);
    const msj = h('p', { class: 'ed-nuevo-error', role: 'status' });

    campo.addEventListener('input', () => { msj.textContent = ''; });

    function validar() {
      const nombre = campo.value.trim();
      if (!nombre) { msj.textContent = 'Escribe un nombre.'; campo.focus(); return false; }
      if (nombre === '.' || nombre === '..' || nombre.includes('/')) {
        msj.textContent = 'El nombre no puede contener «/» ni ser «.» o «..».';
        campo.focus(); return false;
      }
      return true;
    }

    const r = await modal({
      titulo: esArchivo ? 'Nuevo archivo' : 'Nueva carpeta', ancho: 560,
      cuerpoNodo: h('div', { class: 'ed-nuevo' }, cabecera, ubicacion, nombreSeccion, msj),
      botones: [
        { texto: 'Cambiar carpeta…', valor: 'cambiar' },
        { texto: 'Cancelar', valor: null },
        { texto: 'Crear', valor: 'ok', principal: true, validar },
      ],
      enfocar: () => { setTimeout(() => { campo.focus(); campo.select(); }, 0); return campo; },
    });
    if (r === 'cambiar') return { cambiar: true };
    if (r !== 'ok') return null;
    return { nombre: campo.value.trim(), extension: '' };
  }
  return { modal, confirmar, aviso, pedirTexto, crearDesdePlantilla, pedirNuevo };
}
