import { crearExploradorFtp, operarTextoRemoto } from './editor/ftp.js';
import { crearDialogos } from '../../dialogos.js';
// Editor de código de SOLH: proyecto con explorador, pestañas, CodeMirror, guardado seguro, borradores, búsqueda de
// archivos y de texto, y vista previa de Markdown, imágenes, audio y video.
import { api, urlVer } from '../../api.js';
import { h, ico, bytes, almacen, hace } from '../../dom.js';
import { CM, extensiones, cargarLenguaje, nombreLenguaje, claveLenguaje, NOMBRES, contarProblemas, trajoDiagnosticos, usarTemaClaro, temaEsClaro } from './editor-cm.js';
import { renderizarMarkdown, rutaRelativa, relativa } from './editor-md.js';
import { categoria, unir } from '../../archivos.js';
import { base, dirDe } from './editor/busqueda.js';
import { ordenEjecutar } from './editor/ejecutar.js';
import { crearPestanas } from './editor/pestanas.js';
import { crearRenderMedios } from './editor/medios.js';
import { crearVistaPrevia } from './editor/vista_previa.js';
import { crearExplorador } from './editor/arbol.js';
import { crearGit } from './editor/git.js';
import { crearBusqueda } from './editor/busqueda_proyecto.js';
import { crearInterfazLsp } from './editor/lsp-ui.js';
import { cerrarTodos as cerrarLsp } from './editor-lsp.js';
import { crearProyecto } from './editor/proyecto.js';
import { crearAccionesCodigo } from './editor/codigo.js';
import { abrirPaleta } from './editor/paleta.js';
import { crearArrastre } from './editor/arrastre.js';
import { crearPaneles, separador } from './editor/paneles.js';
import { crearMapa } from './editor/mapa.js';
import { crearComandos } from './editor/comandos.js';
import { crearInicio } from './editor/inicio.js';
import { crearAtajos } from './editor/atajos.js';
import { crearVistaWeb } from './editor/vista_web.js';
import { crearCombinar } from './editor/combinar.js';
import { crearExternos } from './editor/externos.js';
import { crearBarraEstado } from './editor/estado.js';
import { crearBarraActividad } from './editor/actividad.js';
import { vigilar } from '../../webapp.js';

const IMAGEN = new Set('png jpg jpeg gif webp bmp ico avif'.split(' '));
const AUDIO = new Set('mp3 ogg oga opus wav m4a aac flac'.split(' '));
const VIDEO = new Set('mp4 m4v webm mkv'.split(' '));
const tipoPorNombre = n => { const e = claveLenguaje(n); return IMAGEN.has(e) ? 'imagen' : AUDIO.has(e) ? 'audio' : VIDEO.has(e) ? 'video' : 'texto'; };
const ICONO = { carpeta: 'carpeta', imagen: 'imagen', musica: 'musica', video: 'video', codigo: 'codigo', script: 'terminal', comprimido: 'comprimido', documento: 'documentos', hoja: 'hojas', presentacion: 'presentacion', pdf: 'pdf', texto: 'texto', archivo: 'archivo' };
const collator = new Intl.Collator('es', { numeric: true, sensitivity: 'base' });
const BORRADORES = 'editor.borradores';
const editoresAbiertos = new Set();
const letraCambio = c => (c.x === '?' ? 'U' : c.y !== ' ' ? c.y : c.x);
const claseCambio = l => ({ M: 'mod', U: 'nuevo', A: 'nuevo', D: 'borrado', R: 'mod', C: 'mod' }[l] ?? 'mod');
const tituloCambio = l => ({ M: 'Modificado', U: 'Nuevo (sin seguimiento)', A: 'Agregado', D: 'Eliminado', R: 'Renombrado', C: 'Copiado' }[l] ?? 'Cambiado');

