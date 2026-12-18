// Chat de IA LH: conversaciones con el modelo local. Vive en el panel de agentes del Editor (Ctrl+I, pestaña «IA LH»), que lo
// importa desde aquí solo si IA LH está instalado; la app IA LH administra las descargas,
// además del rendimiento y el diagnóstico. Las respuestas son trabajos del servicio que se siguen con sondeo largo.
import { api } from '../../../api.js';
import { h } from '../../../dom.js';
import { crearDialogos } from '../../../dialogos.js';
import { copiarTexto } from '../../../diagnostico.js';
import { markdown } from './markdown.js';
import { describirModelo } from './modelos.js';
import { editar } from './editar.js';

const ESPERA = 25;
const copiar = async t => { if (!(await copiarTexto(t))) throw new Error('portapapeles'); };
const corto = s => (s ?? '').slice(0, 7);
const numero = (n, d = 1) => Number(n).toLocaleString('es', { maximumFractionDigits: d });

/** Sigue un trabajo hasta el final: llama a `alEvento` con cada evento. Se corta con `signal`. */
export async function seguir(id, alEvento, signal) {
  let desde = 0;
  for (;;) {
    const r = await api('/api/ia/trabajos/eventos', { params: { id, desde, espera: ESPERA }, signal });
    for (const e of r.eventos) alEvento(e);
    desde = r.siguiente;
    if (r.terminado) return;
  }
}

/** El CSS del chat va con el módulo: quien lo usa (el Editor) no carga los estilos de la app IA LH. */
function cargarEstilos() {
  const href = new URL('./chat.css', import.meta.url).href;
  if (document.querySelector(`link[data-ia-chat]`)) return;
  document.head.append(h('link', { rel: 'stylesheet', href, 'data-ia-chat': '1' }));
}

/**
 * Monta el chat en `contenedor`. Opciones: `signal` (lo desmonta), `aviso` (diálogo de quien lo aloja; si no, propio),
 * `proyecto()` (la carpeta abierta, habilita «Cambiar código») y `abrir(ruta, linea)` (para ir a un archivo cambiado).
 * Devuelve `{ enfocar, refrescar, insertar }`: `insertar(texto)` agrega texto al mensaje sin enviarlo (archivos adjuntos, rutas).
 */
