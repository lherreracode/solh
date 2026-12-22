/** Paneles del Editor que reutilizan la Terminal de SOLH (PTY en solhd):
 *  - abajo, una terminal en la carpeta del proyecto (Ctrl+J); ocultarla no cierra la sesión;
 *  - a la derecha, un agente de IA (Claude Code, Codex, OpenCode o los propios que se agregan con +) en la carpeta del proyecto (Ctrl+I),
 *    con un botón para mencionar el archivo activo (`@ruta/relativa`). Si IA LH está instalado, además su chat con el modelo local
 *    (el módulo ia/chat.js de IA LH): ahí el archivo activo (o lo seleccionado) se adjunta como texto, porque el modelo no lee archivos.
 *  Soltar un archivo en la terminal escribe su ruta; soltarlo en el agente lo menciona. */
import { SOLTAR_RUTAS, citarRuta } from '../../../dom.js';
import { montarChatRed } from './ia_red.js';

export { citarRuta };
/** Mención para el agente: ruta relativa al proyecto si está dentro; si no, absoluta. */
export function mencion(ruta, proyecto) {
  const rel = proyecto && ruta.startsWith(proyecto + '/') ? ruta.slice(proyecto.length + 1) : ruta;
  return '@' + (/\s/.test(rel) ? `"${rel}"` : rel);
}
/** Ruta que trae un arrastre de texto. */
function rutasDe(dt) {
  const t = dt.getData('text/plain');
  return t && t.startsWith('/') && !t.includes('\n') ? [t] : [];
}
const aceptaArrastre = dt => dt.types.includes('text/plain');

/** Barra separadora que cambia el tamaño de un panel arrastrándola; el tamaño se recuerda. `aplicar(px)`: otra forma de fijar el tamaño (p. ej. una
 *  columna de la grilla) en vez del `width`/`height` del panel. */
export function separador({ h, eje, panel, clave, almacen, min, max, invertido, alCambiar, aplicar }) {
  const s = h('div', { class: `ed-sep ed-sep-${eje}`, role: 'separator', 'aria-orientation': eje === 'y' ? 'horizontal' : 'vertical', tabindex: '0', title: 'Arrastra para cambiar el tamaño' });
  const fijar = aplicar ?? (v => { panel.style[eje === 'y' ? 'height' : 'width'] = v + 'px'; });
  const poner = v => { v = Math.max(min, Math.min(max(), v)); fijar(v); almacen.guardar(clave, String(Math.round(v))); alCambiar?.(); };
  const guardado = Number(almacen.leer(clave, '0'));
  if (guardado) fijar(guardado);
  s.addEventListener('pointerdown', e => {
    e.preventDefault(); s.setPointerCapture(e.pointerId);
    const inicio = eje === 'y' ? e.clientY : e.clientX, tam = eje === 'y' ? panel.offsetHeight : panel.offsetWidth;
    const mover = ev => { const d = (eje === 'y' ? ev.clientY : ev.clientX) - inicio; poner(tam + (invertido ? -d : d)); };
    const soltar = () => { s.removeEventListener('pointermove', mover); s.removeEventListener('pointerup', soltar); };
    s.addEventListener('pointermove', mover); s.addEventListener('pointerup', soltar);
  });
  s.addEventListener('keydown', e => {
    const tam = eje === 'y' ? panel.offsetHeight : panel.offsetWidth, paso = e.shiftKey ? 60 : 20;
    // La flecha hacia el lado opuesto al borde agranda: un panel de abajo o de la derecha (`invertido`) crece hacia arriba o la izquierda.
    const mas = eje === 'y' ? (invertido ? 'ArrowUp' : 'ArrowDown') : (invertido ? 'ArrowLeft' : 'ArrowRight');
    const menos = { ArrowUp: 'ArrowDown', ArrowDown: 'ArrowUp', ArrowLeft: 'ArrowRight', ArrowRight: 'ArrowLeft' }[mas];
    if (e.key === mas) { e.preventDefault(); poner(tam + paso); } else if (e.key === menos) { e.preventDefault(); poner(tam - paso); }
  });
  return s;
}

