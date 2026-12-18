import { api, ErrorApi } from './api.js';
import { $ } from './dom.js';

const ACCIONES = {
  poweroff: { titulo: 'Apagar el equipo', mensaje: 'Se cerrarán todas las aplicaciones y el equipo se apagará. Guarda antes lo que tengas abierto.', boton: 'Apagar', enCurso: 'Apagando el equipo…' },
  reboot: { titulo: 'Reiniciar el equipo', mensaje: 'Se cerrarán todas las aplicaciones y el equipo se reiniciará. Guarda antes lo que tengas abierto.', boton: 'Reiniciar', enCurso: 'Reiniciando el equipo…' },
};

export function iniciarEnergia() {
  const boton = $('#btn-energia');
  const menu = $('#menu-energia');
  const items = () => [...menu.querySelectorAll('[role="menuitem"]')];
  const abrirMenu = () => {
    menu.hidden = false; boton.setAttribute('aria-expanded', 'true'); items().find(item => !item.disabled)?.focus();
  };
  const cerrarMenu = (devolverFoco = true) => {
    if (menu.hidden) return;
    menu.hidden = true;
    boton.setAttribute('aria-expanded', 'false');
    if (devolverFoco) boton.focus();
  };
  boton.addEventListener('click', () => (menu.hidden ? abrirMenu() : cerrarMenu()));
  menu.addEventListener('keydown', e => {
    const lista = items().filter(item => !item.disabled);
    const i = lista.indexOf(document.activeElement);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      lista[(i + (e.key === 'ArrowDown' ? 1 : -1) + lista.length) % lista.length].focus();
    } else if (e.key === 'Escape') { e.preventDefault(); cerrarMenu(); }
    else if (e.key === 'Tab') cerrarMenu(false);
  });
  document.addEventListener('pointerdown', e => { if (!menu.hidden && !e.target.closest('.energia')) cerrarMenu(false); }, true);

  const velo = $('#velo');
  const titulo = $('#dialogo-titulo');
  const mensaje = $('#dialogo-texto');
  const error = $('#dialogo-error');
  const cancelar = $('#dialogo-cancelar');
  const aceptar = $('#dialogo-aceptar');
  const guardarTodo = $('#dialogo-guardar');
  let pendiente = null;
  let ocupado = false;
  let apagando = false;

  function abrirDialogo(accion) {
    const info = ACCIONES[accion];
    pendiente = accion;
    titulo.textContent = info.titulo;
    // Si el editor tiene archivos con cambios sin guardar, se nombran y se ofrece guardarlos antes de seguir.
    const pendientes = window.solhEditor?.pendientes?.() ?? [];
    mensaje.textContent = info.mensaje + (pendientes.length ? `\n\nHay cambios sin guardar en: ${pendientes.slice(0, 5).join(', ')}${pendientes.length > 5 ? ` y ${pendientes.length - 5} más` : ''}.` : '');
    guardarTodo.hidden = !pendientes.length;
    error.hidden = true;
    aceptar.textContent = info.boton;
    aceptar.classList.remove('solo-cerrar');
    aceptar.hidden = false;
    cancelar.hidden = false;
    velo.hidden = false;
    cancelar.focus(); // el foco inicial va a la opción segura
  }
  function cerrarDialogo() {
    if (apagando) return;
    velo.hidden = true;
    pendiente = null;
    boton.focus();
  }
  menu.addEventListener('click', e => {
    const b = e.target.closest('[data-accion]');
    if (!b) return;
    cerrarMenu(false);
    abrirDialogo(b.dataset.accion);
  });
  cancelar.addEventListener('click', cerrarDialogo);
  guardarTodo.addEventListener('click', async () => {
    guardarTodo.disabled = true;
    const ok = await window.solhEditor.guardarTodo();
    guardarTodo.disabled = false;
    if (!ok) { error.textContent = 'No se pudo guardar todo: no se continúa para no perder cambios.'; error.hidden = false; return; }
    guardarTodo.hidden = true;
    aceptar.click();
  });
  aceptar.addEventListener('click', async () => {
    if (ocupado) return;
    if (pendiente === null) { cerrarDialogo(); return; } // tras un aviso, el botón solo cierra
    ocupado = true;
    const accion = pendiente;
    try {
      const r = await api('/api/sesion/' + accion, { metodo: 'POST' });
      if (r.simulado) {
        pendiente = null;
        mensaje.textContent = 'Modo de prueba: no se ejecutó la acción.';
        aceptar.textContent = 'Cerrar';
        aceptar.classList.add('solo-cerrar');
        cancelar.hidden = true;
        aceptar.focus();
      } else {
        apagando = true;
        titulo.textContent = ACCIONES[accion].enCurso;
        mensaje.textContent = 'Un momento…';
        aceptar.hidden = true;
        cancelar.hidden = true;
      }
    } catch (e) {
      error.textContent = e instanceof ErrorApi && e.estado === 0
        ? e.message + ' Mientras tanto: sudo poweroff o sudo reboot en una terminal (Ctrl+Alt+F2).'
        : e.message;
      error.hidden = false;
      pendiente = null;
      aceptar.textContent = 'Cerrar';
      aceptar.classList.add('solo-cerrar');
      cancelar.hidden = true;
      aceptar.focus();
    } finally {
      ocupado = false;
    }
  });
  velo.addEventListener('keydown', e => {
    if (e.key === 'Escape') { e.preventDefault(); cerrarDialogo(); }
    if (e.key === 'Tab') { // el foco no sale del diálogo
      const visibles = [cancelar, guardarTodo, aceptar].filter(b => !b.hidden);
      if (!visibles.length) { e.preventDefault(); return; }
      const i = visibles.indexOf(document.activeElement);
      e.preventDefault();
      visibles[(i + (e.shiftKey ? -1 : 1) + visibles.length) % visibles.length].focus();
    }
  });
  velo.addEventListener('pointerdown', e => { if (e.target === velo) cerrarDialogo(); });
}
