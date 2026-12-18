// La insignia y la solapa comparten la misma consulta del día local.
import { api } from './api.js';
import { h, ico } from './dom.js';

const inicioDelDia = fecha => new Date(fecha.getFullYear(), fecha.getMonth(), fecha.getDate()).getTime();
const cantidadTexto = total => `${total} ${total === 1 ? 'evento' : 'eventos'} hoy`;

const CLAVE_VISTOS = 'solh-agenda-vistos';

// Events already seen today: opening the agenda clears the badge until a new one appears.
function leerVistos(dia) {
  try {
    const datos = JSON.parse(localStorage.getItem(CLAVE_VISTOS));
    if (datos?.dia === dia && Array.isArray(datos.ids)) return datos;
  } catch { /* unreadable storage counts as nothing seen */ }
  return { dia, ids: [], total: 0 };
}

export function crearAgendaPanel(boton, abrir, alCambiar = () => {}) {
  let dia = null, total = null, eventos = [], error = null, cargando = false, version = 0, marcarAlLlegar = false;
  const cantidad = h('span', { class: 'agenda-cantidad', 'aria-hidden': 'true' });
  cantidad.hidden = true;
  const icono = ico('calendario');
  icono.setAttribute('aria-hidden', 'true');
  boton.replaceChildren(icono, cantidad);
  boton.addEventListener('click', () => { marcarVistos(); abrir(); });

  function pintarInsignia() {
    let nuevos = 0;
    if (total) {
      const vistos = leerVistos(dia);
      // The list is capped by the server, so the total also reveals new events.
      nuevos = Math.max(eventos.filter(evento => !vistos.ids.includes(evento.id)).length, total - vistos.total);
    }
    cantidad.textContent = String(nuevos);
    cantidad.hidden = nuevos === 0;
  }

  function marcarVistos() {
    marcarAlLlegar = total === null;
    if (marcarAlLlegar) return;
    try { localStorage.setItem(CLAVE_VISTOS, JSON.stringify({ dia, ids: eventos.map(evento => evento.id), total })); } catch { /* badge stays */ }
    pintarInsignia();
  }

  function avisar() {
    pintarInsignia();
    const etiqueta = total === null ? (cargando ? 'Consultando la agenda' : 'Agenda no disponible') : `Agenda: ${cantidadTexto(total)}`;
    boton.setAttribute('aria-label', etiqueta);
    boton.title = error ? `${etiqueta}: ${error}` : etiqueta;
    alCambiar();
  }

  async function actualizar() {
    const solicitud = ++version;
    const ahora = new Date();
    const desde = inicioDelDia(ahora);
    const hasta = new Date(ahora.getFullYear(), ahora.getMonth(), ahora.getDate() + 1).getTime();
    if (dia !== desde) { total = null; eventos = []; }
    dia = desde;
    cargando = true; error = null; avisar();
    try {
      const datos = await api('/api/calendario/agenda', { params: { desde, hasta } });
      if (solicitud !== version) return;
      if (desde !== inicioDelDia(new Date())) return actualizar();
      if (!Number.isInteger(datos?.total) || datos.total < 0 || !Array.isArray(datos.eventos)) throw new Error('Respuesta de agenda no válida.');
      total = datos.total; eventos = datos.eventos;
    } catch (e) {
      if (solicitud !== version) return;
      if (desde !== inicioDelDia(new Date())) return actualizar();
      total = null; eventos = []; error = e.message;
    }
    cargando = false;
    if (marcarAlLlegar) marcarVistos();
    avisar();
  }

  function pintar(cuerpo) {
    if (total !== null) marcarVistos();
    const partes = [h('h3', { class: 'agenda-hoy', texto: 'Agenda de hoy' }),
      h('p', { class: 'agenda-resumen', role: 'status', texto: error || (total === null ? 'Consultando eventos…' : cantidadTexto(total)) })];
    if (error) partes.push(h('button', { type: 'button', class: 'det-ajustes', texto: 'Reintentar', onclick: actualizar }));
    else if (total === 0) partes.push(h('p', { texto: 'No tienes eventos para hoy.' }));
    else if (eventos.length) {
      partes.push(h('ul', { class: 'agenda-eventos' }, eventos.map(evento => h('li', {},
        ico(evento.tipo === 'cumpleanos' ? 'ca-cumpleanos' : 'calendario'),
        h('div', {}, h('strong', { texto: evento.titulo }),
          h('span', { texto: evento.todo_dia ? 'Todo el día' : new Date(evento.inicio).toLocaleTimeString('es', { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }) }))))));
      if (total > eventos.length) partes.push(h('p', { class: 'agenda-resumen', texto: `Mostrando ${eventos.length} de ${total} eventos.` }));
    }
    partes.push(h('button', { type: 'button', class: 'det-ajustes agenda-abrir', texto: 'Abrir Agenda', onclick: abrir }));
    cuerpo.replaceChildren(...partes);
  }

  return { actualizar, pintar };
}