export function montarChat(contenedor, { signal, aviso: avisoDe, proyecto, abrir } = {}) {
  cargarEstilos();
  const aviso = avisoDe ?? crearDialogos(contenedor, () => entrada).aviso;
  const E = { estado: null, mensajes: [], trabajo: null, modelos: [], cargando: null, modo: 'chat' };

  // ---- estructura ----
  // E5: el texto del mensaje va como pedido al agente que escribe; propone cambios y se aplican solo los que se aceptan
  const bCambiar = h('button', { type: 'button', class: 'aj-boton', texto: 'Cambiar código', hidden: !proyecto,
    title: 'Le pide al modelo los cambios que escribiste en el mensaje. Los ves como diff y se aplican solo los que aceptes.', onclick: () => cambiarCodigo() });
  // Interruptor de modo: en «Cambiar código», Intro y Enviar le piden el cambio al agente que escribe (con diff y aprobación) en vez de conversar.
  const botonModo = (modo, texto, ayuda) => h('button', { type: 'button', class: 'ia-modo-boton', 'data-modo': modo, texto, title: ayuda,
    'aria-pressed': String(modo === 'chat'), onclick: () => cambiarModo(modo) });
  const interruptor = h('div', { class: 'ia-modo', role: 'group', 'aria-label': 'Modo del mensaje', hidden: !proyecto },
    botonModo('chat', 'Chat', 'Conversar con el modelo: responde con texto y código para copiar.'),
    botonModo('codigo', 'Cambiar código', 'El modelo propone cambios en el proyecto abierto; los ves como diff y se aplican solo los que aceptes.'));
  const barraModelo = h('div', { class: 'ia-barra-modelo' });
  const opcionesModelo = h('div', { class: 'ia-opciones-modelo', role: 'group', 'aria-label': 'Modelos disponibles' });
  const selectorModelo = h('summary', { class: 'ia-selector-modelo', texto: 'Cargar modelo' });
  const desplegableModelo = h('details', { class: 'ia-desplegable-modelo' }, selectorModelo, opcionesModelo);
  const mensajes = h('div', { class: 'ia-mensajes', 'aria-live': 'polite' });
  const entrada = h('textarea', { class: 'aj-campo ia-entrada', rows: 3, placeholder: 'Escribí tu mensaje…', 'aria-label': 'Mensaje', 'aria-describedby': 'ia-atajos-chat' });
  const bEnviar = h('button', { type: 'button', class: 'aj-boton principal', texto: 'Enviar', onclick: () => enviar() });
  const bDetener = h('button', { type: 'button', class: 'aj-boton peligro', texto: 'Detener', hidden: true, onclick: () => detener() });
  const bRegenerar = h('button', { type: 'button', class: 'aj-boton', texto: 'Regenerar', hidden: true, onclick: () => regenerar() });
  contenedor.replaceChildren(h('div', { class: 'ia-chat-raiz' },
    barraModelo, mensajes,
    h('div', { class: 'ia-pie' },
      h('div', { class: 'ia-compositor' }, interruptor, entrada,
        h('div', { class: 'ia-compositor-pie' },
          h('small', { id: 'ia-atajos-chat', texto: 'Intro envía · Mayús+Intro agrega una línea' }),
          h('div', { class: 'ia-botones' }, bRegenerar, bDetener, bCambiar, bEnviar))))));
  function cambiarModo(modo) {
    // Sin proyecto abierto no hay nada que cambiar: se vuelve al chat.
    if (modo === 'codigo' && !proyecto?.()) {
      aviso('No hay un proyecto abierto', 'Abrí una carpeta en el Editor para pedir cambios en su código.');
      modo = 'chat';
    }
    E.modo = modo;
    for (const b of interruptor.querySelectorAll('.ia-modo-boton')) b.setAttribute('aria-pressed', String(b.dataset.modo === modo));
    const codigo = modo === 'codigo';
    bCambiar.hidden = true;
    bEnviar.textContent = codigo ? 'Cambiar código' : 'Enviar';
    entrada.placeholder = codigo ? 'Escribí qué querés cambiar en el proyecto…' : 'Escribí tu mensaje…';
    entrada.focus();
  }
  entrada.addEventListener('keydown', e => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); enviar(); }
  });

  function pintarBarraModelo() {
    const c = E.estado?.modelo_cargado;
    barraModelo.classList.toggle('ia-modelo-activo', !!c);
    if (c) {
      barraModelo.replaceChildren(
        h('span', { class: 'ia-modelo-etiqueta', role: 'status', texto: 'Modelo activo' }),
        h('span', { class: 'ia-modelo-nombre', title: c.repo, texto: c.repo }),
        h('code', { class: 'ia-modelo-revision', title: c.revision, texto: corto(c.revision) }));
      return;
    }
    const texto = E.cargando ? `Cargando ${E.cargando.repo}…` : E.estado ? 'No hay un modelo cargado.' : 'Consultando IA LH…';
    opcionesModelo.replaceChildren(
      ...E.modelos.map(modelo => {
        const [autor, nombre = autor] = modelo.repo.split('/');
        return h('button', { type: 'button', class: 'ia-opcion-modelo', title: modelo.repo, onclick: () => elegirModelo(modelo) },
          h('span', { class: 'ia-opcion-identidad' },
            h('strong', { texto: nombre }),
            nombre !== autor ? h('small', { texto: autor }) : null,
            h('span', { class: 'ia-opcion-uso', texto: describirModelo(modelo.repo) })),
          h('code', { class: 'ia-modelo-revision', texto: corto(modelo.revision) }));
      }),
      h('button', { type: 'button', class: 'ia-opcion-modelo ia-opcion-descargar', texto: 'Descargar nuevos modelos…',
        onclick: () => {
          selectorModelo.focus();
          document.dispatchEvent(new CustomEvent('solh:abrir', { detail: { id: 'ia', seccion: 'Modelos' } }));
        } }));
    desplegableModelo.hidden = !!E.cargando;
    barraModelo.replaceChildren(h('span', { class: 'ia-modelo-aviso', role: 'status', texto }), desplegableModelo);
  }

  async function elegirModelo(modelo) {
    if (E.cargando || E.trabajo) return;
    E.cargando = modelo;
    pintarBarraModelo();
    try {
      const { repo, revision } = modelo;
      await api('/api/ia/modelos/cargar', { metodo: 'POST', signal, json: { repo, revision } });
    } catch (e) {
      if (!signal?.aborted) aviso('No se pudo cargar el modelo', e.message);
    } finally {
      E.cargando = null;
      if (!signal?.aborted) await refrescarEstado();
    }
  }

  function burbuja(m) {
    const contenido = h('div', { class: 'ia-contenido' });
    const nodo = h('article', { class: `ia-msg ${m.rol}` },
      h('div', { class: 'ia-quien', texto: m.rol === 'user' ? 'Vos' : 'IA LH' }), contenido);
    const pintar = () => {
      if (m.rol === 'user') contenido.textContent = m.contenido;
      else contenido.replaceChildren(markdown(m.contenido, copiar));
    };
    pintar();
    return { nodo, contenido, pintar };
  }

  function pintarMensajes() {
    mensajes.replaceChildren(...E.mensajes.map(m => burbuja(m).nodo));
    if (!E.mensajes.length) {
      mensajes.append(h('div', { class: 'ia-vacio' },
        h('span', { class: 'ia-vacio-icono', 'aria-hidden': 'true', texto: '✦' }),
        h('h2', { texto: 'Empezá una conversación' }),
        h('p', { texto: 'El modelo corre en tu GPU sin internet. La conversación dura mientras el chat está abierto.' })));
    }
    mensajes.scrollTop = mensajes.scrollHeight;
    bRegenerar.hidden = !!E.trabajo || E.mensajes.at(-1)?.rol !== 'assistant';
  }

  function enCurso(si) {
    bEnviar.disabled = bCambiar.disabled = si;
    bDetener.hidden = !si;
    bRegenerar.hidden = si || E.mensajes.at(-1)?.rol !== 'assistant';
  }

  async function responder() {
    const respuesta = { rol: 'assistant', contenido: '' };
    const pedido = [...E.mensajes];
    E.mensajes.push(respuesta);
    const b = burbuja(respuesta);
    mensajes.querySelector('.ia-vacio')?.remove();
    mensajes.append(b.nodo);
    const pie = h('div', { class: 'ia-msg-pie', texto: 'Pensando…' });
    b.nodo.append(pie);
    mensajes.scrollTop = mensajes.scrollHeight;
    enCurso(true);
    let pendiente = false;
    const repintar = () => {
      if (pendiente) return;
      pendiente = true;
      requestAnimationFrame(() => {
        pendiente = false;
        const abajo = mensajes.scrollHeight - mensajes.scrollTop - mensajes.clientHeight < 40;
        b.pintar();
        if (abajo) mensajes.scrollTop = mensajes.scrollHeight;
      });
    };
    try {
      const { trabajo } = await api('/api/ia/chat', { metodo: 'POST', signal, json: { mensajes: pedido, parametros: { max_tokens: 1024 } } });
      E.trabajo = trabajo;
      await seguir(trabajo, e => {
        if (e.tipo === 'token') {
          respuesta.contenido += e.texto;
          pie.textContent = '';
          repintar();
        } else if (e.tipo === 'fin') {
          const partes = [`${e.tokens} tokens`, `${numero(e.tokens_por_segundo)} tokens/s`, `primer token en ${e.ttft_ms} ms`];
          if (e.motivo === 'cancelado') partes.unshift('Detenida');
          if (e.motivo === 'largo') partes.unshift('Cortada por el máximo de tokens');
          if (e.motivo === 'contexto') partes.unshift('Se llenó el contexto del modelo');
          pie.textContent = partes.join(' · ');
        } else if (e.tipo === 'error') {
          pie.textContent = 'Error: ' + e.mensaje;
          pie.classList.add('error');
        }
      }, signal);
      b.pintar();
    } catch (e) {
      if (signal?.aborted) return;
      pie.textContent = 'Error: ' + e.message;
      pie.classList.add('error');
      if (!respuesta.contenido) E.mensajes.pop();
    } finally {
      E.trabajo = null;
      if (!signal?.aborted) {
        enCurso(false);
        refrescarEstado();
      }
    }
  }

  async function enviar() {
    if (E.modo === 'codigo') return cambiarCodigo();
    const texto = entrada.value.trim();
    if (!texto || E.trabajo || E.cargando) return;
    if (!E.estado?.modelo_cargado) await refrescarEstado();
    if (E.trabajo || E.cargando || signal?.aborted) return;
    if (!E.estado?.modelo_cargado) {
      aviso('No hay un modelo cargado', 'Elegí un modelo en «Cargar modelo».');
      return;
    }
    entrada.value = '';
    E.mensajes.push({ rol: 'user', contenido: texto });
    pintarMensajes();
    await responder();
  }

  /** El pedido de edición se muestra en el chat y el servicio guarda aparte lo aceptado y lo rechazado. */
  async function cambiarCodigo() {
    const carpeta = proyecto?.();
    const pedido = entrada.value.trim();
    if (E.trabajo || E.cargando) return;
    if (!carpeta) { aviso('No hay un proyecto abierto', 'Abrí una carpeta en el Editor para pedir cambios en su código.'); return; }
    if (!pedido) { aviso('Escribí el pedido', 'Escribí en el mensaje qué querés cambiar (por ejemplo «validá el email en alta.php») y tocá «Cambiar código».'); entrada.focus(); return; }
    if (!E.estado?.modelo_cargado) await refrescarEstado();
    if (E.trabajo || E.cargando || signal?.aborted) return;
    if (!E.estado?.modelo_cargado) {
      aviso('No hay un modelo cargado', 'Elegí un modelo en «Cargar modelo».');
      return;
    }
    entrada.value = '';
    E.trabajo = 'edicion';
    enCurso(true);
    bDetener.hidden = true; // el pedido trae su propio «Detener»
    mensajes.querySelector('.ia-vacio')?.remove();
    mensajes.append(h('article', { class: 'ia-msg user' }, h('div', { class: 'ia-quien', texto: 'Vos' }),
      h('div', { class: 'ia-contenido', texto: pedido })));
    const r = editar(carpeta, pedido, { abrir, seguir, signal, copiar, modelo: E.estado.modelo_cargado.repo,
      alTerminar: () => { E.trabajo = null; enCurso(false); refrescarEstado(); } });
    mensajes.append(r.nodo);
    mensajes.scrollTop = mensajes.scrollHeight;
  }

  async function regenerar() {
    if (E.trabajo || E.mensajes.at(-1)?.rol !== 'assistant') return;
    E.mensajes.pop();
    pintarMensajes();
    await responder();
  }

  async function detener() {
    if (!E.trabajo) return;
    try { await api('/api/ia/trabajos/cancelar', { metodo: 'POST', json: { id: E.trabajo }, signal }); } catch { /* ya terminó */ }
  }

  async function refrescarEstado() {
    try { E.estado = await api('/api/ia/estado', { signal }); } catch { /* se conserva el último estado */ }
    if (!E.estado?.modelo_cargado && !signal?.aborted) {
      try {
        const modelos = await api('/api/ia/modelos', { signal });
        E.modelos = modelos.filter(m => m.completo && !m.descarga && !m.cuantizacion);
      } catch { /* se conserva la última lista */ }
    }
    if (!signal?.aborted) pintarBarraModelo();
  }

  /** Agrega texto al final del mensaje (sin enviarlo) y deja el cursor al final. */
  function insertar(texto) {
    const v = entrada.value;
    entrada.value = v + (v && !v.endsWith('\n') ? '\n' : '') + texto;
    entrada.focus();
    entrada.setSelectionRange(entrada.value.length, entrada.value.length);
  }

  pintarMensajes();
  pintarBarraModelo();
  refrescarEstado();
  return {
    enfocar: () => entrada.focus(),
    refrescar: refrescarEstado,
    insertar,
  };
}
