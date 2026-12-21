// Correo — Borradores, cola de salida, cambios pendientes, importar correo y copia de seguridad de la configuración.
// Lo que esta sección necesita de la ventana (estado, diálogos y lo que definen las otras secciones) llega en `ctx`.
import { api } from '../../../api.js';
import { h, hace } from '../../../dom.js';
import { elegirRutas } from '../../../dialogo-archivos.js';
import { leerArchivo } from './formato.js';

export function crearBandejas(ctx) {
  // ------------------------------------------------------------------ Borradores e historial

  async function verBorradores() {
    let borradores = [];
    try {
      const respuestas = await Promise.all(ctx.cuentasParaListas().map(id =>
        api('/api/correo/borradores', { params: { cuenta: id } }).catch(() => ({ borradores: [] }))));
      borradores = respuestas.flatMap(d => d.borradores || []);
    } catch (e) { await ctx.aviso('No se pudieron leer los borradores', e.message); return; }
    if (!borradores.length) { await ctx.aviso('Borradores', 'No hay borradores guardados.'); return; }
    const opciones = borradores.map(b => {
      const radio = h('input', { type: 'radio', name: 'co-borrador', value: b.id });
      return { b, radio };
    });
    const cuerpo = h('div', { class: 'co-lista-modal' }, opciones.map(({ b, radio }) => h('label', { class: 'co-opcion' },
      radio,
      h('span', {}, h('strong', { texto: b.asunto || '(sin asunto)' }),
        h('small', { texto: `${b.para || '(sin destinatario)'} · ${hace(Date.now() - (b.actualizado || 0))}` })))));
    opciones[0].radio.checked = true;
    const r = await ctx.modal({
      titulo: 'Borradores', cuerpoNodo: cuerpo, ancho: 560,
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Abrir', valor: 'abrir', principal: true }],
    });
    if (r !== 'abrir') return;
    const elegido = opciones.find(o => o.radio.checked);
    if (elegido) ctx.redactar({ borrador: elegido.b });
  }

  async function verSalida() {
    const lista = h('div', { class: 'co-lista-modal' });
    const estados = {
      pendiente: 'En cola de salida', enviando: 'Enviando…', enviado: 'Enviado',
      sin_confirmar: 'Sin confirmar', fallido: 'Falló',
    };
    const accion = async (s, nombre, datos = {}) => {
      try {
        await api(`/api/correo/salida/${nombre}`, {
          metodo: 'POST', json: { cuenta: s.cuenta || ctx.C.cuenta, id: s.id, ...datos },
        });
        await recargar();
        ctx.actualizarEstado();
        ctx.barra('Historial de envíos actualizado.');
      } catch (e) { await ctx.aviso('No se pudo completar la acción', e.message); }
    };
    const recargar = async () => {
      let salida = [];
      try {
        const respuestas = await Promise.all(ctx.cuentasParaListas().map(id =>
          api('/api/correo/salida', { params: { cuenta: id } }).catch(() => ({ salida: [] }))));
        salida = respuestas.flatMap(d => d.salida || []).sort((a, b) => (b.actualizado || 0) - (a.actualizado || 0));
      } catch (e) { await ctx.aviso('No se pudo leer el historial', e.message); return; }
      const filas = salida.map(s => {
        const botones = [];
        if (s.estado === 'pendiente' || s.estado === 'fallido') {
          botones.push(h('button', {
            type: 'button', class: 'co-btn', texto: 'Reintentar',
            onclick: () => accion(s, 'reintentar'),
          }));
        }
        if (s.estado === 'sin_confirmar') {
          botones.push(h('button', {
            type: 'button', class: 'co-btn', texto: 'Revisado: reenviar',
            onclick: async () => {
              const r = await ctx.confirmar('Reenviar un mensaje sin confirmar',
                'Comprueba antes la carpeta Enviados: si el mensaje ya salió, reenviarlo lo duplicará.',
                [{ texto: 'Cancelar', valor: null }, { texto: 'Reenviar', valor: 'si', peligro: true }]);
              if (r === 'si') await accion(s, 'reintentar', { forzar: true });
            },
          }));
        }
        if (s.estado !== 'enviado' && s.estado !== 'enviando') {
          botones.push(h('button', {
            type: 'button', class: 'co-btn', texto: 'Quitar',
            onclick: async () => {
              const r = await ctx.confirmar('Quitar del historial', 'Se borrará el registro local de este envío.',
                [{ texto: 'Cancelar', valor: null }, { texto: 'Quitar', valor: 'si', peligro: true }]);
              if (r === 'si') await accion(s, 'descartar');
            },
          }));
        }
        const nombreCuenta = ctx.unificado() ? ((ctx.C.estado?.cuentas || []).find(c => c.id === s.cuenta)?.nombre || s.cuenta || '') : '';
        return h('div', { class: 'co-opcion' },
          h('span', {}, h('strong', { texto: s.asunto || '(sin asunto)' }),
            h('small', { texto: `${nombreCuenta ? nombreCuenta + ' · ' : ''}${estados[s.estado] || s.estado} · ${s.para || '(sin destinatario)'} · ${hace(Date.now() - (s.actualizado || 0))}${s.intentos ? ` · ${s.intentos} intentos` : ''}` }),
            s.error ? h('small', { texto: s.error }) : null),
          botones.length ? h('span', { class: 'co-opcion-acciones' }, ...botones) : null);
      });
      lista.replaceChildren(...(filas.length ? filas : [
        h('p', { class: 'ed-modal-texto', texto: 'Todavía no se envió ningún mensaje desde este equipo.' }),
      ]));
    };
    await recargar();
    await ctx.modal({ titulo: 'Historial de envíos', cuerpoNodo: lista, ancho: 680, botones: [{ texto: 'Cerrar', valor: 1, principal: true }] });
  }

  async function verPendientes() {
    let pendientes = [];
    try {
      const respuestas = await Promise.all(ctx.cuentasParaListas().map(id =>
        api('/api/correo/pendientes', { params: { cuenta: id } }).catch(() => ({ pendientes: [] }))));
      pendientes = respuestas.flatMap(d => d.pendientes || []);
    } catch (e) { await ctx.aviso('No se pudieron leer los cambios pendientes', e.message); return; }
    const nombres = { marcar: 'Cambio de marca', mover: 'Movimiento de carpeta' };
    const cuerpo = pendientes.length
      ? h('div', { class: 'co-lista-modal' }, pendientes.map(p => h('div', { class: 'co-opcion' },
        h('span', {}, h('strong', { texto: nombres[p.clase] || p.clase }),
          h('small', { texto: `${ctx.unificado() ? ((ctx.C.estado?.cuentas || []).find(c => c.id === p.cuenta)?.nombre || p.cuenta || '') + ' · ' : ''}${p.carpeta} · mensaje ${p.uid} · ${hace(Date.now() - (p.creado || 0))}` }),
          p.error ? h('small', { texto: p.error }) : null))))
      : h('p', { class: 'ed-modal-texto', texto: 'No hay cambios esperando al servidor. Se aplicarán al reconectar.' });
    await ctx.modal({ titulo: 'Cambios pendientes', cuerpoNodo: cuerpo, ancho: 560, botones: [{ texto: 'Cerrar', valor: 1, principal: true }] });
  }

  async function borrarCuenta(id = ctx.cuentaActual()?.id) {
    const c = (ctx.C.estado?.cuentas || []).find(x => x.id === id);
    if (!c) return;
    const r = await ctx.confirmar('Borrar la cuenta',
      `Se quitará «${c.email}» de este equipo y se borrará la copia local de sus mensajes. En el servidor no se borra nada.`,
      [{ texto: 'Cancelar', valor: null }, { texto: 'Borrar', valor: 'si', peligro: true }]);
    if (r !== 'si') return;
    try {
      await api('/api/correo/borrar', { metodo: 'POST', json: { id: c.id } });
      ctx.C.cuenta = ''; ctx.C.carpetas = []; ctx.C.mensajes = []; ctx.C.sel = null; ctx.C.mensaje = null;
      ctx.C.mensajeRuta = null; ctx.C.mensajeCarpetas = [];
      await ctx.iniciar();
    } catch (e) { await ctx.aviso('No se pudo borrar la cuenta', e.message); }
  }

  // ------------------------------------------------------------------ Archivo local e importación

  async function importarCorreo() {
    const cuentas = ctx.C.estado?.cuentas || [];
    if (!cuentas.length) { await ctx.aviso('Sin cuentas', 'Configura una cuenta antes de importar mensajes.'); return; }
    const id = await ctx.cuentaPara('Importar mensajes', '¿En qué cuenta se guardan los mensajes importados?');
    if (!id) return;
    const entrada = h('input', {
      type: 'file', multiple: true, class: 'co-oculto', accept: '.eml,.mbox,message/rfc822',
    });
    entrada.addEventListener('change', async e => {
      const archivos = [...e.target.files];
      e.target.value = '';
      if (!archivos.length) return;
      try {
        const datos = await Promise.all(archivos.map(leerArchivo));
        const r = await api('/api/correo/importar', {
          metodo: 'POST', json: { cuenta: id, archivos: datos.map(d => ({ nombre: d.nombre, datos: d.datos })) },
        });
        await ctx.aviso('Importación terminada', `${r.importados} mensaje${r.importados === 1 ? '' : 's'} guardados en la carpeta «${r.carpeta}» de ${cuentas.find(c => c.id === id)?.email || id}.`);
        if (!ctx.unificado() && id === ctx.C.cuenta) await ctx.cargarCarpetas();
      } catch (error) { await ctx.aviso('No se pudo importar', error.message); }
    });
    entrada.click();
  }

  // ------------------------------------------------------------------ Copia de seguridad de la configuración

  async function exportarConfiguracion() {
    try {
      const r = await api('/api/correo/config/exportar', { metodo: 'POST', json: {} });
      const ver = await ctx.confirmar('Configuración exportada',
        `Se guardaron ${r.cuentas} cuenta(s), ${r.contactos} contacto(s) y ${r.filtros} regla(s) en ${r.ruta}. ` +
        `El archivo incluye ${r.secretos} secreto(s) sin cifrar: guárdalo en un lugar privado.`,
        [{ texto: 'Cerrar', valor: null }, { texto: 'Mostrar en Archivos', valor: 'ver', principal: true }]);
      if (ver === 'ver') document.dispatchEvent(new CustomEvent('solh:ubicar-archivos', { detail: r.ruta }));
    } catch (error) { await ctx.aviso('No se pudo exportar la configuración', error.message); }
  }

  async function importarThunderbird() {
    const ruta = h('input', { type: 'text', class: 'co-campo', spellcheck: 'false',
      placeholder: 'Elige la carpeta o escribe la ruta de un ZIP' });
    const elegir = h('button', { type: 'button', class: 'aj-boton', texto: 'Elegir carpeta…', onclick: async () => {
      const [carpeta] = await elegirRutas({ modo: 'carpeta', titulo: 'Carpeta del perfil de Thunderbird', inicial: ruta.value.trim() }) ?? [];
      if (carpeta) ruta.value = carpeta;
    } });
    const accion = await ctx.modal({
      titulo: 'Importar configuración de Thunderbird',
      cuerpoNodo: h('div', {},
        h('div', { class: 'co-campo-caja' }, h('span', { texto: 'Carpeta del perfil (también sirve .thunderbird) o ZIP' }),
          h('div', { class: 'co-ruta-fila' }, ruta, elegir)),
        h('p', { class: 'ed-modal-texto', texto: 'Añade cuentas IMAP compatibles y contactos. Conserva la configuración existente. Algunas cuentas pueden requerir una contraseña o volver a autorizar el acceso.' })),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Importar', valor: 'importar', principal: true }],
    });
    if (accion !== 'importar' || !ruta.value.trim()) return;
    try {
      const pedir = pop3 => api('/api/correo/config/thunderbird', { metodo: 'POST', json: { ruta: ruta.value.trim(), pop3 } });
      let r = await pedir('');
      const pop3 = r.pregunta === 'pop3' ? r.cuentas : [];
      if (pop3.length) {
        const eleccion = await ctx.confirmar('Cuentas POP3',
          `Estas cuentas usan POP3, que SOLH Correo no admite:\n${pop3.map(c => `• ${c}`).join('\n')}\n\n` +
          '¿Querés agregarlas como cuentas IMAP? El servidor debe tener IMAP activo. Los mensajes que Thunderbird ya descargó quedan solo en Thunderbird.',
          [{ texto: 'Cancelar importación', valor: null }, { texto: 'Dejarlas en Thunderbird', valor: 'omitir' },
            { texto: 'Agregar como IMAP', valor: 'imap', principal: true }]);
        if (!eleccion) return;
        r = await pedir(eleccion);
      }
      const omitidas = r.omitidas.map(c => `• ${c.email || 'Cuenta sin dirección'} (${c.motivo})`).join('\n');
      const claves = r.secretos ? ` Se guardaron ${r.secretos} contraseña(s) cifradas.` : '';
      const oauth = r.oauth ? ` ${r.oauth} cuenta(s) necesitan configurar OAuth 2. El identificador de aplicación de Thunderbird no se puede reutilizar; hay que registrar una aplicación con el proveedor.` : '';
      await ctx.aviso('Configuración de Thunderbird importada',
        `Se añadieron ${r.cuentas} cuenta(s) y ${r.contactos} contacto(s).${claves}${oauth}${omitidas ? '\n\nCuentas omitidas:\n' + omitidas : ''}`);
      await ctx.iniciar();
      const pendiente = (r.oauth_pendientes || []).map(email =>
        (ctx.C.estado?.cuentas || []).find(c => c.email.toLowerCase() === email.toLowerCase())).find(Boolean);
      if (pendiente) ctx.pintarConfig(pendiente, true);
    } catch (error) { await ctx.aviso('No se pudo importar Thunderbird', error.message); }
  }

  async function importarConfiguracion() {
    const origen = await ctx.confirmar('Importar configuración', '¿De dónde viene el respaldo?',
      [{ texto: 'Cancelar', valor: null }, { texto: 'Thunderbird', valor: 'thunderbird' },
        { texto: 'SOLH Correo (JSON)', valor: 'solh', principal: true }]);
    if (origen === 'thunderbird') return importarThunderbird();
    if (origen !== 'solh') return;

    const entrada = h('input', { type: 'file', class: 'co-oculto', accept: '.json,application/json' });
    entrada.addEventListener('change', async e => {
      const archivos = [...e.target.files];
      e.target.value = '';
      if (!archivos.length) return;
      let copia;
      try {
        const binario = atob((await leerArchivo(archivos[0])).datos);
        const texto = new TextDecoder().decode(Uint8Array.from(binario, c => c.charCodeAt(0)));
        copia = JSON.parse(texto);
      } catch { await ctx.aviso('No se pudo leer la copia', 'El archivo elegido no es un JSON válido.'); return; }
      const avisoSecretos = copia?.secretos === true
        ? `«${archivos[0].name}» incluye contraseñas y tokens de acceso sin cifrar. Al importar se guardarán cifrados en este equipo. Importa solo copias de confianza.`
        : `«${archivos[0].name}» no incluye contraseñas ni tokens: habrá que volver a escribir la clave o autorizar cada cuenta.`;
      const permitir = await ctx.confirmar('Importar configuración', avisoSecretos,
        [{ texto: 'Cancelar', valor: null }, { texto: 'Continuar', valor: 'ok', principal: true }]);
      if (permitir !== 'ok') return;
      const modo = await ctx.modal({
        titulo: 'Cómo importar',
        cuerpoNodo: h('div', {}, h('p', { class: 'ed-modal-texto', texto:
          'Fusionar actualiza lo que coincide y conserva el resto. Reemplazar borra antes todas las cuentas, contactos y reglas de correo de este equipo.' })),
        botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Fusionar', valor: 'fusionar' },
          { texto: 'Reemplazar', valor: 'reemplazar', peligro: true }],
      });
      if (!modo) return;
      if (modo === 'reemplazar') {
        const confirmarReemplazo = await ctx.confirmar('Reemplazar configuración',
          'Se borrarán todas las cuentas, contactos y reglas de correo de este equipo. Esta acción no se puede deshacer.',
          [{ texto: 'Cancelar', valor: null }, { texto: 'Reemplazar', valor: 'ok', peligro: true }]);
        if (confirmarReemplazo !== 'ok') return;
      }
      try {
        const r = await api('/api/correo/config/importar', { metodo: 'POST', json: { config: copia, modo } });
        await ctx.aviso('Configuración importada',
          `${r.cuentas} cuenta(s), ${r.contactos} contacto(s) y ${r.filtros} regla(s) importadas. ${r.secretos} secreto(s) guardados cifrados.`);
        await ctx.iniciar();
      } catch (error) { await ctx.aviso('No se pudo importar la configuración', error.message); }
    });
    entrada.click();
  }

  return { borrarCuenta, exportarConfiguracion, importarConfiguracion, importarCorreo, verBorradores, verPendientes, verSalida };
}
