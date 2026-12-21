// Correo — Lectura de un mensaje: marco aislado, enlaces, acciones (marcar, mover, archivar, eliminar) y adjuntos.
// Lo que esta sección necesita de la ventana (estado, diálogos y lo que definen las otras secciones) llega en `ctx`.
import { api } from '../../../api.js';
import { bytes, h, ico } from '../../../dom.js';
import { correoDe, fmtCompleta, iconoCarpeta, marcado, nombreDe, visto } from './formato.js';

export function crearLectura(ctx) {
  // ------------------------------------------------------------------ Lectura

  async function abrirMensaje(fila) {
    const uid = fila.uid;
    const cuenta = fila.cuenta || ctx.C.cuenta;
    const carpeta = fila.carpeta || ctx.C.carpeta;
    ctx.C.sel = uid;
    ctx.C.mensaje = null;
    ctx.C.mensajeRuta = { cuenta, carpeta };
    ctx.C.mostrarImagenes = false;
    ctx.C.leyendo = true;
    ctx.raiz.classList.add('leyendo');
    ctx.pintarLista();
    pintarLector();
    try {
      const m = await api('/api/correo/mensaje', { params: { cuenta, carpeta, uid: String(uid), marcar: '1' } });
      if (ctx.C.sel !== uid || ctx.C.mensajeRuta?.cuenta !== cuenta) return;
      ctx.C.mensaje = m;
      if (ctx.unificado()) {
        try { ctx.C.mensajeCarpetas = await carpetasDe(cuenta); } catch { ctx.C.mensajeCarpetas = []; }
      }
      const destino = ctx.C.mensajes.find(x => x.uid === uid && (!ctx.unificado() || x.cuenta === cuenta));
      if (destino) destino.flags = m.flags;
      ctx.pintarLista();
      pintarLector();
      if (m.aviso) ctx.barra(m.aviso, true);
      if (!ctx.unificado()) ctx.cargarCarpetas().catch(() => {});
    } catch (e) {
      if (ctx.C.sel === uid) pintarLector(null, e.message);
    }
  }

  function conImagenes(html) {
    return String(html || '').replace(/<img\b[^>]*>/g, etiqueta => etiqueta.replace(' data-src=', ' src='));
  }

  function marcoDe(mensaje) {
    const marco = h('iframe', {
      class: 'co-marco', sandbox: 'allow-same-origin', referrerpolicy: 'no-referrer',
      title: 'Contenido del mensaje', src: 'about:blank',
    });
    marco.srcdoc = mensaje.html ? (ctx.C.mostrarImagenes ? conImagenes(mensaje.html) : mensaje.html) : '';
    marco.addEventListener('load', () => {
      const doc = marco.contentDocument;
      if (!doc) return;
      doc.addEventListener('click', e => {
        const enlace = e.target.closest?.('a');
        if (!enlace) return;
        e.preventDefault();
        const href = enlace.getAttribute('href') || '';
        if (/^mailto:/i.test(href)) {
          ctx.redactar({ para: href.slice(7).split('?')[0] });
        } else if (/^https?:/i.test(href)) {
          abrirEnlace(href);
        }
      });
    });
    return marco;
  }

  // El Navegador SOLH es una ventana del shell: se le pide la dirección con un evento y el shell lo abre (o lo trae) con la dirección en una pestaña nueva.
  async function abrirEnNavegador(url) {
    if (!/^https?:\/\//i.test(url)) throw new Error('Solo se abren direcciones http o https.');
    document.dispatchEvent(new CustomEvent('solh:abrir-url', { detail: { url } }));
  }

  async function abrirEnlace(url) {
    const r = await ctx.confirmar('Abrir enlace',
      `${url}\n\nSe abrirá en el navegador del escritorio. El remitente no sabrá que lo abriste desde aquí.`,
      [{ texto: 'Cancelar', valor: null }, { texto: 'Abrir', valor: 'si', principal: true }]);
    if (r !== 'si') return;
    try { await abrirEnNavegador(url); }
    catch (e) { await ctx.aviso('No se pudo abrir', e.message); }
  }

  // OAuth necesita el navegador del kiosco: allí el proveedor pide permiso y vuelve a solhd.
  async function abrirOAuth(url) { await abrirEnNavegador(url); }

  async function reautorizar(c) {
    if (!c) return;
    if (c.auth === 'oauth2' && !c.oauth?.cliente) {
      await ctx.aviso('Falta configurar OAuth 2',
        `Para autorizar ${c.email}, hace falta el identificador de aplicación OAuth del proveedor. Se abrirá la configuración de la cuenta para completar ese dato y volver a autorizar.`);
      ctx.pintarConfig(c, true);
      return;
    }
    const r = await ctx.confirmar('Reautorizar cuenta',
      `El acceso de «${c.email}» caducó o faltan permisos. Se abrirá el navegador para autorizarla de nuevo.`,
      [{ texto: 'Cancelar', valor: null }, { texto: 'Continuar', valor: 'si', principal: true }]);
    if (r !== 'si') return;
    try {
      const d = await api('/api/correo/oauth/iniciar', { metodo: 'POST', json: { cuenta: c.id } });
      if (d.simulado) {
        await api('/api/correo/oauth/callback', { params: { code: 'demo', state: d.estado } });
        await ctx.actualizarEstado();
        ctx.barra('Cuenta reautorizada en modo de prueba.');
      } else {
        await abrirOAuth(d.url);
        ctx.barra('Autorización iniciada. Cuando termines, vuelve a SOLH.');
      }
    } catch (e) { await ctx.aviso('No se pudo reautorizar', e.message); }
  }

  function pintarLector(mensaje = ctx.C.mensaje, error = '') {
    if (!ctx.ui) return;
    if (!ctx.C.sel) {
      ctx.ui.lector.replaceChildren(h('p', { class: 'co-vacio', texto: 'Elige un mensaje para leerlo.' }));
      return;
    }
    if (!mensaje) {
      ctx.ui.lector.replaceChildren(h('p', { class: 'co-vacio', texto: error || 'Cargando el mensaje…' }));
      return;
    }
    const m = mensaje;
    const accion = (icono, texto, onclick, extra = {}) => h('button', {
      type: 'button', class: 'co-btn', title: texto, onclick, ...extra,
    }, ico(icono), h('span', { texto }));

    const volver = h('button', {
      type: 'button', class: 'co-btn', title: 'Volver a la lista',
      onclick: () => { ctx.C.leyendo = false; ctx.C.sel = null; ctx.C.mensaje = null; ctx.raiz.classList.remove('leyendo'); ctx.pintarLista(); pintarLector(); },
    }, ico('atras'), h('span', { texto: 'Volver' }));

    const estrella = accion('estrella', marcado(m.flags) ? 'Quitar marca' : 'Marcar', () => alternarMarca('estrella', !marcado(m.flags)), { 'aria-pressed': String(marcado(m.flags)) });
    const leido = accion('ok-marca', visto(m.flags) ? 'Marcar sin leer' : 'Marcar leído', () => alternarMarca('leido', !visto(m.flags)));
    const responder = accion('responder', 'Responder', () => ctx.redactar({ respuesta: m }));
    const calendarioBtn = accion('calendario', 'Crear evento', () => ctx.crearEventoDesdeMensaje(m));
    const archivarBtn = accion('archivar', 'Archivar', archivar);
    const guardarLocalBtn = accion('archivar', 'Guardar copia local', guardarLocal);
    const exportarBtn = accion('adjunto', 'Exportar EML', () => exportarMensaje('eml'));
    const borrarBtn = accion('papelera', 'Eliminar', eliminar);
    const listaCarpetas = ctx.unificado() ? (ctx.C.mensajeCarpetas || []) : ctx.C.carpetas;
    const menuMover = h('details', { class: 'co-menu' },
      h('summary', { class: 'co-btn', title: 'Mover a otra carpeta' }, ico('carpeta'), h('span', { texto: 'Mover' }), ico('chevron')),
      h('div', { class: 'co-menu-abajo' },
        listaCarpetas.filter(c => c.nombre !== (ctx.C.mensaje?.carpeta || ctx.C.carpeta)).map(c => h('button', {
          type: 'button', class: 'co-menu-item', role: 'menuitem',
          onclick: () => { menuMover.open = false; moverA(c.nombre); },
        }, ico(iconoCarpeta(c)), h('span', { texto: c.nombre })))));

    const acciones = h('div', { class: 'co-acciones' },
      ctx.C.leyendo ? volver : null, responder, calendarioBtn, estrella, leido, menuMover, archivarBtn,
      guardarLocalBtn, exportarBtn, borrarBtn);

    const avisoNodo = m.aviso || m.imagenes > 0
      ? h('p', { class: 'co-aviso' },
        m.aviso ? h('span', { texto: m.aviso }) : null,
        m.aviso ? null : h('span', { texto: 'Se bloquearon las imágenes remotas para no avisar al remitente. ' }),
        !m.aviso && m.imagenes > 0 ? h('button', {
          type: 'button', class: 'co-btn', style: 'height:24px;margin-left:8px',
          texto: ctx.C.mostrarImagenes ? 'Ocultar imágenes' : 'Mostrar imágenes',
          onclick: () => { ctx.C.mostrarImagenes = !ctx.C.mostrarImagenes; pintarLector(); },
        }) : null)
      : null;

    const cuerpoMensaje = m.html
      ? h('div', { class: 'co-marco-caja' }, marcoDe(m))
      : h('div', { class: 'co-marco-caja' }, h('pre', { class: 'co-texto-plano', texto: m.texto || '(Este mensaje no tiene contenido de texto.)' }));

    const adjuntos = (m.adjuntos || []).length
      ? h('div', { class: 'co-adjuntos', 'aria-label': 'Adjuntos' }, m.adjuntos.map(a => h('span', { class: 'co-adjunto' },
        ico('adjunto'),
        h('span', { class: 'co-adjunto-nombre', texto: a.nombre || 'adjunto' }),
        h('small', { texto: bytes(a.tamano) }),
        h('button', { type: 'button', texto: 'Abrir', onclick: () => guardarAdjunto(a, true) }),
        h('button', { type: 'button', texto: 'Guardar', onclick: () => guardarAdjunto(a, false) }))))
      : null;

    // `replaceChildren` convierte un `null` en el texto «null»: se quitan los que no hay.
    ctx.ui.lector.replaceChildren(...[
      h('header', { class: 'co-lector-cabecera' },
        h('div', { class: 'co-lector-titulo' }, ico('correo'), h('h2', { texto: m.asunto || '(sin asunto)' })),
        h('p', { class: 'co-lector-datos' },
          h('b', { texto: nombreDe(m.de) }),
          ` · ${correoDe(m.de)}`,
          h('br'),
          h('span', { texto: fmtCompleta(m.fecha) }),
          m.para ? h('span', { texto: ` · Para: ${m.para}` }) : null,
          m.cc ? h('span', { texto: ` · CC: ${m.cc}` }) : null),
        acciones),
      avisoNodo,
      cuerpoMensaje,
      adjuntos].filter(Boolean));
  }

  async function alternarMarca(campo, valor) {
    if (!ctx.C.mensaje) return;
    const { cuenta, carpeta } = ctx.origenMensaje();
    try {
      const r = await api('/api/correo/marcar', {
        metodo: 'POST',
        json: { cuenta, carpeta, uid: ctx.C.sel, [campo]: valor },
      });
      ctx.C.mensaje.flags = r.flags;
      const fila = ctx.C.mensajes.find(x => x.uid === ctx.C.sel && (!ctx.unificado() || x.cuenta === cuenta));
      if (fila) fila.flags = r.flags;
      ctx.pintarLista();
      pintarLector();
      if (r.aviso) ctx.barra(r.aviso, true);
      if (!ctx.unificado()) ctx.cargarCarpetas().catch(() => {});
      if (r.pendiente) ctx.actualizarEstado();
    } catch (e) { ctx.barra(e.message, true); }
  }

  async function moverA(destino) {
    if (!ctx.C.mensaje || !destino) return;
    const { cuenta, carpeta } = ctx.origenMensaje();
    try {
      const r = await api('/api/correo/mover', {
        metodo: 'POST',
        json: { cuenta, carpeta, uid: ctx.C.sel, destino },
      });
      ctx.barra(r.aviso || `Mensaje movido a «${destino}».`);
      ctx.C.sel = null; ctx.C.mensaje = null; ctx.C.mensajeRuta = null; ctx.C.leyendo = false;
      ctx.raiz.classList.remove('leyendo');
      await ctx.cargarMensajes();
      await ctx.cargarCarpetas();
      pintarLector();
      if (r.pendiente) ctx.actualizarEstado();
    } catch (e) { await ctx.aviso('No se pudo mover', e.message); }
  }

  // En la bandeja unificada las carpetas son las de la cuenta del mensaje abierto, que pueden diferir
  // de la cuenta «actual». Se consultan a pedido para no cargarlas todas al entrar.
  async function carpetasDe(cuenta) {
    if (!ctx.unificado() || cuenta === ctx.C.cuenta) return ctx.C.carpetas;
    const d = await api('/api/correo/carpetas', { params: { cuenta } });
    return d.carpetas || [];
  }

  async function archivar() {
    if (!ctx.C.mensaje) return;
    const { cuenta } = ctx.origenMensaje();
    const lista = await carpetasDe(cuenta);
    let destino = lista.find(c => (c.flags || '').toLowerCase().includes('\\archive'));
    if (!destino) {
      try {
        await api('/api/correo/carpeta/crear', { metodo: 'POST', params: { cuenta }, json: { nombre: 'Archivo' } });
        destino = { nombre: 'Archivo' };
      } catch (e) {
        await ctx.aviso('No se pudo archivar', `No hay una carpeta de archivo y no se pudo crear «Archivo»: ${e.message}`);
        return;
      }
    }
    await moverA(destino.nombre);
  }

  async function eliminar() {
    if (!ctx.C.mensaje) return;
    const { cuenta } = ctx.origenMensaje();
    const lista = await carpetasDe(cuenta);
    let destino = lista.find(c => (c.flags || '').toLowerCase().includes('\\trash'));
    if (!destino) {
      try {
        await api('/api/correo/carpeta/crear', { metodo: 'POST', params: { cuenta }, json: { nombre: 'Papelera' } });
        destino = { nombre: 'Papelera' };
      } catch (e) {
        await ctx.aviso('No se pudo eliminar', `No hay carpeta de papelera y no se pudo crear «Papelera»: ${e.message}`);
        return;
      }
    }
    const r = await ctx.confirmar('Eliminar el mensaje', 'El mensaje se moverá a la papelera del servidor.', [
      { texto: 'Cancelar', valor: null }, { texto: 'Eliminar', valor: 'si', peligro: true },
    ]);
    if (r === 'si') await moverA(destino.nombre);
  }

  async function guardarAdjunto(adjunto, abrir) {
    const { cuenta, carpeta } = ctx.origenMensaje();
    try {
      const r = await api(`/api/correo/adjunto/${abrir ? 'abrir' : 'guardar'}`, {
        metodo: 'POST',
        json: { cuenta, carpeta, uid: ctx.C.sel, indice: adjunto.indice },
      });
      if (!abrir) ctx.barra(`Guardado en ${r.ruta}`);
    } catch (e) { await ctx.aviso(abrir ? 'No se pudo abrir' : 'No se pudo guardar', e.message); }
  }

  async function guardarLocal() {
    const { cuenta, carpeta } = ctx.origenMensaje();
    try {
      const r = await api('/api/correo/archivo/guardar', { metodo: 'POST', json: { cuenta, carpeta, uid: ctx.C.sel } });
      ctx.barra(`Copia guardada en la carpeta «${r.carpeta}» de este equipo.`);
    } catch (e) { await ctx.aviso('No se pudo guardar la copia', e.message); }
  }

  async function exportarMensaje(formato) {
    const { cuenta, carpeta } = ctx.origenMensaje();
    try {
      const r = await api('/api/correo/exportar', {
        metodo: 'POST', json: { cuenta, carpeta, uids: [ctx.C.sel], formato, asunto: ctx.C.mensaje?.asunto || '' },
      });
      ctx.barra(`Mensaje exportado a ${r.ruta}.`);
    } catch (e) { await ctx.aviso('No se pudo exportar', e.message); }
  }

  return { abrirEnNavegador, abrirEnlace, abrirMensaje, abrirOAuth, alternarMarca, archivar, carpetasDe, conImagenes, eliminar, exportarMensaje, guardarAdjunto, guardarLocal, marcoDe, moverA, pintarLector, reautorizar };
}
