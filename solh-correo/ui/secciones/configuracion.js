// Correo — Configuración de una cuenta: datos, servidores, firma y acceso (contraseña u OAuth 2).
// Lo que esta sección necesita de la ventana (estado, diálogos y lo que definen las otras secciones) llega en `ctx`.
import { api } from '../../../api.js';
import { h } from '../../../dom.js';
import { SERVIDORES, TLS } from './formato.js';

export function crearConfiguracion(ctx) {
  // ------------------------------------------------------------------ Configuración de cuenta

  function pintarConfig(cuenta, enfocarOAuth = false) {
    ctx.ui = null;
    const c = cuenta || {
      nombre: '', email: '', usuario: '', firma: '', tiene_clave: false,
      imap: { host: '', puerto: 993, tls: 'implicito' },
      smtp: { host: '', puerto: 465, tls: 'implicito' },
    };
    const campo = (etiqueta, valor, tipo = 'text', extra = {}) => {
      const entrada = h('input', { class: 'co-campo', type: tipo, value: valor ?? '', spellcheck: 'false', autocomplete: 'off', ...extra });
      return { caja: h('label', { class: 'co-campo-caja' }, h('span', { texto: etiqueta }), entrada), entrada };
    };
    const selector = (etiqueta, valor) => {
      const sel = h('select', { class: 'co-campo' }, TLS.map(([v, t]) => h('option', { value: v, selected: v === valor }, t)));
      return { caja: h('label', { class: 'co-campo-caja' }, h('span', { texto: etiqueta }), sel), entrada: sel };
    };
    const nombre = campo('Nombre para mostrar', c.nombre, 'text', { placeholder: 'Ada Lovelace' });
    const email = campo('Dirección de correo', c.email, 'email', { placeholder: 'ada@ejemplo.com', autocomplete: 'email' });
    const usuario = campo('Usuario (si es distinto del correo)', c.usuario, 'text', { autocomplete: 'username' });
    const clave = campo('Contraseña o contraseña de aplicación',
      '', 'password', { autocomplete: 'current-password', placeholder: c.tiene_clave ? '•••••••• (guardada)' : '' });
    const guardarClave = h('input', { type: 'checkbox', checked: true });
    const imapHost = campo('Servidor IMAP', c.imap.host, 'text', { placeholder: 'imap.ejemplo.com' });
    const imapPuerto = campo('Puerto IMAP', c.imap.puerto, 'number', { min: '1', max: '65535' });
    const imapTls = selector('Seguridad IMAP', c.imap.tls);
    const smtpHost = campo('Servidor SMTP', c.smtp.host, 'text', { placeholder: 'smtp.ejemplo.com' });
    const smtpPuerto = campo('Puerto SMTP', c.smtp.puerto, 'number', { min: '1', max: '65535' });
    const smtpTls = selector('Seguridad SMTP', c.smtp.tls);
    const firma = h('textarea', { class: 'co-campo', rows: '3', spellcheck: 'true', placeholder: 'Texto que se añade al empezar un mensaje.' });
    firma.value = c.firma || '';

    // OAuth 2 con PKCE: las direcciones son públicas; el secreto de aplicación, si el proveedor lo
    // exige, se envía solo una vez y queda cifrado junto a los tokens en el equipo.
    const o = c.oauth || {};
    const tipoAuth = selector('Método de acceso', c.auth === 'oauth2' ? 'oauth2' : 'password');
    tipoAuth.entrada.replaceChildren(
      h('option', { value: 'password' }, 'Contraseña o contraseña de aplicación'),
      h('option', { value: 'oauth2' }, 'OAuth 2 (el navegador pedirá permiso)'));
    tipoAuth.entrada.value = c.auth === 'oauth2' ? 'oauth2' : 'password';
    const oauthNombre = campo('Nombre del proveedor', o.nombre || '', 'text', { placeholder: 'Gmail' });
    const oauthAutorizar = campo('Dirección de autorización (HTTPS)', o.autorizar || '', 'text', { placeholder: 'https://accounts.google.com/o/oauth2/v2/auth' });
    const oauthToken = campo('Dirección del token (HTTPS)', o.token || '', 'text', { placeholder: 'https://oauth2.googleapis.com/token' });
    const oauthCliente = campo('Identificador de aplicación', o.cliente || '', 'text', { placeholder: 'xxxx.apps.googleusercontent.com' });
    oauthCliente.caja.append(h('small', { class: 'co-config-ayuda', texto:
      'Se obtiene al registrar una aplicación OAuth en el proveedor. El identificador de Thunderbird no sirve para SOLH.' }));
    const oauthAlcances = campo('Permisos (alcances)', o.alcances || '', 'text', { placeholder: 'openid email profile https://mail.google.com/' });
    const oauthSecreto = campo('Secreto de aplicación (si lo pide el proveedor)', '', 'password', { autocomplete: 'off' });

    email.entrada.addEventListener('blur', () => {
      const dominio = (email.entrada.value.split('@')[1] || '').toLowerCase();
      const sugerencia = SERVIDORES[dominio];
      if (!sugerencia) return;
      if (!imapHost.entrada.value) imapHost.entrada.value = sugerencia[0];
      if (!smtpHost.entrada.value) smtpHost.entrada.value = sugerencia[1];
    });

    const estado = h('span', { class: 'co-config-estado', role: 'status' });
    const datos = () => ({
      ...(cuenta ? { id: cuenta.id } : {}),
      nombre: nombre.entrada.value.trim(),
      email: email.entrada.value.trim(),
      usuario: usuario.entrada.value.trim(),
      clave: clave.entrada.value,
      guardar_clave: guardarClave.checked,
      firma: firma.value,
      auth: tipoAuth.entrada.value,
      oauth: {
        nombre: oauthNombre.entrada.value.trim(),
        autorizar: oauthAutorizar.entrada.value.trim(),
        token: oauthToken.entrada.value.trim(),
        cliente: oauthCliente.entrada.value.trim(),
        alcances: oauthAlcances.entrada.value.trim(),
      },
      imap: { host: imapHost.entrada.value.trim(), puerto: Number(imapPuerto.entrada.value) || 993, tls: imapTls.entrada.value },
      smtp: { host: smtpHost.entrada.value.trim(), puerto: Number(smtpPuerto.entrada.value) || 465, tls: smtpTls.entrada.value },
    });

    let ocupado = false;
    const probar = h('button', {
      type: 'button', class: 'co-btn', texto: 'Probar conexión',
      onclick: async () => {
        if (ocupado) return;
        ocupado = true;
        estado.className = 'co-config-estado';
        estado.textContent = 'Conectando…';
        try {
          const r = await api('/api/correo/probar', { metodo: 'POST', json: datos() });
          estado.className = 'co-config-estado ok';
          estado.textContent = 'Conexión correcta.' + (r.carpetas?.length ? ` Carpetas: ${r.carpetas.slice(0, 6).join(', ')}.` : '');
        } catch (e) {
          estado.className = 'co-config-estado mal';
          estado.textContent = e.message;
        }
        ocupado = false;
      },
    });
    const guardar = h('button', {
      type: 'button', class: 'co-btn principal', texto: 'Guardar cuenta',
      onclick: async () => {
        if (ocupado) return;
        ocupado = true;
        estado.className = 'co-config-estado';
        estado.textContent = 'Guardando…';
        try {
          await api('/api/correo/cuenta', { metodo: 'POST', json: datos() });
          await ctx.iniciar();
        } catch (e) {
          estado.className = 'co-config-estado mal';
          estado.textContent = e.message;
          ocupado = false;
        }
      },
    });
    const autorizar = h('button', {
      type: 'button', class: 'co-btn', texto: 'Autorizar con el proveedor',
      onclick: async () => {
        if (ocupado) return;
        ocupado = true;
        estado.className = 'co-config-estado';
        estado.textContent = 'Abriendo el navegador…';
        try {
          // Si la cuenta es nueva se guarda primero: el proveedor necesita una cuenta a la que volver.
          const guardado = await api('/api/correo/cuenta', { metodo: 'POST', json: datos() });
          const id = guardado.id;
          const r = await api('/api/correo/oauth/iniciar', {
            metodo: 'POST', json: { cuenta: id, oauth: datos().oauth, secreto: oauthSecreto.entrada.value },
          });
          if (r.simulado) {
            // En `--simular` el navegador no navega: se cierra el mismo callback local para poder
            // recorrer autorización, caducidad y reautorización sin proveedor ni red.
            await api('/api/correo/oauth/callback', { params: { code: 'demo', state: r.estado } });
            estado.className = 'co-config-estado ok';
            estado.textContent = 'Cuenta autorizada en modo de prueba.';
            await ctx.iniciar();
          } else {
            await ctx.abrirOAuth(r.url);
            estado.className = 'co-config-estado ok';
            estado.textContent = 'Sigue las instrucciones en el navegador. Cuando termines, vuelve a SOLH.';
          }
        } catch (e) {
          estado.className = 'co-config-estado mal';
          estado.textContent = e.message;
        }
        ocupado = false;
      },
    });
    const volver = (ctx.C.estado?.configurada && cuenta)
      ? h('button', { type: 'button', class: 'co-btn', texto: 'Cancelar', onclick: () => ctx.iniciar() })
      : null;

    const claveBloque = h('div', { class: 'co-rejilla' }, clave.caja,
      h('label', { class: 'co-campo-caja ancho', style: 'flex-direction:row;align-items:center;gap:8px' },
        guardarClave, h('span', { texto: 'Guardar la contraseña cifrada en este equipo' })));
    const oauthBloque = h('div', { class: 'co-rejilla' }, oauthNombre.caja, oauthAutorizar.caja,
      oauthToken.caja, oauthCliente.caja, oauthAlcances.caja, oauthSecreto.caja);
    const aplicarAuth = () => {
      const esOAuth = tipoAuth.entrada.value === 'oauth2';
      claveBloque.hidden = esOAuth;
      oauthBloque.hidden = !esOAuth;
      autorizar.hidden = !esOAuth;
    };
    tipoAuth.entrada.addEventListener('change', aplicarAuth);
    aplicarAuth();

    const panel = h('section', { class: 'co-config', 'aria-label': 'Configuración de la cuenta de correo' },
      h('h2', { texto: cuenta ? 'Editar cuenta de correo' : 'Configurar el correo' }),
      h('p', { texto: 'El correo se guarda en este equipo y habla directamente con tu servidor IMAP y SMTP. Si el proveedor usa verificación en dos pasos, necesitas una contraseña de aplicación o autorizar la cuenta con OAuth 2.' }),
      h('fieldset', {}, h('legend', { texto: 'Cuenta' }),
        h('div', { class: 'co-rejilla' }, nombre.caja, email.caja, usuario.caja, tipoAuth.caja), claveBloque, oauthBloque),
      h('fieldset', {}, h('legend', { texto: 'Recepción (IMAP)' }),
        h('div', { class: 'co-rejilla' }, imapHost.caja, imapPuerto.caja, imapTls.caja)),
      h('fieldset', {}, h('legend', { texto: 'Envío (SMTP)' }),
        h('div', { class: 'co-rejilla' }, smtpHost.caja, smtpPuerto.caja, smtpTls.caja)),
      h('fieldset', {}, h('legend', { texto: 'Firma' }),
        h('div', { class: 'co-rejilla' }, h('label', { class: 'co-campo-caja ancho' }, h('span', { texto: 'Se añade al empezar un mensaje nuevo' }), firma))),
      h('div', { class: 'co-config-acciones' }, guardar, autorizar, probar, volver,
        h('button', { type: 'button', class: 'co-btn', texto: 'Importar configuración', onclick: () => ctx.importarConfiguracion() }),
        ctx.C.estado?.configurada && h('button', { type: 'button', class: 'co-btn', texto: 'Exportar configuración', onclick: () => ctx.exportarConfiguracion() }),
        estado));
    ctx.raiz.replaceChildren(panel);
    (enfocarOAuth ? oauthCliente.entrada : cuenta ? nombre.entrada : email.entrada).focus();
  }

  return { pintarConfig };
}
