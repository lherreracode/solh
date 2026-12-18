// Iconos sueltos en el escritorio (fondo del shell). Un solo clic (o Intro) abre la aplicación. Hoy solo se usa en el USB en vivo, para «Instalar SOLH».
import { h, ico } from './dom.js';

/** `lista`: [{ id, nombre, icono, estilo? }]. `abrir(id)` se llama con el doble clic. Devuelve el elemento ya puesto en el escritorio, o null si no hay nada que mostrar. */
export function montarIconos(lista, abrir) {
  if (!lista.length) return null;
  const contenedor = h('div', { class: 'iconos', role: 'group', 'aria-label': 'Iconos del escritorio' });
  let elegido = null;
  for (const it of lista) {
    const b = h('button', { type: 'button', class: 'icono-esc', title: it.nombre, 'aria-label': `${it.nombre}. Clic o Intro para abrir.`, style: it.estilo ?? '',
      onclick: () => { elegido?.classList.remove('elegido'); elegido = b; b.classList.add('elegido'); abrir(it.id); },
      onkeydown: e => { if (e.key === 'Enter') { e.preventDefault(); abrir(it.id); } } },
      h('span', { class: 'icono-img' }, ico(it.icono)), h('span', { class: 'icono-nombre', texto: it.nombre }));
    contenedor.append(b);
  }
  const escritorio = document.querySelector('.escritorio');
  escritorio?.insertBefore(contenedor, document.getElementById('apps'));
  return contenedor;
}
