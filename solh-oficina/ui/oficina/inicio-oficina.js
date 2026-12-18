import { h, ico } from '../../dom.js';

export function inicioOficina(icono, titulo, nuevo, abrir) {
  return h('section', { class: 'of-inicio', 'aria-label': titulo },
    h('div', { class: 'of-inicio-contenido' },
      ico(icono, 'of-inicio-icono'), h('h2', { texto: titulo }),
      h('div', { class: 'of-inicio-acciones' },
        h('button', { type: 'button', class: 'aj-boton principal', onclick: nuevo }, ico('archivo-mas'), 'Nuevo…'),
        h('button', { type: 'button', class: 'aj-boton', onclick: abrir }, ico('carpeta'), 'Abrir…'))));
}
