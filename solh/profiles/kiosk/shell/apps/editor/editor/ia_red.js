// Chat de IA LH en red. La clave y la conversación viven en la sesión del panel.
export function montarChatRed(caja, { api, h, almacen, signal }) {
  const campo = (etiqueta, atributos) => h('input', { class: 'aj-campo', 'aria-label': etiqueta, ...atributos });
  const guardado = almacen.leer('editor.ia-servidor', '');
  const servidor = campo('Servidor de IA LH', {
    type: 'url', placeholder: 'https://ia.lan', value: guardado,
  });
  const puerto = campo('Puerto', { type: 'number', min: 1, max: 65535, step: 1, placeholder: '443' });
  function mostrarDestino(url) {
    puerto.value = url.port;
    url.port = '';
    servidor.value = url.href;
  }
  if (guardado) {
    try { mostrarDestino(new URL(guardado)); } catch { /* se puede corregir la dirección guardada */ }
  }
  const clave = campo('Clave de acceso', { type: 'password', autocomplete: 'off', placeholder: 'Clave de acceso' });
  const modelos = h('select', { class: 'aj-campo', 'aria-label': 'Modelo del servidor', disabled: true });
  const estado = h('p', { class: 'ed-ag-nota', role: 'status' });
  const historial = h('div', { class: 'ed-ia-red-historial', role: 'log', 'aria-label': 'Conversación' });
  const entrada = h('textarea', { class: 'aj-campo', rows: 3, 'aria-label': 'Mensaje', placeholder: 'Escribí tu mensaje…' });
  const conectar = h('button', { type: 'button', class: 'aj-boton', texto: 'Conectar', onclick: conectarServidor });
  const enviar = h('button', { type: 'button', class: 'aj-boton principal', texto: 'Enviar', disabled: true, onclick: enviarMensaje });
  const nuevo = h('button', { type: 'button', class: 'aj-boton', texto: 'Nuevo chat', onclick: limpiarChat });
  let conexion = null, ocupado = false;
  const mensajes = [];

  caja.replaceChildren(h('div', { class: 'ed-ia-red' },
    h('div', { class: 'ed-ia-red-destino' },
      h('label', {}, h('span', { texto: 'Servidor HTTPS' }), servidor),
      h('label', {}, h('span', { texto: 'Puerto' }), puerto)),
    h('label', {}, h('span', { texto: 'Clave de acceso' }), clave),
    h('div', { class: 'ed-ia-red-acciones' }, conectar, modelos),
    h('p', { class: 'ed-ag-nota', texto: 'Al enviar, la conversación y los adjuntos se comparten con el servidor indicado.' }),
    estado, historial, entrada, h('div', { class: 'ed-ia-red-acciones' }, enviar, nuevo)));

  function actualizar() {
    conectar.disabled = servidor.disabled = puerto.disabled = clave.disabled = nuevo.disabled = ocupado;
    modelos.disabled = ocupado || !conexion || !modelos.options.length;
    enviar.disabled = modelos.disabled;
  }

  function limpiarHistorial() {
    mensajes.length = 0;
    historial.replaceChildren();
  }

  function limpiarChat() {
    limpiarHistorial();
    entrada.value = '';
  }

  function invalidar() {
    conexion = null;
    modelos.replaceChildren();
    limpiarHistorial();
    estado.textContent = '';
    actualizar();
  }
  servidor.addEventListener('change', invalidar);
  puerto.addEventListener('change', invalidar);
  clave.addEventListener('change', invalidar);
  modelos.addEventListener('change', limpiarChat);

  async function conectarServidor() {
    if (ocupado || signal.aborted) return;
    invalidar();
    let url;
    try {
      url = new URL(servidor.value.trim());
      if (url.protocol !== 'https:') throw new Error();
    } catch {
      estado.textContent = 'Ingresá la dirección HTTPS del servidor.';
      servidor.focus();
      return;
    }
    const numero = puerto.value || url.port;
    if (puerto.validity.badInput || (numero && (!/^\d+$/.test(numero) || Number(numero) < 1 || Number(numero) > 65535))) {
      estado.textContent = 'Ingresá un puerto entre 1 y 65535.';
      puerto.focus();
      return;
    }
    if (numero) url.port = numero;
    const destino = { servidor: url.href, clave: clave.value.trim() };
    ocupado = true;
    actualizar();
    estado.textContent = 'Consultando modelos…';
    try {
      const r = await api('/api/editor/ia-red/modelos', { metodo: 'POST', json: destino, signal });
      if (signal.aborted) return;
      conexion = destino;
      almacen.guardar('editor.ia-servidor', destino.servidor);
      mostrarDestino(url);
      modelos.replaceChildren(...r.modelos.map(id => h('option', { value: id, texto: id })));
      estado.textContent = r.modelos.length ? 'Conectado al servidor de IA LH.' : 'El servidor no ofrece modelos disponibles.';
      if (r.modelos.length) entrada.focus();
    } catch (e) {
      if (!signal.aborted) estado.textContent = e.message;
    } finally {
      ocupado = false;
      actualizar();
    }
  }

  function agregar(mensaje) {
    mensajes.push(mensaje);
    historial.append(h('div', {}, h('strong', { texto: mensaje.role === 'user' ? 'Vos' : 'IA LH' }),
      h('div', { class: 'ed-ia-red-mensaje', texto: mensaje.content })));
    historial.scrollTop = historial.scrollHeight;
  }

  async function enviarMensaje() {
    const content = entrada.value.trim();
    if (!content || enviar.disabled || signal.aborted) return;
    const mensaje = { role: 'user', content };
    ocupado = true;
    actualizar();
    estado.textContent = 'Esperando respuesta del servidor…';
    try {
      const r = await api('/api/editor/ia-red/chat', { metodo: 'POST', signal,
        json: { ...conexion, modelo: modelos.value, mensajes: [...mensajes, mensaje] } });
      if (signal.aborted) return;
      agregar(mensaje);
      agregar({ role: 'assistant', content: r.texto });
      // Si el usuario ya está escribiendo el siguiente mensaje, se conserva su borrador.
      if (entrada.value.trim() === content) entrada.value = '';
      estado.textContent = '';
    } catch (e) {
      if (!signal.aborted) estado.textContent = e.message;
    } finally {
      ocupado = false;
      actualizar();
    }
  }

  entrada.addEventListener('keydown', e => {
    if (e.key !== 'Enter' || e.shiftKey || e.isComposing) return;
    e.preventDefault();
    enviarMensaje();
  });
  return {
    refrescar() {},
    enfocar: () => (conexion ? entrada : servidor).focus(),
    insertar(texto) {
      entrada.setRangeText(texto, entrada.selectionStart, entrada.selectionEnd, 'end');
      entrada.focus();
    },
  };
}
