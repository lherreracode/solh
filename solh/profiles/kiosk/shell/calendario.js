// Calendario local de SOLH. Sin red: solo habla con `/api/calendario` en solhd. La vista mensual pide
// únicamente el rango visible, así que abrir el mosaico no carga el histórico completo de eventos.
import { api } from './api.js';
import { h, ico } from './dom.js';

import { crearDialogos } from './dialogos.js';
import * as clima from './clima.js';
import { crearTrabajos } from './calendario-trabajos.js';

const DIAS = ['L', 'M', 'X', 'J', 'V', 'S', 'D'];
const MESES = ['enero', 'febrero', 'marzo', 'abril', 'mayo', 'junio', 'julio', 'agosto', 'septiembre', 'octubre', 'noviembre', 'diciembre'];
const dos = n => String(n).padStart(2, '0');
const fechaTexto = d => `${d.getFullYear()}-${dos(d.getMonth() + 1)}-${dos(d.getDate())}`;
const clave = ms => { const d = new Date(ms); return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`; };
let siguienteCalendario = 0;

export async function montar(contenedor) {
  const hoy = new Date();
  const C = { anio: hoy.getFullYear(), mes: hoy.getMonth(), eventos: [], cargando: false };
  const raiz = h('div', { class: 'ca' });
  contenedor.replaceChildren(raiz);
  const { modal, confirmar, aviso } = crearDialogos(raiz, () => raiz.querySelector('.ca-nuevo') || raiz);
  const estado = h('p', { class: 'ca-estado', role: 'status' });

  const titulo = h('h2', { class: 'ca-titulo' });
  const anterior = h('button', { type: 'button', class: 'ca-btn icono', 'aria-label': 'Mes anterior', title: 'Mes anterior', onclick: () => mover(-1) }, ico('atras'));
  const siguiente = h('button', { type: 'button', class: 'ca-btn icono', 'aria-label': 'Mes siguiente', title: 'Mes siguiente', onclick: () => mover(1) }, ico('adelante'));
  const hoyBtn = h('button', { type: 'button', class: 'ca-btn', texto: 'Hoy', onclick: () => {
    const d = new Date(); C.anio = d.getFullYear(); C.mes = d.getMonth(); pintar(); cargar();
  } });
  const nuevo = h('button', { type: 'button', class: 'ca-btn principal ca-nuevo', onclick: () => formulario() }, ico('mas'), h('span', { texto: 'Nuevo evento' }));
  const barra = h('div', { class: 'ca-barra' }, anterior, titulo, siguiente, h('span', { class: 'ca-empuje' }), hoyBtn, nuevo);

  const cabecera = h('div', { class: 'ca-semana' }, DIAS.map(d => h('span', { texto: d })));
  const rejilla = h('div', { class: 'ca-rejilla', role: 'grid', 'aria-label': 'Eventos del mes' });
  const proximos = h('div', { class: 'ca-proximos' });
  const id = `calendario-${++siguienteCalendario}`;
  const agenda = h('section', { class: 'ca-agenda', id: `${id}-agenda`, role: 'tabpanel', 'aria-labelledby': `${id}-solapa-agenda` }, barra, cabecera, rejilla, estado, proximos);
  const trabajos = h('section', { class: 'ca-trabajos', id: `${id}-trabajos`, role: 'tabpanel', 'aria-labelledby': `${id}-solapa-trabajos` });
  const tablero = crearTrabajos(trabajos);
  let activa = 'agenda';
  const solapas = ['agenda', 'trabajos'].map((nombre, indice) => h('button', {
    type: 'button', class: 'ca-solapa', role: 'tab', id: `${id}-solapa-${nombre}`,
    'aria-controls': `${id}-${nombre}`, texto: indice ? 'Trabajos' : 'Agenda',
    onclick: () => seleccionar(nombre),
    onkeydown: e => {
      const destino = { ArrowRight: 1 - indice, ArrowLeft: 1 - indice, Home: 0, End: 1 }[e.key];
      if (destino === undefined) return;
      e.preventDefault(); seleccionar(destino ? 'trabajos' : 'agenda'); solapas[destino].focus();
    },
  }));
  raiz.append(h('div', { class: 'ca-solapas', role: 'tablist', 'aria-label': 'Agenda y trabajos' }, solapas), agenda, trabajos);
  function pintarSolapas() {
    agenda.hidden = activa !== 'agenda'; trabajos.hidden = activa !== 'trabajos';
    solapas.forEach((solapa, indice) => {
      const seleccionada = activa === (indice ? 'trabajos' : 'agenda');
      solapa.setAttribute('aria-selected', String(seleccionada));
      solapa.setAttribute('tabindex', seleccionada ? '0' : '-1');
    });
  }
  function seleccionar(nombre) {
    if (activa === nombre) return;
    activa = nombre;
    pintarSolapas();
    if (activa === 'trabajos') return tablero.mostrar();
    pintar(); return cargar();
  }
  pintarSolapas();
  let soltarClima = clima.alCambiar(pintar);

  function mover(delta) {
    const d = new Date(C.anio, C.mes + delta, 1);
    C.anio = d.getFullYear(); C.mes = d.getMonth();
    pintar(); cargar();
  }

  function pintar() {
    titulo.textContent = `${MESES[C.mes]} de ${C.anio}`;
    const primero = new Date(C.anio, C.mes, 1);
    // La semana empieza en lunes: se retrocede tantos días como indique getDay() (0 = domingo).
    const inicio = new Date(C.anio, C.mes, 1 - ((primero.getDay() + 6) % 7));
    const hoyKey = clave(Date.now());
    const tiempo = clima.estado();
    const pronosticos = new Map((tiempo.lugar ? tiempo.datos?.dias ?? [] : []).map(dia => [dia.fecha, dia]));
    const celdas = [];
    for (let i = 0; i < 42; i++) {
      const d = new Date(inicio.getFullYear(), inicio.getMonth(), inicio.getDate() + i);
      const diaKey = clave(d.getTime());
      const pronostico = pronosticos.get(fechaTexto(d));
      const descripcion = Number.isFinite(pronostico?.codigo) ? clima.describir(pronostico.codigo) : null;
      const eventosDia = C.eventos.filter(e => e.inicio < d.getTime() + 86_400_000 && (e.fin > d.getTime() || e.inicio >= d.getTime()));
      const boton = h('button', {
        type: 'button', class: 'ca-dia' + (d.getMonth() !== C.mes ? ' otro-mes' : '') + (diaKey === hoyKey ? ' hoy' : ''),
        'aria-label': `${d.getDate()} de ${MESES[d.getMonth()]}, ${eventosDia.length} evento(s)${descripcion ? ', ' + descripcion.texto : ''}`,
        onclick: () => formulario(null, d),
      }, h('span', { class: 'ca-dia-cabecera' },
        h('span', { class: 'ca-dia-num', texto: String(d.getDate()) }),
        descripcion ? h('span', { class: 'ca-dia-clima', title: `${tiempo.lugar.nombre}: ${descripcion.texto}`, role: 'button', tabindex: '0', 'aria-label': `Ver clima del ${d.getDate()} de ${MESES[d.getMonth()]}`,
          onclick: ev => { ev.stopPropagation(); mostrarClima(d, pronostico, tiempo.lugar, descripcion); },
          onkeydown: ev => {
            if (ev.key !== 'Enter' && ev.key !== ' ') return;
            ev.preventDefault(); ev.stopPropagation(); mostrarClima(d, pronostico, tiempo.lugar, descripcion);
          },
        }, ico(clima.iconoColor(descripcion.icono))) : null),
        h('div', { class: 'ca-dia-eventos' }, eventosDia.map(e => h('span', {
          class: 'ca-evento' + (e.todo_dia ? ' todo-dia' : '') + (e.tipo === 'cumpleanos' ? ' ca-cumpleanos' : ''),
          title: `${e.titulo}${e.ubicacion ? ' · ' + e.ubicacion : ''}`,
          tabindex: '0', role: 'button', 'aria-label': e.tipo === 'cumpleanos' ? `Cumpleaños de ${e.titulo}` : e.titulo,
          onclick: ev => { ev.stopPropagation(); abrirEvento(e); },
          onkeydown: ev => {
            if (ev.key !== 'Enter' && ev.key !== ' ') return;
            ev.preventDefault(); ev.stopPropagation(); abrirEvento(e);
          },
        }, ...(e.tipo === 'cumpleanos' ? [ico('ca-cumpleanos')] : []), h('span', { texto: e.titulo })))));
      celdas.push(boton);
    }
    rejilla.replaceChildren(...celdas);
  }

  async function abrirEvento(evento) {
    if (evento.tipo !== 'cumpleanos') return formulario(evento);
    const elegido = await modal({
      titulo: 'Cumpleaños', icono: 'ca-cumpleanos', ancho: 380,
      cuerpoNodo: h('div', { class: 'ca-cumpleanos-detalle' },
        h('p', { texto: evento.titulo }),
        h('p', { texto: new Date(evento.inicio).toLocaleDateString('es', { day: 'numeric', month: 'long', year: 'numeric' }) })),
      botones: [{ texto: 'Cerrar', valor: null }, { texto: 'Editar', valor: 'editar', principal: true }],
    });
    if (elegido === 'editar') return formulario(evento);
  }

  function mostrarClima(fecha, dia, lugar, descripcion) {
    const valor = (n, unidad) => Number.isFinite(n) ? `${n} ${unidad}` : 'Sin datos';
    const hora = texto => typeof texto === 'string' && /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}/.test(texto) ? texto.slice(11, 16) : 'Sin datos';
    const datos = [
      ['Máxima', valor(dia.maxima, '°C')], ['Mínima', valor(dia.minima, '°C')],
      ['Probabilidad de lluvia', valor(dia.lluvia, '%')],
      ['Amanecer', hora(dia.amanecer)], ['Atardecer', hora(dia.atardecer)],
    ];
    modal({
      titulo: `Clima del ${fecha.getDate()} de ${MESES[fecha.getMonth()]} de ${fecha.getFullYear()}`,
      ancho: 440, icono: clima.iconoColor(descripcion.icono),
      cuerpoNodo: h('div', { class: 'ca-clima-detalle' },
        h('div', { class: 'ca-clima-resumen' }, ico(clima.iconoColor(descripcion.icono)),
          h('div', {}, h('strong', { texto: lugar.nombre }), h('p', { texto: descripcion.texto }))),
        h('dl', { class: 'ca-clima-datos' }, datos.map(([nombre, texto]) => h('div', {}, h('dt', { texto: nombre }), h('dd', { texto })))),
      ),
      botones: [{ texto: 'Cerrar', valor: null, principal: true }],
    });
  }

  async function cargar() {
    if (C.cargando) return;
    C.cargando = true;
    estado.textContent = 'Cargando…';
    try {
      const desde = new Date(C.anio, C.mes, 1).getTime();
      const hasta = new Date(C.anio, C.mes + 1, 1).getTime();
      const r = await api('/api/calendario/eventos', { params: { desde, hasta, limite: 2000 } });
      C.eventos = r.eventos || [];
      pintar();
      estado.textContent = `${C.eventos.length} evento(s) este mes`;
      await cargarProximos();
    } catch (e) {
      estado.textContent = e.message;
    } finally { C.cargando = false; }
  }

  async function cargarProximos() {
    try {
      const r = await api('/api/calendario/proximos', { params: { ventana: 604_800_000 } });
      const lista = r.eventos || [];
      proximos.replaceChildren(h('strong', { texto: 'Próximos recordatorios' }),
        ...lista.map(e => h('button', { type: 'button', class: 'ca-proximo', onclick: () => {
          const d = new Date(e.inicio); C.anio = d.getFullYear(); C.mes = d.getMonth(); pintar(); cargar();
        } }, h('span', { texto: new Date(e.inicio).toLocaleString('es', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' }) }),
          h('span', { texto: e.titulo }))));
      if (!lista.length) proximos.replaceChildren(h('strong', { texto: 'Próximos recordatorios' }), h('span', { class: 'ca-proximo-vacio', texto: 'Ninguno en los próximos 7 días.' }));
    } catch { proximos.replaceChildren(); }
  }

  function campo(etiqueta, entrada) { return h('label', { class: 'ca-campo' }, h('span', { texto: etiqueta }), entrada); }
  function texto(valor = '', tipo = 'text') { return h('input', { class: 'ca-entrada', type: tipo, value: valor ?? '', spellcheck: 'false', autocomplete: 'off' }); }
  function opciones(pares, valor) { return h('select', { class: 'ca-entrada' }, ...pares.map(([v, t]) => h('option', { value: v, selected: v === valor }, t))); }

  async function formulario(evento, dia) {
    const base = evento ? new Date(evento.inicio) : (dia || new Date());
    const dosN = n => String(n).padStart(2, '0');
    const fecha = texto(fechaTexto(base), 'date');
    const hora = texto(`${dosN(base.getHours())}:${dosN(base.getMinutes())}`, 'time');
    const titulo = texto(evento?.titulo || '');
    const tipo = opciones([['evento', 'Evento'], ['trabajo', 'Trabajo'], ['cumpleanos', 'Cumpleaños']], evento?.tipo ?? 'evento');
    tipo.disabled = Boolean(evento);
    titulo.setAttribute('placeholder', 'Título del evento o nombre del cumpleañero');
    const todoDia = h('input', { type: 'checkbox', checked: !!evento?.todo_dia });
    const duracion = opciones([[1_800_000, '30 min'], [3_600_000, '1 h'], [7_200_000, '2 h'], [86_400_000, 'Todo el día']], evento ? evento.fin - evento.inicio : 3_600_000);
    const ubicacion = texto(evento?.ubicacion || '');
    const descripcion = h('textarea', { class: 'ca-entrada', rows: '3', spellcheck: 'true' });
    descripcion.value = evento?.descripcion || '';
    const recordatorio = opciones([[0, 'Sin recordatorio'], [5, '5 min antes'], [15, '15 min antes'], [30, '30 min antes'], [60, '1 h antes'], [1440, '1 día antes']], evento?.recordatorio ?? 15);
    const cuerpo = h('div', { class: 'ca-formulario' },
      campo('Título', titulo), campo('Tipo', tipo),
      h('div', { class: 'ca-dos' }, campo('Fecha', fecha), campo('Hora', hora)),
      h('div', { class: 'ca-dos' }, campo('Duración', duracion), campo('Recordatorio', recordatorio)),
      campo('Ubicación', ubicacion), campo('Descripción', descripcion),
      h('label', { class: 'ca-check' }, todoDia, h('span', { texto: 'Evento de todo el día' })));

    const botones = [{ texto: 'Cancelar', valor: null }];
    if (evento) botones.unshift({ texto: 'Borrar', valor: 'borrar', peligro: true });
    botones.push({ texto: 'Guardar', valor: 'ok', principal: true });
    const elegido = await modal({ titulo: evento ? 'Editar evento' : 'Nuevo evento', cuerpoNodo: cuerpo, ancho: 520, botones, enfocar: () => titulo });

    if (elegido === 'borrar') {
      const pregunta = evento.tipo === 'trabajo'
        ? `¿Quitar «${evento.titulo}» del calendario y su tarjeta vinculada de Trabajos?`
        : `¿Quitar «${evento.titulo}» del calendario?`;
      const ok = await confirmar('Borrar evento', pregunta, [
        { texto: 'Cancelar', valor: null }, { texto: 'Borrar', valor: 'si', peligro: true },
      ]);
      if (ok !== 'si') return;
      try {
        await api('/api/calendario/evento/borrar', { metodo: 'POST', json: { id: evento.id } });
        document.dispatchEvent(new Event('solh:calendario-cambio'));
        cargar();
      }
      catch (e) { await aviso('No se pudo borrar', e.message); }
      return;
    }
    if (elegido !== 'ok') return;
    const inicio = new Date(`${fecha.value}T${hora.value}`).getTime();
    if (!titulo.value.trim() || !Number.isFinite(inicio)) {
      await aviso('Revisa el evento', 'Ponle un título y una fecha válidos.');
      return;
    }
    try {
      await api('/api/calendario/evento', { metodo: 'POST', json: {
        ...(evento ? { id: evento.id, creado: evento.creado } : {}),
        titulo: titulo.value, tipo: tipo.value, inicio, fin: inicio + Number(duracion.value),
        todo_dia: todoDia.checked, ubicacion: ubicacion.value, descripcion: descripcion.value,
        recordatorio: Number(recordatorio.value), cuenta: evento?.cuenta || '',
      } });
      document.dispatchEvent(new Event('solh:calendario-cambio'));
      if (dia && (dia.getMonth() !== C.mes || dia.getFullYear() !== C.anio)) {
        C.mes = dia.getMonth(); C.anio = dia.getFullYear();
      }
      cargar();
    } catch (e) { await aviso('No se pudo guardar', e.message); }
  }

  await cargar();

  return {
    dimensionar(nodo) {
      const { width, height } = nodo.getBoundingClientRect();
      nodo.style.width = Math.min(width, 968) + 'px';
      nodo.style.height = Math.min(height, 820) + 'px';
    },
    abrirSeccion(seccion) { if (seccion === 'agenda') return seleccionar('agenda'); },
    mostrar() { soltarClima ??= clima.alCambiar(pintar); if (activa === 'trabajos') return tablero.mostrar(); pintar(); return cargar(); },
    ocultar() { soltarClima?.(); soltarClima = null; },
  };
}
