// Correo — Libreta de contactos, filtros, firmas y «Crear evento» desde un mensaje.
// Lo que esta sección necesita de la ventana (estado, diálogos y lo que definen las otras secciones) llega en `ctx`.
import { api } from '../../../api.js';
import { h, ico } from '../../../dom.js';
import { TODAS } from './formato.js';

export function crearPaneles(ctx) {
  // ------------------------------------------------------------------ Libreta, filtros y firmas (etapa 4)

  // Panel amplio dentro de la ventana de correo. Los diálogos de `dialogos.js` tienen mayor z-index,
  // así que los formularios de alta/edición pueden abrirseEncima sin problemas.
  function abrirPanel(titulo, rellenar, ancho = 620) {
    return new Promise(resolver => {
      const previo = document.activeElement;
      const cuerpo = h('div', { class: 'co-panel-cuerpo' });
      const pie = h('div', { class: 'co-panel-pie' });
      pie.append(h('button', { type: 'button', class: 'co-btn', texto: 'Cerrar', onclick: () => terminar(null) }));
      const caja = h('div', {
        class: 'co-panel', role: 'dialog', 'aria-modal': 'true', 'aria-label': titulo,
        onkeydown: e => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); terminar(null); } },
      }, h('h2', { texto: titulo }), cuerpo, pie);
      caja.style.width = `min(${ancho}px, calc(100% - 20px))`;
      const velo = h('div', { class: 'co-velo', onpointerdown: e => { if (e.target === velo) terminar(null); } }, caja);
      function terminar(v) {
        velo.remove();
        (previo?.isConnected ? previo : ctx.ui?.buscar)?.focus?.();
        resolver(v);
      }
      ctx.raiz.append(velo);
      rellenar(cuerpo, pie, terminar);
    });
  }

  const campoPanel = (etiqueta, entrada) => h('label', { class: 'co-panel-campo' }, h('span', { texto: etiqueta }), entrada);
  const entradaTexto = (valor = '', tipo = 'text') => h('input', {
    class: 'co-campo', type: tipo, value: valor ?? '', spellcheck: 'false', autocomplete: 'off',
  });

  async function formularioContacto(contacto, alGuardar) {
    const nombre = entradaTexto(contacto?.nombre || '');
    const email = entradaTexto(contacto?.email || '');
    const telefono = entradaTexto(contacto?.telefono || '');
    const notas = h('textarea', { class: 'co-campo', rows: '3', spellcheck: 'true' });
    notas.value = contacto?.notas || '';
    const estado = h('span', { class: 'co-panel-estado', role: 'status' });
    const cuerpo = h('div', { class: 'co-panel-formulario' },
      campoPanel('Nombre', nombre), campoPanel('Correo', email), campoPanel('Teléfono', telefono), campoPanel('Notas', notas), estado);
    const elegido = await ctx.modal({
      titulo: contacto ? 'Editar contacto' : 'Nuevo contacto', cuerpoNodo: cuerpo, ancho: 460,
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Guardar', valor: 'ok', principal: true }],
      enfocar: () => nombre,
    });
    if (elegido !== 'ok') return;
    try {
      await api('/api/correo/contacto', { metodo: 'POST', json: {
        ...(contacto ? { id: contacto.id } : {}), nombre: nombre.value, email: email.value,
        telefono: telefono.value, notas: notas.value, cuenta: contacto?.cuenta || ctx.C.cuenta || '',
      } });
      alGuardar?.();
    } catch (e) { await ctx.aviso('No se pudo guardar', e.message); }
  }

  function verContactos() {
    return abrirPanel('Libreta de contactos', (cuerpo, pie) => {
      const buscar = h('input', { type: 'search', class: 'co-campo', placeholder: 'Buscar por nombre o correo', 'aria-label': 'Buscar contactos' });
      const lista = h('div', { class: 'co-panel-lista' });
      const estado = h('span', { class: 'co-panel-estado', role: 'status' });
      pie.prepend(h('button', { type: 'button', class: 'co-btn principal', texto: 'Nuevo contacto', onclick: () => formularioContacto(null, cargar) }));
      let temporizador = null;
      async function cargar() {
        try {
          const r = await api('/api/correo/contactos', { params: { q: buscar.value.trim(), limite: 200 } });
          const contactos = r.contactos || [];
          lista.replaceChildren(...contactos.map(c => h('div', { class: 'co-panel-fila' },
            h('div', { class: 'co-panel-fila-texto' },
              h('strong', { texto: c.nombre || c.email }),
              h('span', { texto: `${c.email}${c.telefono ? ' · ' + c.telefono : ''}` })),
            h('button', { type: 'button', class: 'co-btn icono', title: 'Editar', 'aria-label': `Editar ${c.email}`,
              onclick: () => formularioContacto(c, cargar) }, ico('redactar')),
            h('button', { type: 'button', class: 'co-btn icono', title: 'Borrar', 'aria-label': `Borrar ${c.email}`,
              onclick: async () => {
                const ok = await ctx.confirmar('Borrar contacto', `¿Quitar a ${c.nombre || c.email} de la libreta?`, [
                  { texto: 'Cancelar', valor: null }, { texto: 'Borrar', valor: 'si', peligro: true },
                ]);
                if (ok !== 'si') return;
                try { await api('/api/correo/contacto/borrar', { metodo: 'POST', json: { id: c.id } }); cargar(); }
                catch (e) { estado.textContent = e.message; }
              } }, ico('papelera')),
          )));
          if (!contactos.length) lista.replaceChildren(h('p', { class: 'co-vacio', texto: 'No hay contactos que coincidan.' }));
          estado.textContent = `${contactos.length} contacto${contactos.length === 1 ? '' : 's'}`;
        } catch (e) { estado.textContent = e.message; }
      }
      buscar.addEventListener('input', () => { clearTimeout(temporizador); temporizador = setTimeout(cargar, 220); });
      cuerpo.append(h('div', { class: 'co-panel-buscar' }, buscar), lista, estado);
      cargar();
    });
  }

  const CAMPOS_FILTRO = [['de', 'De'], ['para', 'Para'], ['asunto', 'Asunto']];
  const CONDICIONES = [['contiene', 'contiene'], ['no_contiene', 'no contiene'], ['empieza', 'empieza por'], ['es', 'es exactamente']];
  const ACCIONES = [['leido', 'Marcar leído'], ['estrella', 'Poner estrella'], ['mover', 'Mover a carpeta']];
  const seleccion = (opciones, valor) => h('select', { class: 'co-campo' },
    ...opciones.map(([v, t]) => h('option', { value: v, selected: v === valor }, t)));

  async function formularioFiltro(regla, alGuardar) {
    const cuentas = ctx.C.estado?.cuentas || [];
    const nombre = entradaTexto(regla?.nombre || '');
    const cuenta = seleccion([['', 'Todas las cuentas'], ...cuentas.map(c => [c.id, c.nombre || c.email])], regla?.cuenta || ctx.C.cuenta || '');
    const campo = seleccion(CAMPOS_FILTRO, regla?.campo || 'de');
    const condicion = seleccion(CONDICIONES, regla?.condicion || 'contiene');
    const valor = entradaTexto(regla?.valor || '');
    const accion = seleccion(ACCIONES, regla?.accion || 'leido');
    const destino = entradaTexto(regla?.destino || '');
    const activo = h('input', { type: 'checkbox', checked: regla?.activo !== false });
    const estado = h('span', { class: 'co-panel-estado', role: 'status' });
    const resultados = h('div', { class: 'co-panel-resultados' });
    const bodies = () => ({
      ...(regla ? { id: regla.id, creado: regla.creado } : {}),
      nombre: nombre.value, cuenta: cuenta.value, campo: campo.value, condicion: condicion.value,
      valor: valor.value, accion: accion.value, destino: destino.value, activo: activo.checked,
    });
    const cuerpo = h('div', { class: 'co-panel-formulario' },
      h('div', { class: 'co-panel-dos' }, campoPanel('Nombre', nombre), campoPanel('Aplicar en', cuenta)),
      h('div', { class: 'co-panel-dos' }, campoPanel('Campo', campo), campoPanel('Condición', condicion)),
      campoPanel('Texto a buscar', valor),
      h('div', { class: 'co-panel-dos' }, campoPanel('Acción', accion), campoPanel('Carpeta de destino', destino)),
      h('label', { class: 'co-panel-check' }, activo, h('span', { texto: 'Regla activa' })),
      resultados, estado);
    const elegido = await ctx.modal({
      titulo: regla ? 'Editar regla' : 'Nueva regla', cuerpoNodo: cuerpo, ancho: 560,
      botones: [
        { texto: 'Probar', valor: 'probar' },
        { texto: 'Cancelar', valor: null },
        { texto: 'Guardar', valor: 'ok', principal: true },
      ],
      enfocar: () => nombre,
    });
    if (elegido === 'probar') {
      try {
        const r = await api('/api/correo/filtro/probar', { metodo: 'POST', json: bodies() });
        const mensajes = r.mensajes || [];
        resultados.replaceChildren(h('strong', { texto: `Coincidencias (${mensajes.length}):` }),
          ...mensajes.map(m => h('div', { class: 'co-panel-resultado' },
            h('span', { texto: m.de || '(sin remitente)' }), h('span', { texto: m.asunto || '(sin asunto)' }))));
        if (!mensajes.length) resultados.append(h('span', { texto: 'Ningún mensaje de la caché coincide.' }));
      } catch (e) { estado.textContent = e.message; }
      // El diálogo ya se cerró: se vuelve a abrir con lo escrito para poder guardar la regla probada.
      return formularioFiltro({ ...bodies(), id: regla?.id, creado: regla?.creado, aciertos: regla?.aciertos }, alGuardar);
    }
    if (elegido !== 'ok') return;
    try { await api('/api/correo/filtro', { metodo: 'POST', json: bodies() }); alGuardar?.(); }
    catch (e) { await ctx.aviso('No se pudo guardar', e.message); }
  }

  function verFiltros() {
    return abrirPanel('Reglas de clasificación', (cuerpo, pie) => {
      const lista = h('div', { class: 'co-panel-lista' });
      const estado = h('span', { class: 'co-panel-estado', role: 'status' });
      pie.prepend(
        h('button', { type: 'button', class: 'co-btn', texto: 'Aplicar a la caché', onclick: async () => {
          const ok = await ctx.confirmar('Aplicar reglas a los mensajes ya descargados',
            'Se marcarán o moverán los mensajes de la caché que coincidan. Los cambios se enviarán al servidor al reconectar.',
            [{ texto: 'Cancelar', valor: null }, { texto: 'Aplicar', valor: 'si', principal: true }]);
          if (ok !== 'si') return;
          try {
            const r = await api('/api/correo/filtro/aplicar', { metodo: 'POST', json: { cuenta: ctx.unificado() ? '' : ctx.C.cuenta } });
            estado.textContent = `${r.aplicadas} acción(es) aplicadas.`;
            await ctx.cargarTodo();
          } catch (e) { estado.textContent = e.message; }
        } }),
        h('button', { type: 'button', class: 'co-btn principal', texto: 'Nueva regla', onclick: () => formularioFiltro(null, cargar) }),
      );
      async function cargar() {
        try {
          const r = await api('/api/correo/filtros', { params: { cuenta: ctx.unificado() ? TODAS : ctx.C.cuenta } });
          const reglas = r.filtros || [];
          lista.replaceChildren(...reglas.map(regla => h('div', { class: 'co-panel-fila' },
            h('div', { class: 'co-panel-fila-texto' },
              h('strong', { texto: regla.nombre }),
              h('span', { texto: `${CAMPOS_FILTRO.find(([v]) => v === regla.campo)?.[1] || regla.campo} ${CONDICIONES.find(([v]) => v === regla.condicion)?.[1] || regla.condicion} «${regla.valor}» → ${ACCIONES.find(([v]) => v === regla.accion)?.[1] || regla.accion}${regla.accion === 'mover' ? ' a ' + regla.destino : ''}` }),
              h('small', { texto: `${regla.aciertos} aciertos${regla.cuenta ? ' · ' + (ctx.C.estado?.cuentas.find(c => c.id === regla.cuenta)?.nombre || regla.cuenta) : ' · todas las cuentas'}` })),
            h('button', { type: 'button', class: 'co-btn icono', title: regla.activo ? 'Desactivar' : 'Activar',
              'aria-label': regla.activo ? 'Desactivar regla' : 'Activar regla',
              onclick: async () => {
                try { await api('/api/correo/filtro/activar', { metodo: 'POST', json: { id: regla.id, activo: !regla.activo } }); cargar(); }
                catch (e) { estado.textContent = e.message; }
              } }, ico(regla.activo ? 'ojo' : 'ojo-no')),
            h('button', { type: 'button', class: 'co-btn icono', title: 'Editar', 'aria-label': 'Editar regla',
              onclick: () => formularioFiltro(regla, cargar) }, ico('redactar')),
            h('button', { type: 'button', class: 'co-btn icono', title: 'Borrar', 'aria-label': 'Borrar regla',
              onclick: async () => {
                const ok = await ctx.confirmar('Borrar regla', `¿Quitar la regla «${regla.nombre}»?`, [
                  { texto: 'Cancelar', valor: null }, { texto: 'Borrar', valor: 'si', peligro: true },
                ]);
                if (ok !== 'si') return;
                try { await api('/api/correo/filtro/borrar', { metodo: 'POST', json: { id: regla.id } }); cargar(); }
                catch (e) { estado.textContent = e.message; }
              } }, ico('papelera')),
          )));
          if (!reglas.length) lista.replaceChildren(h('p', { class: 'co-vacio', texto: 'Todavía no hay reglas. Las reglas nuevas se aplican a los mensajes que lleguen.' }));
          estado.textContent = `${reglas.length} regla${reglas.length === 1 ? '' : 's'}`;
        } catch (e) { estado.textContent = e.message; }
      }
      cuerpo.append(lista, estado);
      cargar();
    }, 720);
  }

  async function formularioFirma(cuentaId, firma, alGuardar) {
    const nombre = entradaTexto(firma?.nombre || '');
    const texto = h('textarea', { class: 'co-campo', rows: '3', spellcheck: 'true', placeholder: 'Texto de la firma' });
    texto.value = firma?.texto || '';
    const html = h('textarea', { class: 'co-campo co-firma-html', rows: '3', spellcheck: 'false', placeholder: 'Opcional: <b>Nombre</b> · se limpia antes de guardar' });
    html.value = firma?.html || '';
    const activa = h('input', { type: 'checkbox', checked: !!firma?.activa });
    const cuerpo = h('div', { class: 'co-panel-formulario' },
      campoPanel('Nombre', nombre), campoPanel('Texto', texto), campoPanel('HTML (opcional)', html),
      h('label', { class: 'co-panel-check' }, activa, h('span', { texto: 'Usar como firma activa de esta cuenta' })));
    const elegido = await ctx.modal({
      titulo: firma ? 'Editar firma' : 'Nueva firma', cuerpoNodo: cuerpo, ancho: 520,
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Guardar', valor: 'ok', principal: true }],
      enfocar: () => nombre,
    });
    if (elegido !== 'ok') return;
    try {
      await api('/api/correo/firma', { metodo: 'POST', json: {
        cuenta: cuentaId, ...(firma ? { id: firma.id } : {}), nombre: nombre.value,
        texto: texto.value, html: html.value, activa: activa.checked,
      } });
      alGuardar?.();
    } catch (e) { await ctx.aviso('No se pudo guardar', e.message); }
  }

  function verFirmas() {
    return abrirPanel('Firmas', (cuerpo, pie) => {
      const cuentas = ctx.C.estado?.cuentas || [];
      if (!cuentas.length) { cuerpo.append(h('p', { class: 'co-vacio', texto: 'Configura una cuenta antes de crear firmas.' })); return; }
      const cuenta = seleccion(cuentas.map(c => [c.id, c.nombre || c.email]), ctx.C.cuenta === TODAS ? '' : ctx.C.cuenta);
      const lista = h('div', { class: 'co-panel-lista' });
      const estado = h('span', { class: 'co-panel-estado', role: 'status' });
      pie.prepend(h('button', { type: 'button', class: 'co-btn principal', texto: 'Nueva firma', onclick: () => formularioFirma(cuenta.value, null, cargar) }));
      async function cargar() {
        try {
          const r = await api('/api/correo/firmas', { params: { cuenta: cuenta.value } });
          lista.replaceChildren(...(r.firmas || []).map(f => h('div', { class: 'co-panel-fila' },
            h('div', { class: 'co-panel-fila-texto' },
              h('strong', { texto: f.nombre + (r.activa === f.id ? ' · activa' : '') }),
              h('span', { texto: (f.texto || '(sin texto)').replace(/\n/g, ' / ') })),
            h('button', { type: 'button', class: 'co-btn icono', title: 'Activar', 'aria-label': `Activar ${f.nombre}`,
              onclick: async () => {
                try { await api('/api/correo/firma/activa', { metodo: 'POST', json: { cuenta: cuenta.value, id: f.id } }); ctx.actualizarEstado(); cargar(); }
                catch (e) { estado.textContent = e.message; }
              } }, ico('ok-marca')),
            h('button', { type: 'button', class: 'co-btn icono', title: 'Editar', 'aria-label': `Editar ${f.nombre}`,
              onclick: () => formularioFirma(cuenta.value, { ...f, activa: r.activa === f.id }, cargar) }, ico('redactar')),
            h('button', { type: 'button', class: 'co-btn icono', title: 'Borrar', 'aria-label': `Borrar ${f.nombre}`,
              onclick: async () => {
                const ok = await ctx.confirmar('Borrar firma', `¿Quitar la firma «${f.nombre}»?`, [
                  { texto: 'Cancelar', valor: null }, { texto: 'Borrar', valor: 'si', peligro: true },
                ]);
                if (ok !== 'si') return;
                try { await api('/api/correo/firma/borrar', { metodo: 'POST', json: { cuenta: cuenta.value, id: f.id } }); ctx.actualizarEstado(); cargar(); }
                catch (e) { estado.textContent = e.message; }
              } }, ico('papelera')),
          )));
          if (!(r.firmas || []).length) lista.replaceChildren(h('p', { class: 'co-vacio', texto: 'Esta cuenta aún no tiene firmas.' }));
          estado.textContent = `${(r.firmas || []).length} firma(s)`;
        } catch (e) { estado.textContent = e.message; }
      }
      cuenta.addEventListener('change', cargar);
      cuerpo.append(campoPanel('Cuenta', cuenta), lista, estado);
      cargar();
    });
  }

  /// Crea un evento en el calendario local a partir del mensaje abierto: se aprovechan el asunto, la
  /// fecha, el remitente y un extracto. El calendario nunca toca el correo; solo recibe estos datos.
  async function crearEventoDesdeMensaje(m) {
    const inicio = new Date(m.fecha || Date.now());
    inicio.setSeconds(0, 0);
    const dos = n => String(n).padStart(2, '0');
    const fecha = entradaTexto(`${inicio.getFullYear()}-${dos(inicio.getMonth() + 1)}-${dos(inicio.getDate())}`, 'date');
    const hora = entradaTexto(`${dos(inicio.getHours())}:${dos(inicio.getMinutes())}`, 'time');
    const titulo = entradaTexto(String(m.asunto || 'Reunión').slice(0, 120));
    const recordatorio = seleccion([[0, 'Sin recordatorio'], [5, '5 min antes'], [15, '15 min antes'], [30, '30 min antes'], [60, '1 h antes'], [1440, '1 día antes']], 15);
    const cuerpo = h('div', { class: 'co-panel-formulario' },
      campoPanel('Título', titulo),
      h('div', { class: 'co-panel-dos' }, campoPanel('Fecha', fecha), campoPanel('Hora', hora)),
      campoPanel('Recordatorio', recordatorio),
      h('p', { class: 'co-panel-estado', texto: 'Se guardará solo en este equipo, con el remitente y un extracto del mensaje.' }));
    const elegido = await ctx.modal({
      titulo: 'Crear evento desde el correo', cuerpoNodo: cuerpo, ancho: 460,
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Crear', valor: 'ok', principal: true }],
      enfocar: () => titulo,
    });
    if (elegido !== 'ok') return;
    const inicioMs = new Date(`${fecha.value}T${hora.value}`).getTime();
    if (!Number.isFinite(inicioMs)) { await ctx.aviso('Fecha no válida', 'Revisa la fecha y la hora del evento.'); return; }
    try {
      await api('/api/calendario/evento', { metodo: 'POST', json: {
        titulo: titulo.value, inicio: inicioMs, fin: inicioMs + 3_600_000,
        descripcion: `De: ${m.de || ''}\n\n${String(m.texto || '').trim().slice(0, 1500)}`,
        cuenta: m.cuenta || '', recordatorio: Number(recordatorio.value),
      } });
      ctx.barra('Evento creado en el calendario.');
    } catch (e) { await ctx.aviso('No se pudo crear el evento', e.message); }
  }

  return { ACCIONES, CAMPOS_FILTRO, CONDICIONES, abrirPanel, campoPanel, crearEventoDesdeMensaje, entradaTexto, formularioContacto, formularioFiltro, formularioFirma, seleccion, verContactos, verFiltros, verFirmas };
}
