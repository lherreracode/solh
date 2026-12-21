// Usuario y contraseña que pide un sitio o un proxy (autenticación HTTP), con el estilo del shell. El visor manda `solh:clave`
// `{pedido, sitio, zona, proxy, insegura}` y espera `{pedido, usuario, clave}` por el canal `clave`, o solo `{pedido}` si se cancela
// (ver visor/src/dialogo_clave.rs). Esc o un clic fuera = cancelar.

import { h } from './dom.js';
import { enviar, escuchar } from './puente.js';

export function iniciarDialogoClave({ modal }) {
  escuchar('clave', async d => {
    if (!Number.isInteger(d?.pedido)) return;
    const campo = (nombre, tipo) => h('input', { class: 'aj-campo ed-campo', type: tipo, name: nombre, 'aria-label': nombre, spellcheck: 'false', autocomplete: 'off' });
    const usuario = campo('Usuario', 'text'), clave = campo('Contraseña', 'password');
    let entrar = false;
    try {
      const quien = `${d.proxy === true ? 'El proxy ' : ''}${d.sitio}`;
      entrar = await modal({
        titulo: 'Iniciar sesión', pantalla: true,
        cuerpoNodo: h('div', {},
          h('p', { class: 'ed-modal-texto', texto: `${quien} pide usuario y contraseña.${d.zona ? ` Zona: «${d.zona}».` : ''}` }),
          d.insegura === true ? h('p', { class: 'ed-modal-texto', texto: 'La conexión no está cifrada: la contraseña puede ser leída por otros.' }) : null,
          h('p', { class: 'ed-modal-texto', texto: 'Usuario' }), usuario,
          h('p', { class: 'ed-modal-texto', texto: 'Contraseña' }), clave),
        botones: [{ texto: 'Cancelar', valor: false }, { texto: 'Entrar', valor: true, principal: true }],
        enfocar: () => { setTimeout(() => usuario.focus(), 0); return usuario; },
      }) === true;
    } catch (e) { console.error('Diálogo de contraseña:', e); }
    enviar('clave', entrar ? { pedido: d.pedido, usuario: usuario.value, clave: clave.value } : { pedido: d.pedido });
    clave.value = '';
  });
}
