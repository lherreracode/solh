/** Paleta de comandos (Ctrl+Mayús+P): todas las acciones del Editor, buscables, con su atajo al lado. */
import { puntajeArchivo } from './busqueda.js';

/** Ordena los comandos por parecido con la consulta (sin consulta, en su orden). `comandos`: [{ nombre, atajo?, accion }] */
export function filtrarComandos(comandos, consulta) {
  const q = consulta.trim();
  if (!q) return comandos;
  // Primero lo que contiene el texto tal cual o todas sus palabras; después las coincidencias difusas.
  const ql = q.toLowerCase(), palabras = ql.split(/\s+/).filter(Boolean);
  const puntaje = c => {
    const n = c.nombre.toLowerCase();
    if (n.includes(ql)) return 1000 - n.indexOf(ql);
    if (palabras.every(p => n.includes(p))) return 500;
    return puntajeArchivo(q, c.nombre, x => x);
  };
  return comandos.map(c => [c, puntaje(c)]).filter(x => x[1] >= 0).sort((a, b) => b[1] - a[1]).map(x => x[0]);
}

export function abrirPaleta({ h, modal, raiz, comandos }) {
  const campo = h('input', { class: 'aj-campo ed-campo', type: 'text', placeholder: 'Escribe una acción…', 'aria-label': 'Paleta de comandos', spellcheck: 'false', autocomplete: 'off' });
  const lista = h('div', { class: 'ed-rapido-lista', role: 'listbox' });
  let sel = 0, items = [];
  const cerrar = () => raiz.querySelectorAll('.ed-velo').forEach(x => x.remove());
  const ejecutar = c => { cerrar(); setTimeout(() => c.accion(), 0); };
  const pintar = () => {
    items = filtrarComandos(comandos, campo.value);
    sel = Math.min(sel, Math.max(0, items.length - 1));
    lista.replaceChildren(...(items.length ? items.map((c, i) => h('div', { class: 'ed-rapido-item ed-comando' + (i === sel ? ' sel' : ''), role: 'option', 'aria-selected': String(i === sel), onclick: () => ejecutar(c) },
      h('span', { texto: c.nombre }), c.atajo ? h('kbd', { texto: c.atajo }) : null)) : [h('p', { class: 'ed-vacio', texto: 'Ninguna acción coincide.' })]));
    lista.querySelector('.sel')?.scrollIntoView({ block: 'nearest' });
  };
  campo.addEventListener('input', () => { sel = 0; pintar(); });
  campo.addEventListener('keydown', e => {
    if (e.key === 'ArrowDown') { e.preventDefault(); sel = Math.min(items.length - 1, sel + 1); pintar(); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); sel = Math.max(0, sel - 1); pintar(); }
    else if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); if (items[sel]) ejecutar(items[sel]); }
  });
  pintar();
  return modal({ titulo: 'Comandos', cuerpoNodo: h('div', {}, campo, lista), botones: [{ texto: 'Cerrar', valor: null }], enfocar: () => campo });
}
