// VPN: conexiones guardadas y estado de la conexión. El servicio (`solh-vpn/src`) envuelve OpenConnect; aquí solo se muestra y se pide la contraseña,
// que viaja una vez en la petición de conectar y nunca se guarda. Con «Iniciar sesión en el navegador» (SAML) la dirección de inicio de sesión se abre
// en el Navegador SOLH.
import { api } from '../../api.js';
import { h, ico } from '../../dom.js';
import { crearDialogos } from '../../dialogos.js';
import { elegirRutas } from '../../dialogo-archivos.js';

const NOMBRES = {
  anyconnect: 'Cisco AnyConnect / Secure Client', nc: 'Juniper Network Connect', gp: 'Palo Alto GlobalProtect',
  pulse: 'Pulse Connect Secure', f5: 'F5 BIG-IP', fortinet: 'Fortinet', array: 'Array Networks',
};
const FASES = { desconectada: ['Desconectada', ''], conectando: ['Conectando…', 'espera'], conectada: ['Conectada', 'ok'], error: ['Error', 'mal'] };

/** `senal` se dispara al cerrar la ventana (contrato de montar del shell de SOLH). */
export async function montar(contenedor, _opciones, senal) {
  const V = { perfiles: [], estado: { fase: 'desconectada' }, openconnect: true, simulado: false, protocolos: Object.keys(NOMBRES) };
  const { modal } = crearDialogos(contenedor);
  const raiz = h('div', { class: 'vp' });
  contenedor.replaceChildren(raiz);
  let temporizador = null;
  let cerrada = false;
  let preguntando = false;
  senal?.addEventListener('abort', () => { cerrada = true; clearTimeout(temporizador); }, { once: true });

  const perfilActivo = () => V.perfiles.find(p => p.id === V.estado.perfil);
  const ocupada = () => ['conectando', 'conectada'].includes(V.estado.fase);

  function dibujar() {
    const [texto, tipo] = FASES[V.estado.fase] ?? FASES.desconectada;
    const act = perfilActivo();
    const cabecera = h('header', { class: 'vp-cab' },
      h('span', { class: 'vp-escudo ' + tipo, 'aria-hidden': 'true' }, ico('candado')),
      h('div', { class: 'vp-cab-texto' },
        h('strong', { texto }),
        h('small', { role: 'status', 'aria-live': 'polite', texto: [act?.nombre, V.estado.ip && `IP ${V.estado.ip}`, V.estado.mensaje].filter(Boolean).join(' · ') || 'Elige una conexión para empezar.' })),
      ocupada() ? h('button', { type: 'button', class: 'aj-boton peligro', texto: V.estado.fase === 'conectando' ? 'Cancelar' : 'Desconectar', onclick: desconectar }) : null);
    const aviso = V.openconnect ? null : h('p', { class: 'aj-aviso', texto: 'Falta OpenConnect en este equipo. Reinstala el complemento VPN desde la Tienda (lo instala como dependencia).' });
    const lista = V.perfiles.length
      ? h('div', { class: 'vp-lista' }, ...V.perfiles.map(tarjeta))
      : h('p', { class: 'vp-vacio', texto: 'Todavía no hay conexiones. Agrega la primera con «Nueva conexión».' });
    const registro = V.estado.registro?.length
      ? h('details', { class: 'vp-registro' }, h('summary', { texto: 'Registro' }), h('pre', { texto: V.estado.registro.join('\n') }))
      : null;
    raiz.replaceChildren(...[cabecera, aviso, h('div', { class: 'vp-barra' }, h('h3', { texto: 'Conexiones' }),
      h('button', { type: 'button', class: 'aj-boton principal', texto: 'Nueva conexión', onclick: () => editar() })), lista, registro,
      V.simulado ? h('p', { class: 'vp-simulado', texto: 'Modo de prueba: no se conecta a ninguna red.' }) : null].filter(Boolean));
  }

  function tarjeta(p) {
    const activa = p.id === V.estado.perfil && ocupada();
    return h('div', { class: 'vp-tarjeta' + (activa ? ' activa' : '') },
      h('div', { class: 'vp-tarjeta-texto' }, h('strong', { texto: p.nombre }),
        h('small', { texto: [p.servidor, NOMBRES[p.protocolo] ?? p.protocolo, p.navegador ? 'Inicio en el navegador' : p.usuario].filter(Boolean).join(' · ') })),
      h('div', { class: 'vp-acciones' },
        h('button', { type: 'button', class: 'aj-boton principal', texto: 'Conectar', disabled: ocupada() || !V.openconnect, onclick: () => conectar(p) }),
        h('button', { type: 'button', class: 'aj-boton', texto: 'Editar', disabled: activa, onclick: () => editar(p) })));
  }

  async function conectar(p) {
    let clave = '';
    if (!p.navegador) {
      const campo = h('input', { class: 'aj-campo', type: 'password', autocomplete: 'current-password', spellcheck: 'false', 'aria-label': 'Contraseña' });
      const r = await modal({
        titulo: `Conectar a ${p.nombre}`, ancho: 420,
        cuerpoNodo: h('div', {}, h('p', { class: 'ed-modal-texto', texto: p.usuario ? `Usuario: ${p.usuario}` : 'Se conectará sin usuario guardado.' }),
          h('label', { class: 'ed-modal-texto', texto: 'Contraseña' }), campo),
        botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Conectar', valor: 'ok', principal: true, validar: () => { if (campo.value) return true; campo.focus(); return false; } }],
        enfocar: () => campo,
      });
      if (r !== 'ok') return;
      clave = campo.value;
    }
    try {
      await api('/api/vpn/conectar', { metodo: 'POST', params: { id: p.id }, json: { clave } });
    } catch (e) { V.estado = { ...V.estado, fase: 'error', mensaje: e.message }; }
    await refrescar();
  }

  /** Lo que openconnect pregunta durante el inicio de sesión: un código de verificación, un PIN, la contraseña de un certificado o aceptar el certificado del servidor. */
  async function preguntar(q) {
    preguntando = true;
    try {
      const campo = h('input', { class: 'aj-campo', type: q.secreta ? 'password' : 'text', autocomplete: 'one-time-code', spellcheck: 'false', 'aria-label': q.texto });
      const contexto = q.contexto?.length ? h('pre', { class: 'vp-contexto', texto: q.contexto.join('\n') }) : null;
      const r = await modal({
        titulo: 'La VPN pide un dato', ancho: 460,
        cuerpoNodo: h('div', {}, contexto, h('label', { class: 'ed-modal-texto', texto: q.texto }), campo),
        botones: [{ texto: 'Cancelar conexión', valor: null }, { texto: 'Enviar', valor: 'ok', principal: true }],
        enfocar: () => campo,
      });
      if (r === 'ok') await api('/api/vpn/responder', { metodo: 'POST', json: { texto: campo.value } });
      else await desconectar();
    } catch (e) { V.estado = { ...V.estado, mensaje: e.message }; }
    finally { preguntando = false; }
  }

  async function desconectar() {
    try { await api('/api/vpn/desconectar', { metodo: 'POST' }); }
    catch (e) { V.estado = { ...V.estado, mensaje: e.message }; }
    await refrescar();
  }

  async function editar(p = null) {
    const campo = (valor, etiqueta, extra = {}) => h('input', { class: 'aj-campo', type: 'text', value: valor ?? '', 'aria-label': etiqueta, spellcheck: 'false', autocomplete: 'off', ...extra });
    const nombre = campo(p?.nombre, 'Nombre', { placeholder: 'Trabajo' });
    const servidor = campo(p?.servidor, 'Servidor', { placeholder: 'vpn.empresa.com' });
    const protocolo = h('select', { class: 'aj-campo', 'aria-label': 'Tipo de VPN' }, ...V.protocolos.map(id => h('option', { value: id, selected: (p?.protocolo ?? 'anyconnect') === id, texto: NOMBRES[id] ?? id })));
    const usuario = campo(p?.usuario, 'Usuario');
    const grupo = campo(p?.grupo, 'Grupo (opcional)', { placeholder: 'Solo si el servidor lo pide' });
    const navegador = h('input', { type: 'checkbox', checked: Boolean(p?.navegador), 'aria-label': 'Iniciar sesión en el navegador' });
    const certificado = campo(p?.certificado, 'Certificado de cliente', { placeholder: '/home/…/certificado.p12 (opcional)' });
    const llave = campo(p?.llave, 'Llave del certificado', { placeholder: 'Solo si va en un archivo aparte' });
    const hostscan = campo(p?.hostscan, 'Script de verificación del equipo', { placeholder: '/opt/… (solo si el administrador lo instaló)' });
    const conElegir = (entrada, titulo) => h('div', { class: 'vp-ruta' }, entrada, h('button', { type: 'button', class: 'aj-boton', texto: 'Elegir…', onclick: async () => {
      const [ruta] = await elegirRutas({ modo: 'abrir', titulo }) ?? [];
      if (ruta) entrada.value = ruta;
    } }));
    const error = h('p', { class: 'ed-nuevo-error', role: 'alert' });
    const fila = (t, c) => h('label', { class: 'vp-campo' }, h('span', { texto: t }), c);
    const sincronizar = () => { usuario.disabled = grupo.disabled = navegador.checked; };
    navegador.addEventListener('change', sincronizar); sincronizar();
    const cuerpoNodo = h('div', { class: 'vp-form' }, fila('Nombre', nombre), fila('Servidor', servidor), fila('Tipo de VPN', protocolo),
      h('label', { class: 'vp-check' }, navegador, h('span', {}, h('strong', { texto: 'Iniciar sesión en el navegador' }), h('small', { texto: 'Para servidores con Microsoft, Google, Okta u otro inicio de sesión web (SAML).' }))),
      fila('Usuario', usuario), fila('Grupo', grupo),
      h('details', { class: 'vp-avanzado', open: Boolean(p?.certificado || p?.hostscan) }, h('summary', { texto: 'Opciones avanzadas' }),
        fila('Certificado de cliente', conElegir(certificado, 'Certificado de cliente (.p12, .pfx, .pem)')), fila('Llave del certificado', conElegir(llave, 'Llave privada del certificado')),
        h('small', { texto: 'Los archivos del certificado deben estar en tu carpeta personal. Si tienen contraseña, se te pedirá al conectar.' }),
        fila('Verificación del equipo (HostScan)', conElegir(hostscan, 'Script de verificación del equipo')),
        h('small', { texto: 'Para VPN de Cisco que revisan el equipo. Debe ser un script de root instalado en /usr u /opt por tu administrador; no hay verificación incluida en SOLH.' })),
      error);
    const botones = [{ texto: 'Cancelar', valor: null }, ...(p ? [{ texto: 'Eliminar', valor: 'borrar', peligro: true }] : []),
      { texto: 'Guardar', valor: 'ok', principal: true, validar: () => { error.textContent = ''; if (!nombre.value.trim() || !servidor.value.trim()) { error.textContent = 'Escribe el nombre y el servidor.'; return false; } return true; } }];
    const r = await modal({ titulo: p ? 'Editar conexión' : 'Nueva conexión', ancho: 480, cuerpoNodo, botones, enfocar: () => nombre });
    try {
      if (r === 'ok') {
        await api('/api/vpn/perfil', { metodo: 'POST', json: { id: p?.id, nombre: nombre.value, servidor: servidor.value.trim().replace(/^https?:\/\//, '').replace(/\/+$/, ''), protocolo: protocolo.value,
          usuario: navegador.checked ? '' : usuario.value, grupo: navegador.checked ? '' : grupo.value, navegador: navegador.checked,
          certificado: certificado.value.trim(), llave: llave.value.trim(), hostscan: hostscan.value.trim() } });
      } else if (r === 'borrar') {
        await api('/api/vpn/perfil/borrar', { metodo: 'POST', params: { id: p.id } });
      } else return;
    } catch (e) { V.estado = { ...V.estado, mensaje: e.message }; dibujar(); return; }
    await refrescar(true);
  }

  async function refrescar(todo = false) {
    if (cerrada) return;
    try {
      const d = await api('/api/vpn');
      Object.assign(V, { perfiles: d.perfiles, estado: d.estado, openconnect: d.openconnect, simulado: d.simulado, protocolos: d.protocolos });
      if (d.estado.pregunta && !preguntando) preguntar(d.estado.pregunta);
      // El inicio de sesión del navegador (SAML): la dirección se abre una sola vez.
      if (d.estado.url) {
        document.dispatchEvent(new CustomEvent('solh:abrir-url', { detail: { url: d.estado.url } }));
        api('/api/vpn/url-abierta', { metodo: 'POST' }).catch(() => {});
      }
    } catch (e) { V.estado = { fase: 'error', mensaje: e.message }; }
    if (!cerrada) dibujar();
    clearTimeout(temporizador);
    temporizador = setTimeout(() => refrescar(), V.estado.fase === 'conectando' ? 1000 : 4000);
  }

  await refrescar(true);
}