export function crearPaneles({ E, h, ico, api, raiz, principal, estado, decir, almacen, vista, modal, confirmar, abrirArchivo }) {
  // ---------------------------------------------------------------- terminal (abajo)
  const cuerpoTerm = h('div', { class: 'ed-panel-cuerpo' });
  const botonOcultarTerminal = h('button', { type: 'button', class: 'fm-btn', title: 'Ocultar (Ctrl+J). La terminal sigue abierta.', 'aria-label': 'Ocultar la terminal', onclick: () => alternarTerminal(false) }, ico('minimizar'));
  const botonNuevaTerminal = h('button', { type: 'button', class: 'fm-btn', title: 'Nueva terminal en la carpeta del proyecto', 'aria-label': 'Nueva terminal', onclick: () => nuevaTerminal() }, ico('mas'));
  const panelTerm = h('section', { class: 'ed-panel ed-panel-term', hidden: true, 'aria-label': 'Terminal del proyecto' },
    cuerpoTerm);
  const sepTerm = separador({ h, eje: 'y', panel: panelTerm, clave: 'editor.alto-terminal', almacen, min: 90, max: () => principal.clientHeight - 120, invertido: true });
  sepTerm.hidden = true;
  principal.insertBefore(sepTerm, estado); principal.insertBefore(panelTerm, estado);
  let term = null;
  async function montarTerm() {
    if (term) return term;
    const { montar } = await import('../../../terminal.js');
    term = await montar(cuerpoTerm, { inicial: false, alVaciar: () => alternarTerminal(false) });
    // Antes del «+», que el Editor oculta por ser el último botón de la barra.
    const barra = term.raiz.querySelector('.tm-barra');
    barra.insertBefore(botonOcultarTerminal, barra.lastElementChild);
    barra.insertBefore(botonNuevaTerminal, barra.querySelector('.tm-disps'));
    return term;
  }
  async function nuevaTerminal() {
    const t = await montarTerm();
    await t.abrir({ dir: E.proyecto ?? '', titulo: E.proyecto ? (E.proyecto.split('/').pop() || '/') : 'Terminal' });
  }
  /** Botón «Ejecutar»: muestra el panel, abre una terminal nueva en `dir` y escribe `orden` con Intro (se ve y se puede repetir con ↑). */
  async function ejecutar(dir, orden, titulo) {
    panelTerm.hidden = false; sepTerm.hidden = false;
    vista.requestMeasure();
    const t = await montarTerm();
    await t.abrir({ dir, titulo: `▶ ${titulo}` });
    t.escribir(orden + '\r');
  }
  async function alternarTerminal(mostrar) {
    const ver = mostrar ?? panelTerm.hidden;
    panelTerm.hidden = !ver; sepTerm.hidden = !ver;
    vista.requestMeasure();
    if (!ver) { vista.focus(); return; }
    const t = await montarTerm();
    if (!t.hayActiva()) await nuevaTerminal(); else t.mostrar();
  }
  panelTerm.addEventListener('dragover', e => { if (aceptaArrastre(e.dataTransfer)) { e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; } }, true);
  async function escribirRutas(rutas) {
    const t = await montarTerm(); if (!t.hayActiva()) await nuevaTerminal();
    t.escribir(rutas.map(citarRuta).join(' ') + ' ');
  }
  panelTerm.addEventListener('drop', e => {
    const rutas = rutasDe(e.dataTransfer); if (!rutas.length) return;
    e.preventDefault(); e.stopPropagation();
    escribirRutas(rutas);
  }, true);
  // En captura, antes que la terminal montada adentro.
  panelTerm.addEventListener(SOLTAR_RUTAS, e => { e.stopPropagation(); escribirRutas(e.detail.rutas); }, true);

  // ---------------------------------------------------------------- agentes de IA (derecha), como en codelh
  // Una pestaña por agente (los que se configuran en la aplicación Agentes), cada uno con su propia sesión en la carpeta
  // del proyecto. Sin sesión se muestra qué hace el agente y «Iniciar»; cambiar de pestaña u ocultar el panel no la cierra.
  const pestanasAg = h('div', { class: 'ed-ag-tabs', role: 'tablist', 'aria-label': 'Agentes' });
  const subAg = h('div', { class: 'ed-ag-sub' });
  const cuerpoAg = h('div', { class: 'ed-panel-cuerpo ed-ag-cuerpo' });
  const panelAg = h('aside', { class: 'ed-panel ed-panel-agente', hidden: true, 'aria-label': 'Agentes de IA' },
    h('header', { class: 'ed-panel-cab ed-ag-cab' }, pestanasAg,
      h('button', { type: 'button', class: 'fm-btn', title: 'Agregar un agente propio (un comando de la terminal)', 'aria-label': 'Agregar agente', onclick: () => agregarAgente() }, ico('mas')),
      h('button', { type: 'button', class: 'fm-btn', title: 'Cerrar el panel (Ctrl+I). Las sesiones siguen abiertas.', 'aria-label': 'Cerrar el panel de agentes', onclick: () => alternarAgente(false) }, ico('cerrar'))),
    subAg, cuerpoAg);
  const sepAg = separador({ h, eje: 'x', panel: panelAg, clave: 'editor.ancho-agente', almacen, min: 260, max: () => raiz.clientWidth - 420, invertido: true });
  sepAg.hidden = true;
  raiz.append(sepAg, panelAg);
  let agentes = [], elegido = almacen.leer('editor.agente', ''), errorLista = '';
  const sesiones = new Map();
  let desmontado = false;
  // El chat local viene del complemento. El cliente de red está incluido en el Editor.
  // El id lleva «:» para no chocar nunca con un agente propio (solhd solo acepta minúsculas, números y guiones).
  const IA_LH = { id: 'ia:lh', nombre: 'IA LH', instalado: true, integrado: true, comando: 'Chat con IA LH en este equipo o en la red' };
  const hayIaLh = () => (document.documentElement.dataset.complementos ?? '').split(' ').includes('ia');
  let origenIa = almacen.leer('editor.ia-origen', 'local') === 'red' ? 'red' : 'local';
  const destinoIa = () => hayIaLh() ? origenIa : 'red';
  let chatIa = null; // { caja, control: AbortController, chat: Promise<{enfocar, refrescar, insertar}> }
  const actual = () => agentes.find(a => a.id === elegido) ?? null;
  const viva = a => !!(a && (a.integrado ? chatIa : sesiones.get(a.id)?.t?.hayActiva()));
  async function cargarAgentes() {
    let lista = agentes.filter(a => !a.integrado);
    try { lista = (await api('/api/agentes/lista')).agentes ?? []; errorLista = ''; } catch (e) { errorLista = e.message; }
    agentes = [...lista, IA_LH];
    if (chatIa && chatIa.origen !== destinoIa()) quitarChatIa();
    if (!agentes.some(a => a.id === elegido)) elegido = agentes[0]?.id ?? '';
    pintarAgentes();
  }
  function montarChatIa() {
    if (chatIa) return chatIa.chat;
    const caja = h('div', { class: 'ed-ag-sesion ed-ag-ia', hidden: true });
    const control = new AbortController();
    cuerpoAg.append(caja);
    const aviso = (titulo, texto) => confirmar(titulo, texto, [{ texto: 'Aceptar', valor: 1, principal: true }]);
    const origen = destinoIa();
    const chat = origen === 'red' ? Promise.resolve().then(() => {
        if (!control.signal.aborted) return montarChatRed(caja, { api, h, almacen, signal: control.signal });
      })
      : import('../../ia/ia/chat.js').then(({ montarChat }) => {
        // El chat local puede revisar los cambios del proyecto y abrir cada hallazgo en su línea.
        if (!control.signal.aborted) return montarChat(caja, { signal: control.signal, confirmar, aviso,
          proyecto: () => (E.proyecto && !E.proyecto.includes('://') ? E.proyecto : null),
          abrir: (ruta, linea) => abrirArchivo?.(ruta, { linea }) });
      });
    chatIa = { caja, control, chat, origen };
    return chat;
  }
  function quitarChatIa() {
    if (!chatIa) return;
    chatIa.control.abort();
    chatIa.caja.remove();
    chatIa = null;
  }
  /** Lo que se adjunta al chat de IA LH: lo seleccionado o, si no hay selección, el archivo entero (con un tope para no llenar el contexto). */
  function adjuntoActivo() {
    const t = E.activa;
    if (!t || t.tipo !== 'texto') return null;
    const st = vista.state, sel = st.selection.main;
    const nombre = E.proyecto && t.ruta?.startsWith(E.proyecto + '/') ? t.ruta.slice(E.proyecto.length + 1) : (t.ruta ?? t.nombre);
    let texto = sel.empty ? st.doc.toString() : st.sliceDoc(sel.from, sel.to);
    const TOPE = 24000;
    const cortado = texto.length > TOPE;
    if (cortado) texto = texto.slice(0, TOPE);
    const lineas = sel.empty ? '' : ` (líneas ${st.doc.lineAt(sel.from).number}-${st.doc.lineAt(sel.to).number})`;
    const ext = (t.ruta ?? '').split('/').pop().split('.').slice(1).pop() ?? '';
    const valla = texto.includes('```') ? '~~~~' : '```';
    return `${nombre}${lineas}:\n${valla}${ext}\n${texto}${texto.endsWith('\n') ? '' : '\n'}${valla}${cortado ? '\n(recortado: el archivo sigue)' : ''}\n`;
  }
  // Agentes propios: se guardan en ~/.config/solh/agentes.json (solhd valida id, nombre, comando y paquete).
  const propios = () => agentes.filter(a => a.propio).map(a => ({ id: a.id, nombre: a.nombre, comando: a.comando, paquete: a.paquete ?? '' }));
  async function guardarPropios(lista, titulo) {
    try { await api('/api/agentes/guardar', { metodo: 'POST', texto: JSON.stringify({ agentes: lista }) }); await cargarAgentes(); }
    catch (e) { await modal({ titulo, cuerpoNodo: h('p', { texto: e.message }), botones: [{ texto: 'Aceptar', valor: null, principal: true }] }); }
  }
  async function agregarAgente() {
    const c = {};
    const campo = (id, et, ayuda) => { c[id] = h('input', { class: 'aj-campo ed-campo', type: 'text', 'aria-label': et, placeholder: ayuda, spellcheck: 'false', autocomplete: 'off' }); return h('label', { class: 'bd-campo' }, h('span', { texto: et }), c[id]); };
    const r = await modal({ titulo: 'Agregar un agente', ancho: 520, enfocar: () => c.nombre,
      cuerpoNodo: h('div', { class: 'bd-form' }, campo('nombre', 'Nombre', 'Mi agente'), campo('id', 'Identificador', 'mi-agente (minúsculas, números y guiones)'), campo('comando', 'Comando', 'miagente --opcion'),
        campo('paquete', 'Paquete npm (opcional, para instalarlo)', '@ambito/miagente'), h('p', { class: 'bd-nota', texto: 'El comando se ejecuta en una shell con tus permisos, en la carpeta del proyecto.' })),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Agregar', valor: 'ok', principal: true }] });
    if (r !== 'ok') return;
    const nuevo = { id: c.id.value.trim(), nombre: c.nombre.value.trim(), comando: c.comando.value.trim(), paquete: c.paquete.value.trim() };
    await guardarPropios([...propios(), nuevo], 'No se pudo agregar');
    if (agentes.some(a => a.id === nuevo.id)) { elegido = nuevo.id; almacen.guardar('editor.agente', nuevo.id); pintarAgentes(); }
  }
  async function quitarAgente(a) {
    const r = await confirmar('Quitar agente', `Se quita «${a.nombre}» de la lista (el programa no se desinstala).`, [{ texto: 'Cancelar', valor: null }, { texto: 'Quitar', valor: 'ok', peligro: true, principal: true }]);
    if (r !== 'ok') return;
    await cerrarSesion(a);
    await guardarPropios(propios().filter(x => x.id !== a.id), 'No se pudo quitar');
  }
  function pintarAgentes() {
    const a = actual();
    if (desmontado) return;
    pestanasAg.replaceChildren(...agentes.map(x => {
      const sesion = x.integrado ? chatIa : sesiones.get(x.id);
      const etiqueta = `Cerrar sesión de ${x.nombre}`;
      return h('div', { class: 'ed-ag-pestana', role: 'presentation' },
        h('button', { type: 'button', role: 'tab', class: 'ed-ag-tab', 'aria-selected': String(x.id === elegido), title: x.comando,
          onclick: () => {
            elegido = x.id;
            almacen.guardar('editor.agente', x.id);
            pintarAgentes();
            if (x.integrado && (chatIa || destinoIa() === 'local')) abrirChatIa();
            else if (!x.integrado && sesiones.get(x.id)?.t) sesiones.get(x.id).t.mostrar();
            else pestanasAg.querySelector('[aria-selected="true"]')?.focus();
          } },
          h('span', { class: 'ed-ag-punto' + (viva(x) ? ' vivo' : ''), 'aria-hidden': 'true' }), x.nombre),
        sesion && h('button', { type: 'button', class: 'ed-ag-accion ed-ag-cerrar', title: etiqueta, 'aria-label': etiqueta,
          disabled: !!sesion.cierre, onclick: async () => {
            if (x.integrado) {
              quitarChatIa();
              pintarAgentes();
            } else await cerrarSesion(x);
            if (!desmontado && !panelAg.hidden && document.activeElement === document.body) {
              (cuerpoAg.querySelector('.ed-ag-iniciar') ?? pestanasAg.querySelector('[aria-selected="true"]'))?.focus();
            }
          } }, ico('cerrar')));
    }));
    subAg.hidden = !a;
    if (chatIa) chatIa.caja.hidden = a !== IA_LH;
    if (a?.integrado) {
      const origen = h('select', { class: 'ed-ia-origen', 'aria-label': 'Origen del modelo IA LH' },
        h('option', { value: 'local', disabled: !hayIaLh(), texto: 'Este equipo' }),
        h('option', { value: 'red', texto: 'Servidor de red' }));
      origen.value = destinoIa();
      origen.addEventListener('change', async () => {
        const siguiente = origen.value;
        if (chatIa?.origen === 'red') {
          const r = await confirmar('Cambiar origen', 'Al cambiar de origen se cerrará el chat de red de esta sesión.',
            [{ texto: 'Cancelar', valor: null }, { texto: 'Cambiar', valor: 'ok', principal: true }]);
          if (r !== 'ok') { origen.value = destinoIa(); return; }
          if (desmontado) return;
        }
        origenIa = siguiente;
        almacen.guardar('editor.ia-origen', origenIa);
        const reiniciar = !!chatIa;
        quitarChatIa();
        pintarAgentes();
        if (reiniciar && actual() === IA_LH) await abrirChatIa();
      });
      subAg.replaceChildren(h('div', { class: 'ed-ia-selector' }, origen, ico('chevron')),
        h('button', { type: 'button', class: 'ed-ag-accion', disabled: !E.activa || E.activa.tipo !== 'texto', title: 'Agrega al mensaje lo seleccionado o el archivo abierto. Si el chat está cerrado, lo inicia.', onclick: () => mencionarActivo() }, h('b', { texto: '@' }), ' Archivo actual'));
      for (const s of sesiones.values()) s.caja.hidden = true;
      cuerpoAg.querySelector('.ed-ag-vacio')?.remove();
      if (!chatIa) {
        cuerpoAg.append(h('div', { class: 'ed-ag-vacio' },
          h('p', { texto: destinoIa() === 'local'
            ? 'Conversá con un modelo de IA LH en este equipo. Podés adjuntar texto del archivo abierto.'
            : 'Conectate a un servidor de IA LH para conversar con sus modelos.' }),
          h('button', { type: 'button', class: 'aj-boton principal ed-ag-iniciar', onclick: () => abrirChatIa() },
            ico('play'), `Iniciar ${a.nombre}`)));
      }
      return;
    }
    if (a) {
      const s = sesiones.get(a.id);
      subAg.replaceChildren(h('code', { class: 'ed-ag-cmd', title: a.comando, texto: a.comando }),
        h('button', { type: 'button', class: 'ed-ag-accion', disabled: !a.instalado || s?.instalando || !!s?.cierre || !E.activa || E.activa.tipo === 'web', title: 'Escribe la ruta del archivo abierto en el mensaje, sin enviarlo (si el agente no está iniciado, lo inicia)', onclick: () => mencionarActivo() }, h('b', { texto: '@' }), ' Archivo actual'),
        h('button', { type: 'button', class: 'ed-ag-accion', disabled: !viva(a) || s.instalando || !!s.cierre, title: 'Cierra la sesión y empieza una nueva', onclick: () => iniciarAgente(a, true) }, ico('restart'), ' Reiniciar'),
        ...(a.propio ? [h('button', { type: 'button', class: 'ed-ag-accion', title: `Quitar «${a.nombre}» de la lista (el programa no se desinstala)`, onclick: () => quitarAgente(a) }, 'Quitar de la lista')] : []));
    }
    for (const [id, s] of sesiones) s.caja.hidden = id !== elegido || !s.t?.hayActiva();
    cuerpoAg.querySelector('.ed-ag-vacio')?.remove();
    if (viva(a)) return;
    const vacio = h('div', { class: 'ed-ag-vacio' });
    if (a && sesiones.has(a.id)) {
      vacio.append(h('p', { role: 'status', texto: sesiones.get(a.id).cierre ? 'Cerrando sesión…' : 'Abriendo sesión…' }));
    } else if (errorLista) vacio.append(h('p', { texto: errorLista }));
    else if (!a) vacio.append(h('p', { texto: 'No hay agentes. Agrega uno con el botón +.' }));
    else if (!a.instalado) {
      vacio.append(h('p', { texto: `${a.nombre} no está instalado.` }));
      if (a.instalable) vacio.append(h('code', { class: 'ed-ag-orden', texto: a.orden_instalar ?? '' }), h('p', { class: 'ed-ag-nota', texto: 'Se ejecuta su instalador oficial en una terminal que ves.' }),
        h('button', { type: 'button', class: 'aj-boton principal ed-ag-iniciar', onclick: () => iniciarAgente(a) }, ico('descargas'), `Instalar ${a.nombre}`));
      vacio.append(h('button', { type: 'button', class: 'aj-boton', texto: 'Volver a comprobar', onclick: () => cargarAgentes() }));
    } else {
      vacio.append(h('p', { texto: `${a.nombre} se ejecuta en ${E.proyecto ? 'esta carpeta' : 'tu carpeta personal'} y puede leer y modificar sus archivos. Los cambios que haga aparecen solos en el editor.` }),
        h('button', { type: 'button', class: 'aj-boton principal ed-ag-iniciar', onclick: () => iniciarAgente(a) }, ico('play'), `Iniciar ${a.nombre}`));
    }
    cuerpoAg.append(vacio);
  }
  async function iniciarAgente(a, reiniciar = false) {
    if (reiniciar) await cerrarSesion(a);
    if (desmontado || sesiones.has(a.id)) return;
    const caja = h('div', { class: 'ed-ag-sesion', hidden: true });
    const s = { caja, t: null, instalando: !a.instalado };
    const dir = E.proyecto ?? '';
    cuerpoAg.append(caja);
    sesiones.set(a.id, s);
    s.montaje = import('../../../terminal.js').then(({ montar }) => montar(caja, {
      inicial: false, alVaciar: () => cerrarSesion(a),
    }));
    pintarAgentes();
    try {
      s.t = await s.montaje;
      if (s.cierre) return;
      caja.hidden = a.id !== elegido;
      const apertura = s.t.abrir(a.instalado ? { agente: a.id, dir, titulo: a.nombre }
        : { agente: a.id, dir, instalar: true, titulo: `Instalar ${a.nombre}`,
          alTerminarInstalacion: async () => { s.instalando = false; await cargarAgentes(); } });
      pintarAgentes();
      await apertura;
    } catch (e) {
      await cerrarSesion(a);
      if (!desmontado) decir(e.message);
    }
  }
  function cerrarSesion(a) {
    const s = sesiones.get(a.id);
    if (!s) return;
    s.cierre ??= (async () => {
      try {
        const t = await s.montaje.catch(() => null);
        await t?.cerrar();
      } finally {
        s.caja.remove();
        sesiones.delete(a.id);
        pintarAgentes();
      }
    })();
    pintarAgentes();
    return s.cierre;
  }
  async function abrirChatIa() {
    if (desmontado || panelAg.hidden || actual() !== IA_LH) return null;
    const nueva = !chatIa;
    const montaje = montarChatIa();
    if (nueva) pintarAgentes();
    try {
      const c = await montaje;
      if (!c || desmontado || panelAg.hidden || chatIa?.chat !== montaje || actual() !== IA_LH) return null;
      c.refrescar();
      c.enfocar();
      return c;
    } catch (e) {
      if (chatIa?.chat === montaje) {
        quitarChatIa();
        pintarAgentes();
        decir(`No se pudo abrir el chat de IA LH: ${e.message}`);
      }
      return null;
    }
  }
  async function alternarAgente(mostrar) {
    const ver = mostrar ?? panelAg.hidden;
    panelAg.hidden = !ver; sepAg.hidden = !ver;
    vista.requestMeasure();
    if (!ver) {
      // El chat local no se desmonta al ocultar el panel ni al cambiar de solapa: conserva la conversación y sigue recibiendo lo que el modelo genera.
      vista.focus();
      return;
    }
    await cargarAgentes();
    const a = actual();
    if (a?.integrado && chatIa) await abrirChatIa();
    else if (viva(a)) sesiones.get(a.id).t.mostrar();
    else (cuerpoAg.querySelector('.ed-ag-iniciar') ?? pestanasAg.querySelector('[aria-selected="true"]'))?.focus();
  }
  function mencionar(rutas) {
    const a = actual();
    if (a?.integrado) { abrirChatIa().then(c => c?.insertar(rutas.map(r => mencion(r, E.proyecto).slice(1)).join(' ') + ' ')); return; }
    if (!viva(a)) { decir('Inicia un agente para mencionarle archivos.'); return; }
    sesiones.get(a.id).t.escribir(rutas.map(r => mencion(r, E.proyecto)).join(' ') + ' ');
  }
  async function mencionarActivo() {
    if (!E.activa || ['web', 'vacia'].includes(E.activa.tipo)) { decir('No hay un archivo abierto.'); return; }
    const ruta = E.activa.ruta;
    if (panelAg.hidden) await alternarAgente(true);
    const a = actual();
    if (a?.integrado) {
      const adjunto = adjuntoActivo();
      if (!adjunto) { decir('Solo se pueden adjuntar archivos de texto.'); return; }
      (await abrirChatIa())?.insertar(adjunto);
      return;
    }
    // Sin sesión, la inicia (si está instalado) y luego escribe la mención; el PTY guarda lo escrito hasta que el agente lee.
    if (a?.instalado && !viva(a)) await iniciarAgente(a);
    mencionar([ruta]);
  }
  panelAg.addEventListener('dragover', e => { if (aceptaArrastre(e.dataTransfer)) { e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; } }, true);
  panelAg.addEventListener('drop', e => { const r = rutasDe(e.dataTransfer); if (!r.length) return; e.preventDefault(); e.stopPropagation(); mencionar(r); }, true);
  panelAg.addEventListener(SOLTAR_RUTAS, e => { e.stopPropagation(); mencionar(e.detail.rutas); }, true);

  function cerrar() {
    desmontado = true;
    quitarChatIa();
    return Promise.all([term?.cerrar(), ...[...sesiones.keys()].map(id => cerrarSesion({ id }))]);
  }
  return { cerrar, alternarTerminal, alternarAgente, mencionarActivo, nuevaTerminal, ejecutar };
}