export async function montar(contenedor, opciones = {}) {
  const secundaria = opciones.secundaria === true;
  const vida = new AbortController();
  const E = {
    proyecto: null, arbol: new Map(), abiertas: new Set(), pestanas: [], activa: null, lateral: 'archivos', vistaMd: false,
    indice: null, panelLateral: true, enfocado: null, mensajeTimer: null, git: null, gitMapa: new Map(), historial: null, ramas: null,
  };

  // ---------------------------------------------------------------- estructura
  const cmHost = h('div', { class: 'ed-cm' });
  const previa = h('div', { class: 'ed-previa md', hidden: true });
  const medios = h('div', { class: 'ed-medios', hidden: true });
  const inicio = h('div', { class: 'ed-inicio' });
  const docCuerpo = h('div', { class: 'ed-doc' }, cmHost, previa);
  const direccion = h('input', { class: 'aj-campo ed-web-url', type: 'text', inputmode: 'url', autocomplete: 'off', spellcheck: 'false',
    placeholder: 'https://ejemplo.com', 'aria-label': 'Dirección web' });
  const barraWeb = h('form', { class: 'ed-web-barra' }, direccion,
    h('button', { type: 'submit', class: 'aj-boton', texto: 'Ir' }));
  const mensajeWeb = h('p', { class: 'ed-web-mensaje', role: 'status', hidden: true });
  const huecoWeb = h('div', { class: 'ed-web-hueco' }, mensajeWeb);
  const web = h('section', { class: 'ed-web', hidden: true, 'aria-label': 'Vista web' },
    h('div', { class: 'ed-web-area' }, huecoWeb));
  const cuerpo = h('div', { class: 'ed-cuerpo' }, docCuerpo, medios, inicio, web);
  const tabs = h('div', { class: 'ed-tabs', role: 'tablist', 'aria-label': 'Pestañas abiertas' });
  // «Ejecutar» (solo el icono de play): a la derecha de las pestañas, visible si el archivo activo es un script (ver editor/ejecutar.js).
  const botonEjecutar = h('button', { type: 'button', class: 'ed-ejecutar', title: 'Ejecutar', 'aria-label': 'Ejecutar', hidden: true, onclick: () => ejecutarActivo() }, ico('play'));
  const dispositivosWeb = h('div', { class: 'ed-web-dispositivos', role: 'group', 'aria-label': 'Vista por dispositivo', hidden: true });
  const moverSolapas = sentido => tabs.scrollBy({ left: sentido * Math.max(120, tabs.clientWidth * .7), behavior: 'auto' });
  const anteriorSolapa = h('button', { type: 'button', class: 'ed-tabs-flecha', 'aria-label': 'Ver solapas anteriores', title: 'Ver solapas anteriores', onclick: () => moverSolapas(-1) }, ico('atras'));
  const siguienteSolapa = h('button', { type: 'button', class: 'ed-tabs-flecha', 'aria-label': 'Ver solapas siguientes', title: 'Ver solapas siguientes', onclick: () => moverSolapas(1) }, ico('adelante'));
  const actualizarFlechas = () => {
    anteriorSolapa.disabled = tabs.scrollLeft <= 1;
    siguienteSolapa.disabled = tabs.scrollLeft + tabs.clientWidth >= tabs.scrollWidth - 1;
  };
  const filaTabs = h('div', { class: 'ed-fila-tabs' }, anteriorSolapa, tabs, siguienteSolapa, botonEjecutar, dispositivosWeb);
  tabs.addEventListener('scroll', actualizarFlechas, { signal: vida.signal });
  const medidaSolapas = new ResizeObserver(actualizarFlechas);
  medidaSolapas.observe(tabs);
  const cambiosSolapas = new MutationObserver(actualizarFlechas);
  cambiosSolapas.observe(tabs, { childList: true, subtree: true, characterData: true });
  vida.signal.addEventListener('abort', () => { medidaSolapas.disconnect(); cambiosSolapas.disconnect(); }, { once: true });
  actualizarFlechas();
  const barraMd = h('div', { class: 'ed-barra-md', hidden: true });
  const aviso = h('div', { class: 'ed-aviso', hidden: true, role: 'status' });
  const estado = h('footer', { class: 'ed-estado' });
  const arbol = h('div', { class: 'ed-arbol', role: 'tree', 'aria-label': 'Archivos del proyecto' });
  const buscarPanel = h('div', { class: 'ed-buscar', hidden: true });
  const cabLateral = h('div', { class: 'ed-lat-cab' });
  const pestanasLat = h('div', { class: 'ed-lat-tabs', role: 'tablist' });
  const gitPanel = h('div', { class: 'ed-git', hidden: true });
  const ftpPanel = h('div', { class: 'ed-arbol ed-ftp-panel', hidden: true, 'aria-label': 'Explorador FTP y SFTP' });
  const lateral = h('aside', { class: 'ed-lateral' }, cabLateral, pestanasLat, arbol, buscarPanel, gitPanel, ftpPanel);
  const principal = h('section', { class: 'ed-principal' }, filaTabs, aviso, barraMd, cuerpo, estado);
  const raiz = h('div', { class: 'ed' }, lateral, principal);
  // El borde derecho del lateral se arrastra para cambiar su ancho (la columna de la grilla, `--ed-ancho-lateral`); se recuerda.
  lateral.append(separador({ h, eje: 'x', panel: lateral, clave: 'editor.ancho-lateral', almacen, min: 160, max: () => Math.max(160, raiz.clientWidth - 360),
    aplicar: v => raiz.style.setProperty('--ed-ancho-lateral', v + 'px') }));
  contenedor.replaceChildren(raiz);

  const vista = new CM.EditorView({ parent: cmHost, state: CM.EditorState.create({ doc: '' }) });

  // Barra de estado: la crea crearBarraEstado (editor/estado.js) más abajo. `pintarEstado` es una función declarada porque casi todos los
  // módulos la reciben antes; hasta que la barra existe no pinta nada (el arranque la pinta al final).
  let barraEstado = null;
  function pintarEstado() { barraEstado?.pintar(); pintarEjecutar(); }
  /** Orden para ejecutar la pestaña activa, o null si no es un script guardado en el disco. */
  function ordenActiva() {
    const t = E.activa;
    if (t?.tipo !== 'texto' || !t.ruta?.startsWith('/') || t.eliminado) return null;
    const doc = (t === E.activa ? vista.state : t.estado).doc;
    return ordenEjecutar(t.nombre, doc.lines ? doc.line(1).text : '');
  }
  function pintarEjecutar() { const no = !ordenActiva(); if (botonEjecutar.hidden !== no) botonEjecutar.hidden = no; }
  /** Guarda (si hay cambios) y ejecuta el script en una terminal nueva del panel de abajo, en la carpeta del archivo. */
  async function ejecutarActivo() {
    const t = E.activa, orden = ordenActiva();
    if (!orden) return;
    if (t.sucio && !(await guardar(t))) return;
    await paneles.ejecutar(dirDe(t.ruta), orden, t.nombre);
  }

  // ---------------------------------------------------------------- mensajes y diálogos
  function decir(texto, tipo = '') {
    clearTimeout(E.mensajeTimer);
    const m = estado.querySelector('.ed-msg');
    E.mensaje = { texto, tipo }; // la barra se repinta seguido (cursor, diagnósticos): el mensaje se conserva hasta que vence
    if (m) { m.textContent = texto; m.className = 'ed-msg ' + tipo; }
    E.mensajeTimer = setTimeout(() => { E.mensaje = null; const x = estado.querySelector('.ed-msg'); if (x) { x.textContent = ''; x.className = 'ed-msg'; } }, 6000);
  }

  const dialogos = crearDialogos(raiz, () => vista.contentDOM);
  const { modal, confirmar, pedirNuevo } = dialogos;
  crearExploradorFtp({ panel: ftpPanel, dialogos, abrir: abrirRemoto, signal: vida.signal, categoria, ICONO, collator, menu: (...a) => mostrarMenu(...a) });
  const elegirFtp = () => { cambiarLateral('ftp'); ftpPanel.querySelector('button')?.focus(); };
  async function pedirTexto(titulo, etiqueta, valor = '', ok = 'Aceptar') {
    const campo = h('input', { class: 'aj-campo ed-campo', type: 'text', value: valor, 'aria-label': etiqueta, spellcheck: 'false', autocomplete: 'off' });
    const r = await modal({ titulo, cuerpoNodo: h('div', {}, h('label', { class: 'ed-modal-texto', texto: etiqueta }), campo),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: ok, valor: 'ok', principal: true }], enfocar: () => { setTimeout(() => { campo.focus(); campo.select(); }, 0); return campo; } });
    return r === 'ok' ? campo.value.trim() : null;
  }

  // ---------------------------------------------------------------- explorador
  const menus = { abierto: null };
  function cerrarMenu() { menus.abierto?.remove(); menus.abierto = null; }
  let crearNuevo = async () => {};
  const { cargarCarpeta, pintarArbol, alternarCarpeta, refrescarArbol, nuevo, renombrar, papelera, reenfocar, menuContextual } = crearExplorador({ E, api, h, ico, categoria, ICONO, unir, collator, arbol, raiz, decir, guardarSesion: (...a) => guardarSesion(...a), abrirCarpetaDialogo: (...a) => abrirCarpetaDialogo(...a), abrirArchivo, pintarTabs: (...a) => pintarTabs(...a), pintarEstado: (...a) => pintarEstado(...a), cerrarPestana, confirmar, pedirTexto, crearNuevo: (...a) => crearNuevo(...a), base, dirDe, letraCambio, claseCambio, tituloCambio, menus, cerrarMenu });

  // ---------------------------------------------------------------- proyecto y sesión
  const { pintarLateral, cambiarLateral, abrirProyecto, abrirCarpetaDialogo, abrirArchivoDialogo, crearNuevo: crearNuevoReal, leerJSON, guardarSesion } = crearProyecto({ E, guardarSesionPrincipal: !secundaria, abrirMapa: () => mapa.abrir(), medirVista: () => vista.requestMeasure(), pintarInicio: () => pintarInicio(), cargarCarpeta, decir, h, ico, base, api, unir, categoria, ICONO, collator, raiz, almacen, modal, pedirNuevo, confirmar, lenguajes: NOMBRES, pintarArbol, pintarPestanas: (...a) => pintarPestanas(...a), abrirArchivo, refrescarGit: (...a) => refrescarGit(...a), cargarHistorial: (...a) => cargarHistorial(...a), pintarBuscar: (...a) => pintarBuscar(...a), buscarPanel, refrescarArbol, nuevo, cabLateral, pestanasLat, arbol, gitPanel, ftpPanel, lateral });
  crearNuevo = crearNuevoReal;

  // ---------------------------------------------------------------- borradores
  const leerBorradores = () => leerJSON(BORRADORES, {});
  let tBorrador = null;
  // ¿Falló el último respaldo? Se avisa al empezar a fallar y al volver a andar, no en cada intento (va cada 1,2 s mientras se escribe).
  let borradorFallando = false;
  function programarBorrador() {
    if (secundaria) return;
    clearTimeout(tBorrador);
    tBorrador = setTimeout(() => {
      if (!aviso.hidden) return; // hay borradores de la sesión anterior esperando una decisión: no se tocan
      const b = {}; let total = 0;
      for (const t of E.pestanas) {
        if (!t.sucio || t.tipo !== 'texto' || t.remoto) continue;
        const texto = (t === E.activa ? vista.state : t.estado).doc.toString();
        total += texto.length; if (total > 2_000_000) { decir('Hay demasiado texto sin guardar para guardar borradores.', 'error'); break; }
        b[t.ruta] = { texto, version: t.version, fin_linea: t.finLinea, bom: t.bom, ts: Date.now() };
      }
      // Si no entra (localStorage tiene unos 5 MB por origen, compartidos con las preferencias del shell), se avisa: sin respaldo, una caída pierde lo no guardado.
      try {
        if (Object.keys(b).length) localStorage.setItem('solh.' + BORRADORES, JSON.stringify(b)); else localStorage.removeItem('solh.' + BORRADORES);
        if (borradorFallando) { borradorFallando = false; decir('Los borradores se vuelven a respaldar.'); }
      } catch {
        if (!borradorFallando) { borradorFallando = true; decir('No se pudieron respaldar los cambios sin guardar (falta lugar): guardalos para no perderlos.', 'error'); }
      }
    }, 1200);
  }
  function mostrarAvisoBorradores() {
    if (secundaria) return;
    const b = leerBorradores(), rutas = Object.keys(b);
    if (!rutas.length) { aviso.hidden = true; return; }
    aviso.hidden = false;
    aviso.replaceChildren(h('span', { texto: `Quedaron cambios sin guardar en ${rutas.length} archivo${rutas.length === 1 ? '' : 's'} de la sesión anterior: ${rutas.map(base).slice(0, 4).join(', ')}${rutas.length > 4 ? '…' : ''}.` }),
      h('button', { type: 'button', class: 'aj-boton principal', texto: 'Recuperar', onclick: async () => { aviso.hidden = true; for (const r of rutas) await abrirArchivo(r, { borrador: b[r] }); programarBorrador(); } }),
      h('button', { type: 'button', class: 'aj-boton', texto: 'Comparar con el disco', title: 'Abre cada borrador junto a la versión guardada para elegir bloque por bloque', onclick: async () => {
        aviso.hidden = true;
        // Se abre cada archivo y se combina el primero; los demás quedan recuperados para combinarlos luego (menú de la pestaña).
        for (const r of rutas) await abrirArchivo(r, { borrador: b[r] });
        programarBorrador();
        const t = E.pestanas.find(x => x.ruta === rutas[0] && x.tipo === 'texto'); if (t) await empezarCombinar(t);
      } }),
      h('button', { type: 'button', class: 'aj-boton', texto: 'Descartar', onclick: () => { try { localStorage.removeItem('solh.' + BORRADORES); } catch { /* nada */ } aviso.hidden = true; } }));
  }

  // ---------------------------------------------------------------- pestañas y documentos
  // Vista web: editor/vista_web.js. Cambios contra git y «Comparar y combinar»: editor/combinar.js.
  const vistaWebUI = crearVistaWeb({ E, activar, pintarTabs: (...a) => pintarTabs(...a), decir, signal: vida.signal, tabs, barraWeb, direccion, mensajeWeb, huecoWeb, dispositivosWeb, vigilar });
  const { abrirVistaWeb, abrirSitioWeb, editarDireccionWeb } = vistaWebUI;
  const { aplicarDiff, alternarDiff, empezarCombinar, pintarCombinar, terminarCombinar } = crearCombinar({ E, api, leerTexto, vista, CM, h, aviso, decir, activar, guardar, pintarEstado, mostrarAvisoBorradores });

  // Lenguajes cuyo paquete de CodeMirror ya trae sugerencias propias (variables, palabras clave, etiquetas, propiedades…).
  const CON_SUGERENCIAS = new Set(['js', 'mjs', 'cjs', 'jsx', 'ts', 'mts', 'tsx', 'html', 'htm', 'vue', 'css', 'py', 'sql', 'php', 'xml', 'svg']);
  function crearEstado(tab, texto, lenguaje) {
    return CM.EditorState.create({ doc: texto, extensions: extensiones({
      soloLectura: tab.soloLectura, lenguaje, palabras: !CON_SUGERENCIAS.has(claveLenguaje(tab.nombre)), compDiff: tab.compDiff, compLsp: tab.compLsp,
      guardar: () => guardar(tab), cerrar: () => cerrarPestana(tab),
      acciones: { definicion: () => codigo.definicion(), referencias: () => codigo.referencias(), renombrar: () => codigo.renombrar(), formatear: () => codigo.formatear(), terminal: () => paneles.alternarTerminal(), agente: () => paneles.alternarAgente() },
      gancho: u => {
        tab.estado = u.state;
        if (u.docChanged) {
          if (!tab.sucio) { tab.sucio = true; pintarTabs(); }
          programarBorrador();
          if (tab === E.activa && modoDe(tab) !== 'codigo') programarPrevia();
        }
        if (tab === E.activa && (u.docChanged || u.selectionSet || trajoDiagnosticos(u))) pintarEstado();
        if (tab.combinar && tab === E.activa && (u.docChanged || u.transactions.some(tr => tr.effects.length))) pintarCombinar(tab);
      },
    }) });
  }

  async function prepararTexto(tab, d, borrador) {
    tab.version = d?.version ?? borrador?.version ?? ''; tab.finLinea = d?.fin_linea ?? borrador?.fin_linea ?? 'LF'; tab.bom = d?.bom ?? borrador?.bom ?? false;
    tab.soloLectura = d?.solo_lectura ?? false;
    tab.lenguaje = await cargarLenguaje(tab.nombre);
    tab.compDiff = new CM.Compartment(); tab.diff = false; tab.compLsp = new CM.Compartment(); tab.lsp = undefined;
    tab.estado = crearEstado(tab, borrador ? borrador.texto : d.contenido, tab.lenguaje);
    tab.sucio = !!borrador;
  }

  async function leerTexto(tab) {
    if (!tab.remoto) return api('/api/editor/leer', { params: { ruta: tab.ruta } });
    const d = await operarTextoRemoto(tab.remoto, 'leer_texto', vida.signal);
    if (typeof d.contenido !== 'string') throw new Error('El servidor no confirmó la lectura.');
    return d;
  }

  async function abrirRemoto(remoto) {
    const { perfil } = remoto.conexion;
    const ruta = `${perfil.protocolo}://${perfil.id}/${unir(remoto.carpeta, remoto.nombre).replace(/^\//, '')}`;
    try {
      let tab = E.pestanas.find(t => t.ruta === ruta);
      if (!tab) {
        const nueva = { ruta, remoto, nombre: remoto.nombre, tipo: 'texto', sucio: false, scroll: 0 };
        await prepararTexto(nueva, await leerTexto(nueva));
        if (vida.signal.aborted) return;
        tab = E.pestanas.find(t => t.ruta === ruta) ?? nueva;
        if (tab === nueva) E.pestanas.push(tab);
      }
      tab.remoto = remoto;
      activar(tab);
    } catch (e) {
      if (!vida.signal.aborted) await dialogos.aviso('No se pudo abrir el archivo remoto', e.message);
    }
  }

  /** Solapa sin archivo, para salir de un sitio a toda la ventana: no existe en disco ni se guarda en la sesión, y hay una sola. */
  function abrirSolapaVacia() {
    let tab = E.pestanas.find(t => t.tipo === 'vacia');
    if (!tab) E.pestanas.push(tab = { tipo: 'vacia', ruta: 'solapa-vacia', nombre: 'Nueva solapa' });
    activar(tab);
  }

  async function abrirArchivo(ruta, opciones = {}) {
    let tab = E.pestanas.find(t => t.ruta === ruta);
    if (tab && opciones.borrador && tab.tipo === 'texto') {
      // La pestaña ya estaba abierta (sesión anterior): el borrador reemplaza lo leído del disco, y queda sin guardar.
      tab.estado = crearEstado(tab, opciones.borrador.texto, tab.lenguaje);
      tab.version = opciones.borrador.version || tab.version; tab.sucio = true;
      if (tab === E.activa) vista.setState(tab.estado);
    } else if (!tab) {
      tab = { ruta, nombre: base(ruta), tipo: tipoPorNombre(base(ruta)), sucio: false, scroll: 0 };
      if (tab.tipo === 'texto') {
        try { await prepararTexto(tab, await leerTexto(tab), opciones.borrador); }
        catch (e) {
          if (opciones.borrador && e.estado === 404) { await prepararTexto(tab, null, { ...opciones.borrador, version: '' }); }
          else { tab.tipo = 'info'; tab.mensaje = e.message; }
        }
      }
      // El archivo ocupa el lugar de la solapa vacía.
      const vacia = E.pestanas.findIndex(t => t.tipo === 'vacia');
      if (vacia < 0) E.pestanas.push(tab); else E.pestanas[vacia] = tab;
    }
    activar(tab);
    if (opciones.linea && tab.tipo === 'texto') irA(opciones.linea, opciones.columna);
    guardarSesion();
    return tab;
  }

  function irA(linea, columna = 1) {
    const doc = vista.state.doc, l = doc.line(Math.max(1, Math.min(doc.lines, linea)));
    const pos = Math.min(l.to, l.from + Math.max(0, columna - 1));
    vista.dispatch({ selection: { anchor: pos }, effects: CM.EditorView.scrollIntoView(pos, { y: 'center' }) });
    vista.focus();
  }

  function activar(tab, yaCerrado = false) {
    // Un diálogo de CodeMirror abierto (p. ej. «Ir a la línea») lee su estado al cerrarse: si ya se cambió de pestaña,
    // ese estado no lo tiene y CodeMirror falla. Se cierra primero y se cambia cuando terminó de cerrarse.
    const dialogo = !yaCerrado && tab !== E.activa && vista.dom.querySelector('.cm-dialog');
    if (dialogo) {
      dialogo.querySelector('.cm-dialog-close')?.click();
      setTimeout(() => activar(tab, true), 0); return;
    }
    if (E.activa && E.activa.tipo === 'texto' && E.activa !== tab) { E.activa.scroll = vista.scrollDOM.scrollTop; E.activa.estado = vista.state; }
    if (E.activa?.tipo === 'web' && E.activa !== tab) E.activa.editandoDireccion = false;
    E.activa = tab;
    docCuerpo.hidden = tab?.tipo !== 'texto';
    medios.hidden = !tab || ['texto', 'web', 'vacia'].includes(tab.tipo);
    inicio.hidden = !!tab;
    web.hidden = tab?.tipo !== 'web';
    vistaWebUI.pintarDispositivos();
    medios.replaceChildren();
    if (tab?.tipo === 'texto') {
      vista.setState(tab.estado);
      aplicarModo();
      vista.scrollDOM.scrollTop = tab.scroll || 0;
      vista.requestMeasure(); if (modoDe(tab) !== 'formato') vista.focus();
      if (!tab.remoto && !tab.lsp) iniciarLsp(tab);
    } else { barraMd.hidden = true; if (!medios.hidden) pintarMedios(tab); }
    pintarTabs(); pintarEstado(); pintarArbolActivo(); pintarInicio();
  }
  const pintarArbolActivo = () => arbol.querySelectorAll('.ed-nodo').forEach(n => n.classList.toggle('activa', n.dataset.ruta === E.activa?.ruta));
  const esMarkdown = tab => tab?.tipo === 'texto' && ['md', 'markdown'].includes(claveLenguaje(tab.nombre));
  const esHtml = tab => tab?.tipo === 'texto' && ['html', 'htm'].includes(claveLenguaje(tab.nombre));

  const pintarMedios = crearRenderMedios({ medios, h, ico, urlVer });



  const { pintarTabs, pintarPestanas } = crearPestanas({ E, abrirVistaWeb, editarDireccionWeb, barraWeb, menuPestana, menuNuevo, tabs, h, ico, categoria, ICONO, activar, cerrarPestana, pintarInicio, guardarSesion });

  async function cerrarPestana(tab = E.activa, sinPreguntar = false) {
    if (!tab) return true;
    if (tab.sucio && !sinPreguntar) {
      const r = await confirmar('Cambios sin guardar', `«${tab.nombre}» tiene cambios sin guardar.`, [
        { texto: 'Cancelar', valor: null }, { texto: 'No guardar', valor: 'no', peligro: true }, { texto: 'Guardar', valor: 'si', principal: true }]);
      if (r === null) return false;
      if (r === 'si' && !(await guardar(tab))) return false;
    }
    const i = E.pestanas.indexOf(tab);
    E.pestanas.splice(i, 1);
    if (tab.tipo === 'web') {
      vistaWebUI.cerrar(tab);
      direccion.setCustomValidity('');
    }
    if (E.activa === tab) { E.activa = null; const sig = E.pestanas[Math.min(i, E.pestanas.length - 1)]; if (sig) activar(sig); else { activar(null); } }
    pintarTabs(); programarBorrador(); guardarSesion();
    return true;
  }

  // ---------------------------------------------------------------- guardado seguro
  async function guardar(tab = E.activa) {
    if (!tab || tab.tipo !== 'texto') return true;
    if (tab.soloLectura) { decir('Este archivo es de solo lectura.', 'error'); return false; }
    if (tab.combinar) { await terminarCombinar(tab, true); return !tab.sucio; } // Ctrl+S mientras se combina = terminar y guardar
    if (tab.guardando) return tab.guardando;
    tab.guardando = guardarTexto(tab);
    try { return await tab.guardando; }
    finally { tab.guardando = null; }
  }
  async function guardarTexto(tab) {
    const documento = (tab === E.activa ? vista.state : tab.estado).doc;
    const texto = documento.toString();
    const formato = { fin_linea: tab.finLinea, bom: tab.bom };
    const intentar = forzar => tab.remoto
      ? operarTextoRemoto(tab.remoto, 'guardar_texto', vida.signal, { texto, version: tab.version, forzar, ...formato })
      : api('/api/editor/guardar', { metodo: 'POST', texto, params: { ruta: tab.ruta, version: tab.version, forzar: forzar ? '1' : '0', fin_linea: tab.finLinea, bom: tab.bom ? '1' : '0' } });
    try {
      let r = await intentar(false);
      if (r.conflicto) {
        const eleccion = await confirmar(tab.remoto ? 'El archivo cambió en el servidor' : 'El archivo cambió en el disco', `«${tab.nombre}» fue modificado por otro programa desde que lo abriste. Tu edición sigue intacta.`, [
          { texto: 'Cancelar', valor: null }, { texto: tab.remoto ? 'Recargar del servidor' : 'Recargar del disco', valor: 'recargar', peligro: true }, { texto: 'Comparar y combinar', valor: 'combinar' }, { texto: 'Sobrescribir', valor: 'forzar', principal: true }]);
        if (eleccion === 'combinar') { await empezarCombinar(tab); return false; }
        if (eleccion === 'forzar') r = await intentar(true);
        else if (eleccion === 'recargar') { await recargar(tab); return false; }
        else return false;
      }
      if (typeof r.version !== 'string') throw new Error('El servidor no confirmó el guardado.');
      tab.version = r.version;
      tab.sucio = !(tab === E.activa ? vista.state : tab.estado).doc.eq(documento);
      tab.externo = false;
      pintarTabs(); programarBorrador(); pintarEstado(); decir(tab.sucio ? 'Hay cambios nuevos sin guardar.' : tab.remoto ? 'Guardado en el servidor.' : 'Guardado.', 'ok');
      if (!tab.remoto) refrescarGit();
      return !tab.sucio;
    } catch (e) {
      decir(e.message, 'error');
      await confirmar('No se pudo guardar', e.message + ' Tu edición sigue abierta.', [{ texto: 'Aceptar', valor: 1, principal: true }]);
      return false;
    }
  }
  async function recargar(tab) {
    try {
      const d = await leerTexto(tab);
      tab.version = d.version; tab.finLinea = d.fin_linea; tab.bom = d.bom; tab.soloLectura = d.solo_lectura;
      tab.compDiff = new CM.Compartment(); tab.diff = false; tab.compLsp = new CM.Compartment(); tab.lsp = undefined;
      tab.estado = crearEstado(tab, d.contenido, tab.lenguaje); tab.sucio = false; tab.externo = false;
      if (tab === E.activa) { vista.setState(tab.estado); pintarPrevia(); if (!tab.remoto) iniciarLsp(tab); }
      pintarTabs(); programarBorrador(); pintarEstado(); decir(tab.remoto ? 'Recargado desde el servidor.' : 'Recargado desde el disco.', 'ok');
    } catch (e) { decir(e.message, 'error'); }
  }
  /** Guarda el contenido en otra ruta y la abre en una pestaña nueva; el archivo original no se toca. */
  async function guardarComo(tab = E.activa) {
    if (!tab || tab.tipo !== 'texto') return;
    if (tab.remoto) {
      const nombre = await pedirTexto('Guardar copia en el servidor', 'Nombre del archivo nuevo en la misma carpeta', tab.nombre, 'Guardar');
      if (!nombre || nombre === tab.nombre) return;
      const remoto = { ...tab.remoto, nombre };
      const texto = (tab === E.activa ? vista.state : tab.estado).doc.toString();
      try {
        const r = await operarTextoRemoto(remoto, 'guardar_texto', vida.signal,
          { texto, nuevo: true, fin_linea: tab.finLinea, bom: tab.bom });
        if (r?.ok !== true) throw new Error('El servidor no confirmó el guardado.');
        await abrirRemoto(remoto);
      } catch (e) { await dialogos.aviso('No se pudo guardar la copia remota', e.message); }
      return;
    }
    const destino = await pedirTexto('Guardar como', 'Ruta completa del archivo nuevo:', tab.ruta, 'Guardar');
    if (!destino || destino === tab.ruta) return;
    const texto = (tab === E.activa ? vista.state : tab.estado).doc.toString();
    const enviar = forzar => api('/api/editor/guardar', { metodo: 'POST', texto, params: { ruta: destino.startsWith('/') ? destino : unir(dirDe(tab.ruta), destino), version: '', forzar: forzar ? '1' : '0', fin_linea: tab.finLinea, bom: tab.bom ? '1' : '0' } });
    try {
      let r = await enviar(false);
      if (r.conflicto) {
        const ok = await confirmar('Ya existe un archivo con ese nombre', `¿Sobrescribir «${base(destino)}»?`, [{ texto: 'Cancelar', valor: null }, { texto: 'Sobrescribir', valor: 'si', peligro: true, principal: true }]);
        if (ok !== 'si') return;
        r = await enviar(true);
      }
      const nueva = destino.startsWith('/') ? destino : unir(dirDe(tab.ruta), destino);
      if (E.proyecto && nueva.startsWith(E.proyecto + '/')) await refrescarArbol();
      await abrirArchivo(nueva);
      decir(`Guardado como «${base(nueva)}». El original no se modificó.`, 'ok');
    } catch (e) { decir(e.message, 'error'); await confirmar('No se pudo guardar', e.message, [{ texto: 'Aceptar', valor: 1, principal: true }]); }
  }

  // Tamaño del texto (Ctrl + / Ctrl - / Ctrl 0) y ajuste de línea (Alt+Z); se recuerdan entre sesiones.
  let tamano = Number(almacen.leer('editor.fuente', '13')) || 13;
  const aplicarTamano = () => { raiz.style.setProperty('--ed-fuente', tamano + 'px'); vista.requestMeasure(); };
  function zoom(d) { tamano = d === 0 ? 13 : Math.min(28, Math.max(9, tamano + d)); almacen.guardar('editor.fuente', String(tamano)); aplicarTamano(); decir(`Tamaño del texto: ${tamano} px.`, 'ok'); }
  function alternarAjuste(forzar) {
    const on = forzar ?? !raiz.classList.contains('ed-ajuste');
    raiz.classList.toggle('ed-ajuste', on); almacen.guardar('editor.ajuste', on ? '1' : '0'); vista.requestMeasure();
    if (forzar === undefined) decir(on ? 'Ajuste de línea activado.' : 'Ajuste de línea desactivado.', 'ok');
  }

  /** Menú flotante: items = [[texto, acción, atajo?, deshabilitado?] | null (separador)]. */
  function mostrarMenu(items, x, y, alEscapar) {
    cerrarMenu();
    const m = h('div', { class: 'menu ed-menu', role: 'menu' }, items.map(it => it === null ? h('div', { class: 'ed-menu-sep', role: 'separator' }) :
      h('button', { type: 'button', role: 'menuitem', disabled: !!it[3], onclick: () => { cerrarMenu(); it[1](); } }, h('span', { texto: it[0] }), it[2] ? h('kbd', { texto: it[2] }) : null)));
    const r = raiz.getBoundingClientRect();
    raiz.append(m); menus.abierto = m;
    const alto = m.offsetHeight || items.length * 28;
    m.style.left = Math.max(0, Math.min(x - r.left, r.width - 240)) + 'px'; m.style.top = Math.max(0, Math.min(y - r.top, r.height - alto - 8)) + 'px';
    m.querySelector('button:not([disabled])')?.focus();
    m.addEventListener('keydown', e => { const bs = [...m.querySelectorAll('button:not([disabled])')], i = bs.indexOf(document.activeElement);
      if (e.key === 'Escape') { e.preventDefault(); cerrarMenu(); alEscapar?.(); }
      else if (e.key === 'ArrowDown') { e.preventDefault(); bs[(i + 1) % bs.length].focus(); } else if (e.key === 'ArrowUp') { e.preventDefault(); bs[(i - 1 + bs.length) % bs.length].focus(); } });
  }

  // Menú del botón derecho dentro del código.
  function menuCodigo(x, y) {
    const t = E.activa;
    if (t?.tipo !== 'texto') return;
    const conLsp = t.lsp?.estado === 'listo', sel = !vista.state.selection.main.empty, ro = t.soloLectura;
    const portapapeles = async (accion) => {
      vista.focus();
      try {
        if (accion === 'pegar') { const txt = await navigator.clipboard.readText(); vista.dispatch(vista.state.replaceSelection(txt), { userEvent: 'input.paste' }); return; }
        const r = vista.state.selection.main, txt = vista.state.sliceDoc(r.from, r.to);
        await navigator.clipboard.writeText(txt);
        if (accion === 'cortar') vista.dispatch({ changes: { from: r.from, to: r.to }, userEvent: 'delete.cut' });
      } catch { decir(accion === 'pegar' ? 'No se pudo leer el portapapeles: usa Ctrl+V.' : 'No se pudo usar el portapapeles: usa Ctrl+C / Ctrl+X.', 'error'); }
    };
    mostrarMenu([
      ['Ir a la definición', () => codigo.definicion(), 'F12', !conLsp],
      ['Buscar referencias', () => codigo.referencias(), 'Mayús+F12', !conLsp],
      ['Renombrar símbolo…', () => codigo.renombrar(), 'F2', !conLsp || ro],
      ['Formatear documento', () => codigo.formatear(), 'Mayús+Alt+F', ro || (!conLsp && !['json', 'jsonc'].includes(claveLenguaje(t.nombre)))],
      null,
      ['Cortar', () => portapapeles('cortar'), 'Ctrl+X', !sel || ro],
      ['Copiar', () => portapapeles('copiar'), 'Ctrl+C', !sel],
      ['Pegar', () => portapapeles('pegar'), 'Ctrl+V', ro],
      ['Seleccionar todo', () => { vista.focus(); CM.selectAll(vista); }, 'Ctrl+A'],
      null,
      ['Buscar y reemplazar', () => { vista.focus(); CM.openSearchPanel(vista); }, 'Ctrl+F'],
      ['Ir a la línea…', () => { vista.focus(); CM.gotoLine(vista); }, 'Ctrl+Alt+G'],
      ['Siguiente problema', () => { vista.focus(); CM.nextDiagnostic(vista); }, 'Ctrl+Mayús+M'],
    ], x, y, () => vista.focus());
  }
  cmHost.addEventListener('contextmenu', e => {
    e.preventDefault();
    const pos = vista.posAtCoords({ x: e.clientX, y: e.clientY });
    // Clic derecho fuera de la selección: el cursor va adonde se hizo clic (así «Ir a la definición» usa ese símbolo).
    if (pos != null) { const r = vista.state.selection.main; if (r.empty || pos < r.from || pos > r.to) vista.dispatch({ selection: { anchor: pos } }); }
    menuCodigo(e.clientX, e.clientY);
  });

  function menuPestana(t, x, y) {
    const items = [
      ['Cerrar', () => cerrarPestana(t), 'Ctrl+W'],
      ['Cerrar las demás', async () => { for (const o of [...E.pestanas]) if (o !== t && !(await cerrarPestana(o))) return; }],
      ['Cerrar todas', async () => { for (const o of [...E.pestanas]) if (!(await cerrarPestana(o))) return; }],
      null,
      ...(t.tipo === 'texto' ? [['Guardar', () => guardar(t), 'Ctrl+S'], ['Guardar como…', () => guardarComo(t), 'Ctrl+Mayús+S'], [t.remoto ? 'Comparar con el servidor' : 'Comparar con el disco', () => empezarCombinar(t), '', !!t.combinar], null] : []),
      ...(t.tipo === 'web' ? [
        ['Copiar URL', () => navigator.clipboard?.writeText(t.url).catch(() => decir('No se pudo copiar la URL.', 'error')), '', !t.url],
      ] : t.tipo === 'vacia' ? [] : t.remoto ? [
        ['Copiar ruta remota', () => navigator.clipboard?.writeText(unir(t.remoto.carpeta, t.nombre)).catch(() => decir('No se pudo copiar la ruta.', 'error'))],
      ] : [
        ['Copiar ruta', () => navigator.clipboard?.writeText(t.ruta).then(() => decir('Ruta copiada.'), () => decir('No se pudo copiar la ruta.', 'error'))],
        ['Mostrar en Archivos', () => document.dispatchEvent(new CustomEvent('solh:ubicar-archivos', { detail: dirDe(t.ruta) }))],
        ['Mencionar al agente de IA', () => { activar(t); paneles.mencionarActivo(); }],
      ]),
    ];
    mostrarMenu(items, x, y, () => tabs.querySelector('[aria-selected="true"]')?.focus());
  }

  /** Menú del «+» de las pestañas: cargar una URL (Vista web) o crear un archivo de texto plano. */
  function menuNuevo(x, y) {
    mostrarMenu([['Cargar una URL…', () => abrirVistaWeb()], ['Nuevo archivo de texto…', () => crearNuevo('archivo'), 'Ctrl+N']], x, y, () => tabs.querySelector('.ed-tab-mas')?.focus());
  }

  /** Cierra la carpeta: pregunta por los cambios sin guardar, cierra las pestañas y vuelve a la pantalla de inicio (con los recientes). */
  let cerrando = false;
  async function cerrarProyecto() {
    if (!E.proyecto || cerrando) return;
    cerrando = true;
    try {
      const sucias = E.pestanas.filter(t => t.sucio);
      if (sucias.length) {
        const r = await confirmar('Cerrar proyecto', `Hay cambios sin guardar en: ${sucias.map(t => t.nombre).slice(0, 6).join(', ')}${sucias.length > 6 ? '…' : ''}.`, [
          { texto: 'Cancelar', valor: null }, { texto: 'Cerrar sin guardar', valor: 'no', peligro: true }, { texto: 'Guardar y cerrar', valor: 'si', principal: true }]);
        if (r === null) return;
        if (r === 'si' && !(await guardarTodo())) return;
      }
      if (mapa.visible()) mapa.cerrar();
      for (const t of [...E.pestanas]) await cerrarPestana(t, true);
      Object.assign(E, { proyecto: null, arbol: new Map(), abiertas: new Set(), indice: null, git: null, gitMapa: new Map(), historial: null, mensajeCommit: '' });
      activar(null); pintarLateral(); pintarArbol(); pintarGit(); pintarBuscar(); guardarSesion();
      (raiz.querySelector('.ed-ini-principal') ?? raiz).focus?.();
      decir('Proyecto cerrado.', 'ok');
    } finally { cerrando = false; }
  }

  async function guardarTodo() { for (const t of E.pestanas) if (t.sucio && !(await guardar(t))) return false; return true; }

  // Cambios hechos por otros programas y vigilancia de la carpeta del proyecto: editor/externos.js
  const { verificarExternos, cerrar: cerrarExternos } = crearExternos({ E, api, raiz, aviso, h, decir, dirDe, recargar, pintarTabs, pintarArbol, cargarCarpeta, refrescarArbol, empezarCombinar, refrescarGit: (...a) => refrescarGit(...a), signal: vida.signal });

  // ---------------------------------------------------------------- Markdown
  const { programarPrevia, pintarPrevia, alternarVistaPrevia, alternarFormato, aplicarModo, modoDe, cerrar: cerrarPrevia } = crearVistaPrevia({ E, h, previa, docCuerpo, barraMd, vista, renderizarMarkdown, esMarkdown, esHtml, relativa, rutaRelativa, abrirArchivo, decir, pintarEstado });

  // ---------------------------------------------------------------- búsqueda de archivos (Ctrl+P) y de texto
  const { abrirRapido, pintarBuscar } = crearBusqueda({ E, api, h, base, dirDe, unir, modal, raiz, decir, abrirCarpetaDialogo, abrirArchivo, buscarPanel });

  // ---------------------------------------------------------------- git

  const { refrescarGit, pintarGit, cargarHistorial, menuRamas, sincronizar, accionGit } = crearGit({ E, modal, raiz, api, unir, h, ico, base, dirDe, letraCambio, claseCambio, tituloCambio, gitPanel, decir, confirmar, papelera, abrirArchivo, alternarDiff, recargar, pintarLateral, pintarArbol, pintarEstado, aplicarDiff, pedirTexto, menus, cerrarMenu, refrescarArbol, verificarExternos, hace });



  // ---------------------------------------------------------------- arrastrar y soltar (mover en el explorador, copiar desde Archivos, abrir al soltar)
  crearArrastre({ E, api, arbol, cuerpo, abrirArchivo, cargarCarpeta, pintarArbol, pintarTabs, pintarEstado, guardarSesion, decir, confirmar, base, dirDe, signal: vida.signal });

  // ---------------------------------------------------------------- mapa del proyecto (archivos, símbolos y dependencias)
  const mapa = crearMapa({ E, h, ico, api, cuerpo, abrirArchivo, decir });

  // ---------------------------------------------------------------- terminal (abajo) y agente de IA (derecha)
  const paneles = crearPaneles({ E, h, ico, api, raiz, principal, estado, decir, almacen, vista, modal, confirmar, abrirArchivo });

  // ---------------------------------------------------------------- acciones de código (definición, referencias, renombrar, formatear)
  const codigo = crearAccionesCodigo({ E, vista, h, base, dirDe, abrirArchivo, activar, irA, decir, modal, confirmar, pedirTexto, pintarTabs, programarBorrador, raiz });

  // ---------------------------------------------------------------- tema claro u oscuro del código
  function alternarTema(forzar) {
    const claro = forzar ?? !temaEsClaro();
    const efecto = usarTemaClaro(claro);
    for (const t of E.pestanas) if (t.tipo === 'texto' && t !== E.activa) t.estado = t.estado.update({ effects: efecto }).state;
    if (E.activa?.tipo === 'texto') vista.dispatch({ effects: efecto });
    raiz.classList.toggle('ed-claro', claro);
    almacen.guardar('editor.tema', claro ? 'claro' : 'oscuro');
    if (forzar === undefined) decir(claro ? 'Tema claro.' : 'Tema oscuro.', 'ok');
  }

  // ---------------------------------------------------------------- paleta de comandos
  // Paleta de comandos: editor/comandos.js
  const comandos = crearComandos({ E, elegirFtp, abrirArchivoDialogo, abrirCarpetaDialogo, abrirRapido, alternarAjuste, alternarDiff, alternarFormato, alternarTema, alternarVistaPrevia, cambiarLateral, cerrarPestana, cerrarProyecto, codigo, crearNuevo: (...a) => crearNuevo(...a), decir, empezarCombinar, esHtml, esMarkdown, guardar, guardarComo, guardarTodo, mapa, modoDe, paneles, pintarLateral, refrescarArbol, vista, zoom });
  // ---------------------------------------------------------------- servidores de lenguaje (LSP)
  const { iniciarLsp, reiniciarLsp, dialogoErrorLsp, dialogoInstalar } = crearInterfazLsp({ E, dirDe, h, api, pintarEstado, decir, vista, modal, confirmar, signal: vida.signal });

  // ---------------------------------------------------------------- estado, inicio y atajos
  barraEstado = crearBarraEstado({ E, vista, estado, h, ico, CM, nombreLenguaje, contarProblemas, dialogoInstalar, dialogoErrorLsp, alternarDiff, menuRamas });

  // Pantalla de inicio: editor/inicio.js. `pintarInicio` queda como función declarada porque crearProyecto y crearPestanas
  // la reciben antes de esta línea.
  const inicioUI = crearInicio({ E, abrirArchivoDialogo, abrirCarpetaDialogo, abrirProyecto, comandos, crearNuevo: (...a) => crearNuevo(...a), inicio, lateral, leerJSON, modal, raiz });
  function pintarInicio() { inicioUI.pintar(); }

  // Atajos de teclado: editor/atajos.js
  crearAtajos({ E, abrirCarpetaDialogo, abrirRapido, activar, alternarAjuste, alternarVistaPrevia, arbol, cambiarLateral, cerrarPestana, comandos, crearNuevo: (...a) => crearNuevo(...a), decir, guardar, guardarComo, guardarTodo, mapa, modal, paneles, pintarLateral, raiz, vista, zoom });

  function cerrarEditor() {
    vida.abort();
    clearTimeout(E.mensajeTimer);
    clearTimeout(tBorrador);
    cerrarPrevia();
    cerrarExternos();
    vistaWebUI.cerrar();
    vista.destroy();
    editoresAbiertos.delete(editor);
    if (!editoresAbiertos.size) {
      cerrarLsp();
      delete window.solhEditor;
    }
    return paneles.cerrar();
  }

  // Otras partes del shell preguntan si hay cambios sin guardar (p. ej. antes de apagar).
  const editor = { pendientes: () => E.pestanas.filter(t => t.sucio).map(t => t.nombre), guardarTodo };

  // ---------------------------------------------------------------- arranque
  aplicarTamano(); alternarAjuste(almacen.leer('editor.ajuste', '0') === '1');
  if (almacen.leer('editor.tema', 'oscuro') === 'claro') alternarTema(true);
  // ---------------------------------------------------------------- barra de actividad: editor/actividad.js
  crearBarraActividad({ E, raiz, lateral, pestanasLat, tabs, h, ico, cambiarLateral, pintarLateral, vista, mapa, decir, paneles, abrirCarpetaDialogo, abrirSitioWeb, abrirSolapaVacia, signal: vida.signal });
  pintarLateral(); pintarArbol(); pintarTabs(); pintarEstado(); pintarInicio();
  const sesion = secundaria ? null : leerJSON('editor.sesion', null);
  // Al arrancar el sistema el servicio del Editor se inicia con la primera petición y puede tardar (503, o la conexión aún sin atender): se reintenta unos segundos
  // en vez de abrir la ventana vacía y obligar a un segundo clic.
  const reintentar = async (f, veces = 6) => {
    for (let i = 0; ; i++) {
      try { return await f(); } catch (e) {
        if (i >= veces || (e?.estado && e.estado !== 502 && e.estado !== 503)) throw e;
        await new Promise(r => setTimeout(r, 1000));
      }
    }
  };
  // Sin proyecto guardado, el Editor arranca con ~/Proyectos abierto (la imagen ya trae la carpeta; si falta, se crea).
  // Las ventanas secundarias no restauran la sesión, pero también abren ~/Proyectos en vez de la pantalla de inicio.
  let inicial = sesion?.proyecto;
  if (!inicial) {
    const casa = (await api('/api/archivos/lugares').catch(() => []))[0]?.ruta;
    if (casa) {
      inicial = unir(casa, 'Proyectos');
      try { await reintentar(() => cargarCarpeta(inicial)); } catch { await api('/api/editor/crear', { metodo: 'POST', params: { ruta: inicial, tipo: 'carpeta' } }).catch(() => { inicial = null; }); }
    }
  }
  if (inicial) {
    await reintentar(() => cargarCarpeta(inicial)).catch(() => {}); // calienta el servicio; si sigue sin responder, abrirProyecto avisa del error
    await abrirProyecto(inicial);
    // sin sesión guardada (usuario nuevo) se abre ~/Proyectos y no hay carpetas desplegadas
    for (const r of (sesion?.abiertas ?? [])) { if (E.arbol.has(dirDe(r)) || r === E.proyecto) E.abiertas.add(r); }
    for (const r of [...E.abiertas]) { try { await cargarCarpeta(r); } catch { E.abiertas.delete(r); } }
    pintarArbol();
  }
  for (const r of (sesion?.pestanas ?? [])) { try { await abrirArchivo(r); } catch { /* ya no existe */ } }
  if (sesion?.activa) { const t = E.pestanas.find(x => x.ruta === sesion.activa); if (t) activar(t); }
  mostrarAvisoBorradores();
  editoresAbiertos.add(editor);
  window.solhEditor = {
    pendientes: () => [...editoresAbiertos].flatMap(e => e.pendientes()),
    async guardarTodo() {
      for (const e of editoresAbiertos) if (!(await e.guardarTodo())) return false;
      return true;
    },
  };

  return {
    // Archivos («Abrir como proyecto», abrir un archivo de texto) llega por solh:abrir-editor, que el Editor declara en su manifiesto («atiende»).
    cerrar: cerrarEditor,
    confirmarCierre: secundaria ? async () => {
      const pendientes = editor.pendientes();
      if (!pendientes.length) return true;
      const r = await confirmar('Cambios sin guardar', 'Esta ventana tiene cambios sin guardar.', [
        { texto: 'Cancelar', valor: null },
        { texto: 'Descartar', valor: 'descartar', peligro: true },
        { texto: 'Guardar todo', valor: 'guardar', principal: true },
      ]);
      return r === 'descartar' || (r === 'guardar' && await guardarTodo());
    } : undefined,
    abrirProyecto: ruta => abrirProyecto(ruta),
    abrirArchivo: ruta => abrirArchivo(ruta),
    abrirRemoto,
    mostrar() {
      if (raiz.contains(document.activeElement)) return;
      if (E.activa?.tipo === 'texto') vista.focus();
      else (arbol.querySelector('.ed-nodo[tabindex="0"]') ?? raiz.querySelector('.ed-ini-principal'))?.focus();
      vista.requestMeasure();
      verificarExternos();
    },
  };
}
