// Correo: cuentas IMAP/SMTP, carpetas, lista de mensajes, lectura y redacción.
// Todo pasa por `solhd`: aquí no hay red ni claves. El HTML del mensaje se muestra dentro de un marco
// aislado y sin scripts; los enlaces se abren a propósito y las imágenes remotas solo si se piden.
import { api } from '../../api.js';
import { h, ico } from '../../dom.js';
import { crearDialogos } from '../../dialogos.js';
import { pausa, TODAS, visto, marcado, nombreDe, fmtLista, iconoCarpeta } from './secciones/formato.js';
import { crearConfiguracion } from './secciones/configuracion.js';
import { crearLectura } from './secciones/lectura.js';
import { crearBandejas } from './secciones/bandejas.js';
import { crearPaneles } from './secciones/paneles.js';
import { crearRedaccion } from './secciones/redaccion.js';

/** `senal` se dispara al cerrar la ventana (contrato de montar del shell de SOLH): corta el seguimiento de la sincronización. */
export async function montar(contenedor, _opciones, senal) {
  const C = {
    estado: null,
    cuenta: '',
    carpetas: [],
    carpeta: '',
    mensajes: [],
    sel: null,
    mensaje: null,
    mensajeRuta: null,
    mensajeCarpetas: [],
    q: '',
    leyendo: false,
    mostrarImagenes: false,
    trabajo: null,
    sincronizando: false,
    error: '',
  };
  const raiz = h('div', { class: 'co' });
  contenedor.replaceChildren(raiz);
  const dialogos = crearDialogos(raiz, () => raiz.querySelector('.co-buscar, .co-config-acciones button, .co-btn') || raiz);
  const { confirmar, aviso, modal, pedirTexto } = dialogos;
  let ui = null;

  // Cierra los menús de la app al pulsar fuera de ellos.
  contenedor.addEventListener('pointerdown', e => {
    for (const d of raiz.querySelectorAll('details.co-menu[open]')) if (!d.contains(e.target)) d.open = false;
  });

  const cuentaActual = () => (C.estado?.cuentas || []).find(c => c.id === C.cuenta) || null;
  const unificado = () => C.cuenta === TODAS;
  // Al borrar cuentas puede quedar seleccionada la bandeja unificada con una sola cuenta (o ninguna).
  const normalizarCuenta = () => {
    const cuentas = C.estado?.cuentas || [];
    if (unificado() && cuentas.length < 2) C.cuenta = cuentas[0]?.id || '';
    else if (!unificado() && !cuentas.some(c => c.id === C.cuenta)) C.cuenta = cuentas[0]?.id || '';
  };
  // Las acciones de configuración necesitan una cuenta concreta: en la bandeja unificada se pregunta.
  async function cuentaPara(titulo, mensaje) {
    const cuentas = C.estado?.cuentas || [];
    if (cuentas.length < 2) return cuentas[0]?.id || '';
    if (!unificado()) return cuentaActual()?.id || cuentas[0].id;
    const sel = h('select', { class: 'co-campo' }, cuentas.map(c => h('option', { value: c.id }, c.nombre || c.email)));
    const elegido = await modal({
      titulo,
      cuerpoNodo: h('div', {}, h('p', { class: 'ed-modal-texto', texto: mensaje }), sel),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Continuar', valor: 'si', principal: true }],
    });
    return elegido === 'si' ? sel.value : '';
  }
  // Las operaciones sobre un mensaje usan la cuenta y carpeta que vinieron con él: en la bandeja
  // unificada no hay una cuenta «actual» y equivocarse enviaría la marca a la cuenta equivocada.
  const origenMensaje = () => C.mensajeRuta || { cuenta: C.cuenta, carpeta: C.carpeta };
  // Las vistas auxiliares (borradores, cola, pendientes) son por cuenta: en modo unificado se reúnen.
  const cuentasParaListas = () => unificado()
    ? (C.estado?.cuentas || []).map(c => c.id)
    : (C.cuenta ? [C.cuenta] : []);

  function barra(texto, error = false) {
    if (!ui) return;
    ui.pieTexto.textContent = texto;
    ui.pieTexto.classList.toggle('co-pie-error', error);
  }

  // ------------------------------------------------------------------ Estructura principal

  function construirPrincipal() {
    const nombreCuenta = h('span', { class: 'co-cuenta-nombre' });
    const listaMenu = h('div', { class: 'co-menu-abajo', role: 'menu' });
    const menuCuenta = h('details', { class: 'co-menu' },
      h('summary', { class: 'co-btn co-cuenta', title: 'Cuenta y opciones' }, ico('correo'), nombreCuenta, ico('chevron')),
      listaMenu);
    menuCuenta.addEventListener('toggle', () => {
      if (menuCuenta.open) llenarMenuCuenta(listaMenu, menuCuenta);
    });

    const buscar = h('input', {
      type: 'search', class: 'co-buscar', placeholder: 'Buscar en esta carpeta', 'aria-label': 'Buscar en esta carpeta',
      spellcheck: 'false', autocomplete: 'off',
    });
    let temporizadorBusqueda = null;
    buscar.addEventListener('input', () => {
      clearTimeout(temporizadorBusqueda);
      temporizadorBusqueda = setTimeout(() => {
        C.q = buscar.value.trim();
        cargarMensajes().catch(e => barra(e.message, true));
      }, 280);
    });

    const sincronizar = h('button', {
      type: 'button', class: 'co-btn icono', 'aria-label': 'Sincronizar ahora', title: 'Sincronizar ahora',
      onclick: () => sincronizarAhora(),
    }, ico('actualizar'));

    // Aviso visible de los envíos y cambios que esperan al servidor; el menú ofrece el detalle.
    const atencion = h('button', {
      type: 'button', class: 'co-btn co-atencion', title: 'Ver envíos y cambios pendientes',
      onclick: () => verPendientes(),
    });

    const redactarBtn = h('button', {
      type: 'button', class: 'co-btn principal', title: 'Redactar (C)',
      onclick: () => redactar(),
    }, ico('redactar'), h('span', { texto: 'Redactar' }));

    const barraNodos = h('div', { class: 'co-barra' }, menuCuenta, buscar, sincronizar, atencion, h('span', { class: 'co-pie-empuje' }), redactarBtn);

    const carpetas = h('nav', { class: 'co-carpetas', 'aria-label': 'Carpetas' });
    const listaTitulo = h('strong', { texto: 'Bandeja de entrada' });
    const listaResumen = h('span', { texto: '' });
    const listaCabecera = h('div', { class: 'co-lista-cabecera' }, listaTitulo, h('span', { class: 'co-pie-empuje' }), listaResumen);
    const lista = h('div', { class: 'co-lista', role: 'listbox', 'aria-label': 'Mensajes', tabindex: '0' });
    const listaPanel = h('section', { class: 'co-lista-panel', 'aria-label': 'Lista de mensajes' }, listaCabecera, lista);
    const lector = h('section', { class: 'co-lector', 'aria-label': 'Lectura del mensaje' });
    const cuerpo = h('div', { class: 'co-cuerpo' }, carpetas, listaPanel, lector);
    const pieTexto = h('span', { class: 'co-pie-empuje' });
    const pie = h('footer', { class: 'co-pie' }, pieTexto);
    ui = { nombreCuenta, listaMenu, menuCuenta, buscar, sincronizar, atencion, carpetas, lista, listaTitulo, listaResumen, lector, pieTexto };
    raiz.replaceChildren(barraNodos, cuerpo, pie);
    raiz.classList.remove('leyendo');
    pintarAtencion();
    pintarCarpetas();
    pintarLista();
    pintarLector();
  }

  function itemMenu(lista, menu, texto, icono, accion, opciones = {}) {
    const boton = h('button', {
      type: 'button', class: 'co-menu-item', role: 'menuitem', ...(opciones.current ? { 'aria-current': 'true' } : {}),
      onclick: async () => { menu.open = false; await accion(); },
    }, icono ? ico(icono) : null, h('span', { texto }));
    lista.append(boton);
  }

  function llenarMenuCuenta(lista, menu) {
    lista.replaceChildren();
    const cuentas = C.estado?.cuentas || [];
    if (cuentas.length > 1) {
      lista.append(h('div', { class: 'co-menu-titulo', texto: 'Bandejas' }));
      itemMenu(lista, menu, 'Todas las cuentas', 'bandeja', async () => {
        if (unificado()) return;
        C.cuenta = TODAS; C.sel = null; C.mensaje = null; C.mensajeRuta = null; C.mensajeCarpetas = [];
        C.leyendo = false; C.q = ''; ui.buscar.value = '';
        raiz.classList.remove('leyendo');
        await cargarTodo();
      }, { current: unificado() });
      lista.append(h('div', { class: 'co-menu-titulo', texto: 'Cuentas' }));
    }
    for (const c of cuentas) {
      itemMenu(lista, menu, c.nombre || c.email, 'correo', async () => {
        if (c.id === C.cuenta) return;
        C.cuenta = c.id; C.sel = null; C.mensaje = null; C.mensajeRuta = null; C.mensajeCarpetas = [];
        C.leyendo = false; C.q = ''; ui.buscar.value = '';
        raiz.classList.remove('leyendo');
        await cargarTodo();
      }, { current: c.id === C.cuenta });
    }
    if (cuentas.length > 1) lista.append(h('div', { class: 'co-menu-sep' }));
    itemMenu(lista, menu, 'Sincronizar ahora', 'actualizar', sincronizarAhora);
    itemMenu(lista, menu, 'Borradores', 'redactar', verBorradores);
    itemMenu(lista, menu, 'Historial de envíos', 'enviar', verSalida);
    itemMenu(lista, menu, 'Libreta de contactos', 'contactos', verContactos);
    itemMenu(lista, menu, 'Reglas de clasificación', 'filtro', verFiltros);
    itemMenu(lista, menu, 'Firmas', 'settings', verFirmas);
    const pendientes = C.estado?.atencion || 0;
    itemMenu(lista, menu, pendientes ? `Cambios pendientes (${pendientes})` : 'Cambios pendientes',
      'actualizar', verPendientes);
    lista.append(h('div', { class: 'co-menu-sep' }));
    itemMenu(lista, menu, 'Configurar cuenta', 'settings', async () => {
      const id = await cuentaPara('Configurar cuenta', '¿Qué cuenta quieres configurar?');
      if (id) pintarConfig(cuentas.find(c => c.id === id));
    });
    if (cuentas.some(c => c.token_caducado)) {
      itemMenu(lista, menu, 'Reautorizar cuenta', 'candado', () => reautorizar(cuentas.find(c => c.token_caducado)));
    }
    itemMenu(lista, menu, 'Importar EML o mbox', 'adjunto', importarCorreo);
    itemMenu(lista, menu, 'Exportar configuración', 'adjunto', exportarConfiguracion);
    itemMenu(lista, menu, 'Importar configuración', 'candado', importarConfiguracion);
    if (cuentas.length) itemMenu(lista, menu, 'Borrar esta cuenta', 'papelera', async () => {
      const id = await cuentaPara('Borrar cuenta', '¿Qué cuenta quieres quitar de este equipo?');
      if (id) await borrarCuenta(id);
    });
  }

  // ------------------------------------------------------------------ Carpetas y lista

  function pintarCuenta() {
    raiz.classList.toggle('unificado', unificado());
    if (!ui) return;
    const c = cuentaActual();
    ui.nombreCuenta.textContent = unificado() ? 'Todas las cuentas' : (c ? (c.nombre || c.email) : 'Correo');
    ui.nombreCuenta.title = unificado() ? 'Bandeja de entrada unificada' : (c ? c.email : '');
    ui.buscar.placeholder = unificado() ? 'Buscar en todas las bandejas' : 'Buscar en esta carpeta';
  }

  // El contador viene del estado general: reúne envíos en cola, sin confirmar y cambios locales.
  function pintarAtencion() {
    if (!ui) return;
    const n = Number(C.estado?.atencion || 0);
    ui.atencion.hidden = n === 0;
    ui.atencion.textContent = `${n} pendiente${n === 1 ? '' : 's'}`;
  }

  async function actualizarEstado() {
    try {
      C.estado = await api('/api/correo/estado');
      const anterior = C.cuenta;
      normalizarCuenta();
      if (anterior !== C.cuenta && ui) await cargarTodo();
      else pintarAtencion();
    } catch (_) { /* El estado es secundario: no interrumpe la lectura ni la redacción. */ }
  }

  function pintarCarpetas() {
    if (!ui) return;
    if (unificado()) {
      const n = (C.estado?.cuentas || []).length;
      ui.carpetas.replaceChildren(
        h('h3', { texto: 'Bandejas' }),
        h('p', { class: 'co-carpeta-nota', texto: `Bandeja de entrada de ${n} cuenta${n === 1 ? '' : 's'}. Los mensajes se ordenan por fecha.` }));
      return;
    }
    const botones = C.carpetas.map(c => h('button', {
      type: 'button', class: 'co-carpeta', 'aria-current': c.nombre === C.carpeta ? 'true' : 'false',
      title: c.nombre,
      onclick: () => elegirCarpeta(c.nombre),
    },
      ico(iconoCarpeta(c)),
      h('span', { texto: c.nombre }),
      c.sin_leer > 0 ? h('span', { class: 'co-cuenta-badge', texto: String(c.sin_leer), 'aria-label': `${c.sin_leer} sin leer` }) : null));
    botones.push(h('button', {
      type: 'button', class: 'co-carpeta', title: 'Crear una carpeta',
      onclick: async () => {
        const nombre = await pedirTexto('Nueva carpeta', 'Nombre de la carpeta');
        if (!nombre?.trim()) return;
        try {
          await api('/api/correo/carpeta/crear', { metodo: 'POST', params: { cuenta: C.cuenta }, json: { nombre: nombre.trim() } });
          await cargarCarpetas();
          barra('Carpeta creada.');
        } catch (e) { await aviso('No se pudo crear la carpeta', e.message); }
      },
    }, ico('carpeta-mas'), h('span', { texto: 'Nueva carpeta' })));
    ui.carpetas.replaceChildren(h('h3', { texto: 'Carpetas' }), ...botones);
  }

  function pintarLista() {
    if (!ui) return;
    const carpeta = C.carpetas.find(c => c.nombre === C.carpeta);
    ui.listaTitulo.textContent = unificado() ? 'Bandeja unificada' : (C.carpeta || 'Mensajes');
    // El total del servidor puede ir por detrás de la caché local: solo se muestra si aporta información.
    ui.listaResumen.textContent = C.q ? `Búsqueda: «${C.q}»`
      : (unificado() ? `${C.mensajes.length} en total`
        : (carpeta?.total > C.mensajes.length ? `${C.mensajes.length} de ${carpeta.total}` : `${C.mensajes.length}`));
    if (!C.mensajes.length) {
      ui.lista.replaceChildren(h('p', { class: 'co-vacio', texto: C.q ? 'Ningún mensaje coincide con la búsqueda.' : (unificado() ? 'No hay mensajes en las bandejas de entrada. Sincroniza cada cuenta para traer los últimos.' : 'No hay mensajes en esta carpeta. Sincroniza para traer los últimos.') }));
      return;
    }
    const seleccionado = m => C.sel === m.uid && (!unificado() || m.cuenta === C.mensaje?.cuenta);
    const cuentas = unificado() ? new Map((C.estado?.cuentas || []).map(c => [c.id, c])) : null;
    ui.lista.replaceChildren(...C.mensajes.map(m => {
      const marcas = new Set((m.flags || '').split(/\s+/));
      const sinLeer = !marcas.has('\\Seen');
      const cuenta = cuentas?.get(m.cuenta) ?? null;
      return h('div', {
        class: 'co-fila' + (sinLeer ? ' sin-leer' : ''), role: 'option', tabindex: '0',
        'aria-selected': String(seleccionado(m)), 'aria-label': `${sinLeer ? 'Sin leer. ' : ''}${nombreDe(m.de)}. ${m.asunto || '(sin asunto)'}`,
        onclick: () => abrirMensaje(m),
        onkeydown: e => {
          if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); abrirMensaje(m); }
        },
      },
        h('span', { class: 'co-punto', 'aria-hidden': 'true' }),
        cuenta ? h('span', { class: 'co-fila-cuenta', texto: cuenta.nombre || cuenta.email, title: cuenta.email }) : null,
        h('span', { class: 'co-de', texto: nombreDe(m.de) || '(remitente desconocido)' }),
        h('span', { class: 'co-meta' },
          m.adjuntos ? ico('adjunto') : null,
          marcas.has('\\Flagged') ? ico('estrella') : null,
          h('span', { texto: fmtLista(m.fecha) })),
        h('span', { class: 'co-asunto', texto: m.asunto || '(sin asunto)' }),
        h('span', { class: 'co-extracto', texto: m.extracto || '' }));
    }));
  }

  async function elegirCarpeta(nombre) {
    if (C.carpeta === nombre) return;
    C.carpeta = nombre;
    C.sel = null; C.mensaje = null; C.mensajeRuta = null; C.mensajeCarpetas = []; C.leyendo = false;
    raiz.classList.remove('leyendo');
    pintarCarpetas();
    pintarLector();
    await cargarMensajes();
  }

  async function cargarCarpetas() {
    if (unificado()) { pintarCarpetas(); return; }
    const d = await api('/api/correo/carpetas', { params: { cuenta: C.cuenta } });
    C.carpetas = d.carpetas || [];
    const existe = C.carpetas.some(c => c.nombre === C.carpeta);
    if (!existe) {
      const entrada = C.carpetas.find(c => (c.flags || '').toLowerCase().includes('\\inbox'))
        || C.carpetas.find(c => c.nombre.toUpperCase() === 'INBOX')
        || C.carpetas[0];
      C.carpeta = entrada?.nombre || 'INBOX';
    }
    pintarCarpetas();
  }

  async function cargarMensajes() {
    const d = unificado()
      ? await api('/api/correo/unificado', { params: { limite: '200', ...(C.q ? { q: C.q } : {}) } })
      : await api('/api/correo/mensajes', {
          params: { cuenta: C.cuenta, carpeta: C.carpeta, limite: '200', ...(C.q ? { q: C.q } : {}) },
        });
    C.mensajes = d.mensajes || [];
    if (C.sel && !C.mensajes.some(m => m.uid === C.sel && (unificado() ? m.cuenta === C.mensaje?.cuenta : true))) {
      C.sel = null; C.mensaje = null; C.mensajeRuta = null; C.mensajeCarpetas = []; C.leyendo = false;
      raiz.classList.remove('leyendo');
      pintarLector();
    }
    pintarLista();
    barra(C.mensajes.length
      ? `${C.mensajes.length} mensaje${C.mensajes.length === 1 ? '' : 's'}${unificado() ? ' en todas las cuentas' : ` en «${C.carpeta}»`}.`
      : (unificado() ? 'No hay mensajes en las bandejas de entrada.' : 'Carpeta vacía.'));
  }

  async function cargarTodo() {
    try {
      C.estado = await api('/api/correo/estado');
      if (!C.estado.configurada) { pintarConfig(null); return; }
      normalizarCuenta();
      if (!ui) construirPrincipal();
      pintarCuenta();
      pintarAtencion();
      await cargarCarpetas();
      await cargarMensajes();
    } catch (e) {
      if (ui) barra(e.message, true);
      else raiz.replaceChildren(h('p', { class: 'co-vacio', texto: e.message }));
    }
  }

  // ------------------------------------------------------------------ Sincronización

  async function sincronizarAhora() {
    if (C.sincronizando) return;
    const cuentas = unificado()
      ? (C.estado?.cuentas || []).map(c => c.id)
      : (C.cuenta ? [C.cuenta] : []);
    if (!cuentas.length) return;
    C.sincronizando = true;
    if (ui) ui.sincronizar.disabled = true;
    // En la bandeja unificada se recorren las cuentas en orden: un solo trabajo por cuenta evita
    // abrir muchas conexiones IMAP a la vez y permite informar del progreso cuenta por cuenta.
    for (const id of cuentas) {
      try {
        const r = await api('/api/correo/sincronizar', { metodo: 'POST', params: { cuenta: id } });
        C.trabajo = r.trabajo;
        barra(`Sincronizando ${cuentas.indexOf(id) + 1}/${cuentas.length}…`);
        await seguirTrabajo();
      } catch (e) { barra(e.message, true); }
    }
    C.trabajo = null;
    C.sincronizando = false;
    if (ui) ui.sincronizar.disabled = false;
    actualizarEstado();
  }

  async function seguirTrabajo() {
    // La sincronización sigue en el servicio aunque se cierre la ventana; lo que se corta es solo este seguimiento.
    while (C.trabajo && !senal?.aborted) {
      await pausa(700);
      if (senal?.aborted) return;
      try {
        const t = await api('/api/correo/trabajo', { params: { id: C.trabajo } });
        if (t.fin) {
          C.trabajo = null;
          if (t.error) barra(t.error, true);
          else {
            await cargarCarpetas();
            await cargarMensajes();
            // La fase conserva el aviso de los envíos que la cola pudo despachar al reconectar.
            const cola = (t.fase || '').includes('cola') ? ` ${t.fase}` : '';
            barra(`${t.nuevos ? `${t.nuevos} mensajes nuevos.` : 'Sin novedades.'}${cola}`);
          }
          return;
        }
        barra(`${t.fase}${t.total > 1 ? ` (${t.hechos}/${t.total})` : ''}`);
      } catch (e) {
        C.trabajo = null;
        barra(e.message, true);
        return;
      }
    }
  }

  // ------------------------------------------------------------------ Secciones

  // Cada sección (secciones/*.js) recibe este contexto y le suma lo que define: así se llaman entre ellas sin depender del orden.
  const ctx = {
    C, actualizarEstado, aviso, barra, cargarCarpetas, cargarMensajes, cargarTodo, confirmar, cuentaActual, cuentaPara, cuentasParaListas,
    iniciar, modal, origenMensaje, pintarLista, raiz, get ui() { return ui; }, set ui(v) { ui = v; }, unificado,
  };
  const { pintarConfig } = Object.assign(ctx, crearConfiguracion(ctx));
  const { abrirMensaje, alternarMarca, archivar, eliminar, pintarLector, reautorizar } = Object.assign(ctx, crearLectura(ctx));
  const { borrarCuenta, exportarConfiguracion, importarConfiguracion, importarCorreo, verBorradores, verPendientes, verSalida } = Object.assign(ctx, crearBandejas(ctx));
  const { verContactos, verFiltros, verFirmas } = Object.assign(ctx, crearPaneles(ctx));
  const { redactar } = Object.assign(ctx, crearRedaccion(ctx));

  // ------------------------------------------------------------------ Atajos y arranque

  raiz.addEventListener('keydown', e => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const t = e.target;
    if (t.closest?.('input, textarea, select, [contenteditable="true"]')) return;
    if (raiz.querySelector('.co-velo')) return;
    const k = e.key;
    if (k === 'c') { e.preventDefault(); redactar(); }
    else if (k === '/') { e.preventDefault(); ui?.buscar.focus(); }
    else if (k === 'r' && C.mensaje) { e.preventDefault(); redactar({ respuesta: C.mensaje }); }
    else if (k === 'u' && C.mensaje) { e.preventDefault(); alternarMarca('leido', !visto(C.mensaje.flags)); }
    else if (k === 's' && C.mensaje) { e.preventDefault(); alternarMarca('estrella', !marcado(C.mensaje.flags)); }
    else if (k === 'e' && C.mensaje) { e.preventDefault(); archivar(); }
    else if (k === 'Delete' && C.mensaje) { e.preventDefault(); eliminar(); }
    else if (k === 'Escape') {
      C.leyendo = false; C.sel = null; C.mensaje = null; C.mensajeRuta = null; C.mensajeCarpetas = [];
      raiz.classList.remove('leyendo');
      pintarLista(); pintarLector();
    } else if (k === 'ArrowDown' || k === 'ArrowUp') {
      if (!C.mensajes.length) return;
      e.preventDefault();
      const i = C.mensajes.findIndex(m => m.uid === C.sel);
      const siguiente = Math.min(C.mensajes.length - 1, Math.max(0, (i < 0 ? -1 : i) + (k === 'ArrowDown' ? 1 : -1)));
      abrirMensaje(C.mensajes[siguiente]);
    }
  });

  async function iniciar() {
    try {
      C.estado = await api('/api/correo/estado');
      if (!C.estado.configurada) { pintarConfig(null); return; }
      normalizarCuenta();
      if (!ui || !raiz.querySelector('.co-cuerpo')) { ui = null; construirPrincipal(); }
      pintarCuenta();
      pintarAtencion();
      await cargarCarpetas();
      await cargarMensajes();
      if (C.estado.sincronizando) barra('Hay una sincronización en curso…');
    } catch (e) {
      if (ui) barra(e.message, true);
      else raiz.replaceChildren(h('p', { class: 'co-vacio', texto: e.message }));
    }
  }

  await iniciar();

  return {
    mostrar() {
      if (!ui) return;
      cargarCarpetas().then(cargarMensajes).catch(e => barra(e.message, true));
    },
    ocultar() {
      for (const d of raiz.querySelectorAll('details[open]')) d.open = false;
    },
  };
}
