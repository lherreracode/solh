import { api } from './api.js';
import { $, h, ico } from './dom.js';

export function iniciarCapturas() {
  const boton = $('#btn-capturas');
  const menu = $('#menu-capturas');
  const aviso = $('#aviso-capturas');
  let enCurso = false;
  let temporizador;

  function cerrar() {
    menu.hidden = true;
    boton.setAttribute('aria-expanded', 'false');
  }

  boton.addEventListener('click', () => {
    if (!menu.hidden) { cerrar(); return; }
    menu.querySelector('[data-modo="ventana"]').disabled = !document.querySelector('.app.activa');
    menu.hidden = false;
    boton.setAttribute('aria-expanded', 'true');
    menu.querySelector('button').focus();
  });

  document.addEventListener('pointerdown', e => {
    if (!e.target.closest('.capturas')) cerrar();
  }, true);

  menu.addEventListener('keydown', e => {
    if (e.key === 'Escape') {
      e.preventDefault(); cerrar(); boton.focus();
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const opciones = [...menu.querySelectorAll('button:not(:disabled)')];
      const i = opciones.indexOf(document.activeElement);
      opciones[(i + (e.key === 'ArrowDown' ? 1 : -1) + opciones.length) % opciones.length]?.focus();
    }
  });

  menu.addEventListener('click', async e => {
    const opcion = e.target.closest('[data-modo]');
    if (!opcion || enCurso) return;
    const modo = opcion.dataset.modo;
    const ventana = document.querySelector('.app.activa.ventana-en-foco') || document.querySelector('.app.activa');
    cerrar();
    if (modo === 'ventana' && !ventana) return;
    aviso.hidden = true;
    enCurso = true;
    boton.disabled = true;
    try {
      // Dejar que el menú termine de cerrarse y se repinte la página antes de capturar.
      await new Promise(r => setTimeout(r, 200));
      const r = modo === 'ventana' ? ventana.getBoundingClientRect() : null;
      const px = n => Math.round(n * window.devicePixelRatio);
      const datos = r ? { x: px(r.x), y: px(r.y), ancho: px(r.width), alto: px(r.height) } : {};
      const resultado = await api('/api/capturas', { metodo: 'POST', params: { modo }, texto: JSON.stringify(datos) });
      if (resultado.cancelada) return;
      const abrir = () => {
        aviso.hidden = true;
        document.dispatchEvent(new CustomEvent('solh:ubicar-archivos', { detail: resultado.ruta }));
      };
      aviso.replaceChildren(ico('captura'), h('span', { texto: resultado.simulado ? 'Captura simulada.' : 'Captura guardada.' }),
        resultado.ruta ? h('button', { type: 'button', class: 'boton-chico', texto: 'Mostrar en Archivos', onclick: abrir }) : null);
      aviso.hidden = false;
    } catch (error) {
      aviso.replaceChildren(h('span', { texto: error.message }));
      aviso.hidden = false;
    } finally {
      boton.disabled = false;
      enCurso = false;
      clearTimeout(temporizador);
      temporizador = setTimeout(() => { aviso.hidden = true; }, 7000);
    }
  });
}
