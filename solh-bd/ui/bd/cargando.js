/** Indicador de carga: un cilindro de base de datos que se va llenando, el texto y unas filas fantasma con brillo. Las animaciones están en bd.css. */
export function cargando(h, texto) {
  return h('div', { class: 'bd-cargando', role: 'status' },
    h('div', { class: 'bd-cargando-pila', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')),
    h('p', { texto }),
    h('div', { class: 'bd-cargando-filas', 'aria-hidden': 'true' }, h('i'), h('i'), h('i'), h('i')));
}
