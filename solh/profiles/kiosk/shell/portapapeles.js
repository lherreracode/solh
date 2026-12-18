// Portapapeles: historial opcional (apagado por omisión) del texto copiado. Vive solo en memoria de solhd; apagarlo lo borra.
// Elegir un elemento lo vuelve a poner en el portapapeles del sistema para pegarlo con Ctrl+V en cualquier aplicación.
// El contenido se muestra siempre como texto, nunca como HTML.
import { api } from './api.js';
import { $, h, ico, hace } from './dom.js';

export function iniciarPortapapeles() {
  const S = { abierto: false, datos: null, error: '', mensaje: '', temporizador: null };

  const interruptor = h('input', { type: 'checkbox', role: 'switch', 'aria-label': 'Guardar el historial del portapapeles', onchange: e => fijar(e.target.checked) });
  const botonLimpiar = h('button', { type: 'button', class: 'notif-btn', onclick: () => limpiar() }, h('span', { texto: 'Limpiar' }));
  const aviso = h('p', { class: 'porta-aviso', role: 'status' });
  const cuerpo = h('div', { class: 'notif-lista' });
  const centro = h('div', { id: 'centro-porta', class: 'centro-notif porta', role: 'dialog', 'aria-label': 'Portapapeles', hidden: true },
    h('header', { class: 'notif-cab' }, h('strong', { texto: 'Portapapeles' }), h('div', { class: 'notif-acciones' }, botonLimpiar)),
    h('label', { class: 'porta-opcion' }, interruptor, h('span', {}, h('b', { texto: 'Guardar historial' }), h('small', { texto: 'Solo texto, solo en memoria. Al apagarlo se borra.' }))),
    aviso, cuerpo);
  const boton = h('button', { id: 'btn-porta', class: 'chip icono', type: 'button', 'aria-haspopup': 'dialog', 'aria-expanded': 'false', 'aria-controls': 'centro-porta', title: 'Portapapeles (Super+V)', 'aria-label': 'Portapapeles' }, ico('portapapeles'));
  $('#btn-notif').closest('.notif').after(h('div', { class: 'notif' }, boton, centro));

  const decir = (texto, error = false) => { S.mensaje = texto; aviso.textContent = texto; aviso.classList.toggle('error', error); aviso.hidden = !texto; };

  function pintar() {
    const d = S.datos;
    interruptor.checked = !!d?.activo;
    interruptor.disabled = !d || !d.disponible;
    botonLimpiar.disabled = !d?.items?.length;
    if (!d) { cuerpo.replaceChildren(h('p', { class: 'notif-vacia', texto: S.error || 'Cargando…' })); return; }
    if (!d.disponible) { cuerpo.replaceChildren(h('p', { class: 'notif-vacia', texto: d.motivo })); return; }
    if (!d.activo) { cuerpo.replaceChildren(h('p', { class: 'notif-vacia', texto: 'El historial está apagado. Copiar y pegar entre aplicaciones funciona igual; actívalo para volver a pegar lo que copiaste antes.' })); return; }
    if (!d.items.length) { cuerpo.replaceChildren(h('p', { class: 'notif-vacia', texto: 'Todavía no copiaste texto.' })); return; }
    cuerpo.replaceChildren(...d.items.map(i => h('article', { class: 'notif-item porta-item' },
      h('button', { type: 'button', class: 'porta-texto', title: 'Copiar de nuevo', onclick: () => copiar(i.id) },
        h('span', { class: 'notif-cuerpo porta-vista', texto: i.vista || '(solo espacios)' }),
        h('span', { class: 'notif-meta' }, h('span', { texto: `${i.largo.toLocaleString('es')} caracteres` }), h('time', { texto: hace(Date.now() - i.t) }))),
      h('button', { type: 'button', class: 'notif-x', title: 'Quitar del historial', 'aria-label': 'Quitar del historial', onclick: () => borrar(i.id) }, ico('cerrar')))));
  }

  let generacion = 0;
  async function cargar() {
    const g = ++generacion;
    try {
      const datos = await api('/api/portapapeles');
      if (!S.abierto || g !== generacion) return;
      S.datos = datos; S.error = '';
    } catch (e) {
      if (!S.abierto || g !== generacion) return;
      S.datos = null; S.error = e.message;
    }
    pintar();
  }
  async function accion(ruta, params) {
    try { await api('/api/portapapeles/' + ruta, { metodo: 'POST', params }); return true; }
    catch (e) { decir(e.message, true); return false; }
  }
  const fijar = async activo => { decir(''); await accion('historial', { valor: activo ? '1' : '0' }); await cargar(); };
  const borrar = async id => { await accion('borrar', { id }); await cargar(); };
  const limpiar = async () => { await accion('limpiar'); await cargar(); decir('Historial borrado. Lo copiado ahora sigue disponible hasta que copies otra cosa.'); };
  async function copiar(id) {
    if (await accion('copiar', { id })) { decir('Copiado: ya puedes pegar con Ctrl+V.'); await cargar(); }
  }

  function abrir() {
    S.abierto = true; decir('');
    centro.hidden = false; boton.setAttribute('aria-expanded', 'true');
    cargar();
    S.temporizador = setInterval(cargar, 2000); // se ve lo que acabas de copiar sin cerrar y abrir
  }
  function cerrar(devolverFoco = true) {
    if (!S.abierto) return;
    S.abierto = false; ++generacion; clearInterval(S.temporizador);
    centro.hidden = true; boton.setAttribute('aria-expanded', 'false');
    if (devolverFoco) boton.focus();
  }
  boton.addEventListener('click', () => (S.abierto ? cerrar() : abrir()));
  centro.addEventListener('keydown', e => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); cerrar(); } });
  document.addEventListener('pointerdown', e => { if (S.abierto && !e.target.closest('.porta')?.parentElement && !e.target.closest('#btn-porta')) cerrar(false); }, true);
  // Super+V abre el historial (con el foco dentro del shell).
  document.addEventListener('keydown', e => {
    if (e.metaKey && !e.ctrlKey && !e.altKey && e.key.toLowerCase() === 'v') { e.preventDefault(); S.abierto ? cerrar() : abrir(); }
  });
  pintar();
}
