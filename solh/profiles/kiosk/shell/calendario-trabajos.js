// Tablero local: las tarjetas solo cambian de columna después de guardarse en solhd.
import { api } from './api.js';
import { h, ico } from './dom.js';
import { crearDialogos } from './dialogos.js';

const COLUMNAS = [['por-hacer', 'Por hacer'], ['haciendo', 'Haciendo'], ['en-pruebas', 'En pruebas'], ['terminadas', 'Terminadas']];
const TIPO_ARRASTRE = 'application/x-solh-trabajo';

export function crearTrabajos(contenedor) {
  let tareas = [], ocupado = false, version = 0;
  const admiteArrastre = e => !ocupado && Array.from(e.dataTransfer?.types ?? []).includes(TIPO_ARRASTRE);
  const { modal } = crearDialogos(contenedor, () => nueva);
  const nueva = h('button', { type: 'button', class: 'ca-btn principal tr-nueva', onclick: crear }, ico('mas'), 'Nueva tarea');
  const mensaje = h('p', { class: 'tr-mensaje', role: 'status', 'aria-live': 'polite' });
  const tablero = h('div', { class: 'tr-tablero', 'aria-label': 'Tablero de trabajos' });
  contenedor.append(h('div', { class: 'ca-barra' }, h('h2', { class: 'ca-titulo', texto: 'Trabajos' }),
    h('span', { class: 'ca-empuje' }), nueva), mensaje, tablero);

  function pintar() {
    nueva.disabled = ocupado;
    tablero.setAttribute('aria-busy', String(ocupado));
    tablero.replaceChildren(...COLUMNAS.map(([estado, nombre]) => {
      const lista = tareas.filter(t => t.estado === estado);
      return h('section', {
        class: 'tr-columna', 'aria-label': nombre,
        ondragover: e => {
          if (!admiteArrastre(e)) return;
          e.preventDefault(); e.dataTransfer.dropEffect = 'move';
          e.currentTarget.classList.add('tr-destino');
        },
        ondragleave: e => {
          if (!e.currentTarget.contains(e.relatedTarget)) e.currentTarget.classList.remove('tr-destino');
        },
        ondrop: e => {
          e.preventDefault(); e.currentTarget?.classList.remove('tr-destino');
          return mover(e.dataTransfer.getData(TIPO_ARRASTRE), estado);
        },
      }, h('h3', { class: 'tr-columna-titulo', texto: `${nombre} · ${lista.length}` }),
        h('div', { class: 'tr-tarjetas' }, lista.length ? lista.map(tarjeta) : h('p', { class: 'tr-vacia', texto: 'Sin tareas' })));
    }));
  }

  function tarjeta(tarea) {
    const selector = h('select', {
      class: 'ca-entrada tr-estado', disabled: ocupado, 'aria-label': `Mover «${tarea.titulo}» a`,
      onchange: () => mover(tarea.id, selector.value),
    }, COLUMNAS.map(([valor, nombre]) => h('option', { value: valor, selected: valor === tarea.estado }, nombre)));
    return h('article', {
      class: 'tr-tarjeta', draggable: String(!ocupado), 'aria-label': tarea.titulo,
      ondragstart: e => {
        if (ocupado || ['SELECT', 'OPTION'].includes(e.target?.tagName)) { e.preventDefault(); return; }
        e.dataTransfer.setData(TIPO_ARRASTRE, tarea.id);
        e.dataTransfer.effectAllowed = 'move';
        e.currentTarget?.classList.add('tr-arrastrando');
      },
      ondragend: e => {
        e.currentTarget.classList.remove('tr-arrastrando');
        tablero.querySelectorAll?.('.tr-destino').forEach(n => n.classList.remove('tr-destino'));
      },
    }, h('h4', { texto: tarea.titulo }),
      tarea.evento_id ? h('small', { class: 'tr-vinculo', texto: 'Vinculada a Agenda' }) : null,
      tarea.descripcion ? h('p', { class: 'tr-descripcion', texto: tarea.descripcion }) : null, selector);
  }

  async function operar(accion) {
    if (ocupado) return;
    ocupado = true;
    version++;
    mensaje.textContent = 'Guardando…';
    pintar();
    try { await accion(); mensaje.textContent = ''; }
    catch (e) { mensaje.textContent = e.message; }
    finally { ocupado = false; pintar(); }
  }

  function mover(id, estado) {
    const tarea = tareas.find(t => t.id === id);
    if (!tarea || tarea.estado === estado || !COLUMNAS.some(([valor]) => valor === estado)) return;
    return operar(async () => {
      const guardada = await api('/api/calendario/trabajo/mover', { metodo: 'POST', json: { id, estado } });
      tareas = tareas.map(t => t.id === id ? guardada : t);
    });
  }

  async function crear() {
    if (ocupado) return;
    const titulo = h('input', { class: 'ca-entrada', maxlength: '200', autocomplete: 'off' });
    const descripcion = h('textarea', { class: 'ca-entrada', rows: '4', maxlength: '4000' });
    const elegido = await modal({ titulo: 'Nueva tarea', ancho: 480,
      cuerpoNodo: h('div', { class: 'ca-formulario' },
        h('label', { class: 'ca-campo' }, 'Título', titulo),
        h('label', { class: 'ca-campo' }, 'Descripción', descripcion)),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Crear', valor: 'ok', principal: true,
        validar: () => { if (titulo.value.trim()) return true; titulo.focus(); return false; } }], enfocar: () => titulo,
    });
    if (elegido !== 'ok') return;
    return operar(async () => {
      const guardada = await api('/api/calendario/trabajo', { metodo: 'POST', json: { titulo: titulo.value, descripcion: descripcion.value } });
      tareas.push(guardada);
    });
  }

  // Recarga al traer la ventana al frente, durante el pointerdown: no deshabilita ni repinta sin cambios, para no perder ese clic.
  async function recargar() {
    if (ocupado) return;
    const vista = version;
    try {
      const datos = await api('/api/calendario/trabajos');
      if (vista !== version) return;
      const cambio = JSON.stringify(datos.trabajos) !== JSON.stringify(tareas);
      tareas = datos.trabajos;
      mensaje.textContent = '';
      if (cambio) pintar();
    } catch (e) { mensaje.textContent = e.message; }
  }

  pintar();
  return { mostrar: recargar };
}
