import { elegirRutas } from '../../../dialogo-archivos.js';

/** Apertura de proyectos, sesión persistente y navegación del panel lateral. */
export function crearProyecto({ E, guardarSesionPrincipal = true, abrirMapa, medirVista, pintarInicio, cargarCarpeta, decir, h, ico, base, api, unir, categoria, ICONO, collator, raiz, almacen, modal, pedirNuevo, confirmar, lenguajes, pintarArbol, pintarPestanas, abrirArchivo, refrescarGit, cargarHistorial, pintarBuscar, buscarPanel, refrescarArbol, nuevo, cabLateral, pestanasLat, arbol, gitPanel, ftpPanel, lateral }) {
  /** «Abrir carpeta», «Abrir archivo» y la carpeta de «Nuevo»: con el selector único del shell (`elegirRutas`). Devuelve la ruta o null. */
  async function elegirRuta(modo, inicio, titulo, boton) {
    const [r] = await elegirRutas(modo === 'carpeta'
      ? { modo: 'carpeta', titulo: titulo ?? 'Abrir carpeta', boton: boton ?? 'Abrir esta carpeta', inicial: inicio, crearCarpeta: true }
      : { modo: 'abrir', titulo: titulo ?? 'Abrir archivo', inicial: inicio }) ?? [];
    return r ?? null;
  }

  function pintarLateral() {
    cabLateral.replaceChildren(
      h('button', { type: 'button', class: 'ed-proyecto', title: E.proyecto ? `${E.proyecto}\nClic para abrir otra carpeta` : 'Abrir una carpeta', onclick: () => abrirCarpetaDialogo() },
        ico('carpeta', 't-carpeta'), h('span', { texto: E.proyecto ? base(E.proyecto) || '/' : 'Abrir carpeta…' })),
      ...(E.proyecto ? [
        h('button', { type: 'button', class: 'fm-btn', title: 'Nuevo archivo', 'aria-label': 'Nuevo archivo', onclick: () => crearNuevo('archivo', E.proyecto) }, ico('archivo-mas')),
        h('button', { type: 'button', class: 'fm-btn', title: 'Nueva carpeta', 'aria-label': 'Nueva carpeta', onclick: () => crearNuevo('carpeta', E.proyecto) }, ico('carpeta-mas')),
        h('button', { type: 'button', class: 'fm-btn', title: 'Mapa del proyecto (Ctrl+Alt+M)', 'aria-label': 'Mapa del proyecto', onclick: () => abrirMapa() }, ico('enlace')),
        h('button', { type: 'button', class: 'fm-btn', title: 'Actualizar', 'aria-label': 'Actualizar el explorador', onclick: () => refrescarArbol() }, ico('actualizar')),
        h('button', { type: 'button', class: 'fm-btn', title: 'Ocultar panel lateral', 'aria-label': 'Ocultar panel lateral', onclick: ocultarLateral }, ico('cerrar'))] : []));
    pestanasLat.replaceChildren(...[['archivos', 'Archivos'], ['buscar', 'Buscar'], ['git', 'Cambios'], ['ftp', 'FTP']].map(([id, texto]) =>
      h('button', { type: 'button', role: 'tab', 'aria-selected': String(E.lateral === id), onclick: () => cambiarLateral(id) }, texto,
        id === 'git' && E.git?.cambios?.length ? h('span', { class: 'ed-contador', texto: String(E.git.cambios.length) }) : null)));
    arbol.hidden = E.lateral !== 'archivos'; buscarPanel.hidden = E.lateral !== 'buscar'; gitPanel.hidden = E.lateral !== 'git';
    ftpPanel.hidden = E.lateral !== 'ftp';
    cabLateral.hidden = E.lateral === 'ftp';
    const sinNada = !E.proyecto && !E.activa;
    raiz.classList.toggle('ed-sin-proyecto', sinNada);
    lateral.hidden = !E.panelLateral || (sinNada && E.lateral !== 'ftp');
  }
  function ocultarLateral() {
    E.panelLateral = false;
    pintarLateral();
    medirVista();
  }

  function cambiarLateral(id) {
    E.panelLateral = true; E.lateral = id; pintarLateral();
    if (id === 'buscar') { pintarBuscar(); buscarPanel.querySelector('input')?.focus(); }
    if (id === 'git') { refrescarGit().then(() => cargarHistorial()); }
  }

  async function abrirProyecto(ruta) {
    E.proyecto = ruta; E.arbol = new Map(); E.abiertas = new Set(); E.indice = null;
    try { await cargarCarpeta(ruta); } catch (e) { E.proyecto = null; decir(e.message, 'error'); pintarLateral(); pintarArbol(); return; }
    const rec = leerJSON('editor.recientes', []).filter(r => r !== ruta); rec.unshift(ruta);
    almacen.guardar('editor.recientes', JSON.stringify(rec.slice(0, 8)));
    pintarLateral(); pintarArbol(); pintarPestanas(); pintarInicio(); guardarSesion();
    refrescarGit();
  }
  async function abrirCarpetaDialogo() {
    const r = await elegirRuta('carpeta', E.proyecto ?? undefined);
    if (!r) return;
    await abrirProyecto(r);
    // Avisar al escritorio para que Archivos se abra/traiga al frente y navegue a la carpeta elegida.
    // No va en abrirProyecto: el menú de Archivos también lo llama y le robaría el foco al Editor.
    document.dispatchEvent(new CustomEvent('solh:ubicar-archivos', { detail: r }));
  }
  /** Nuevo: primero se elige la carpeta (aunque haya proyecto abierto), luego nombre y tipo en un solo modal. */
  async function crearNuevo(tipo, sugerencia) {
    const titulo = tipo === 'archivo' ? 'Nuevo archivo: elige la carpeta' : 'Nueva carpeta: elige dónde crearla';
    let dir = await elegirRuta('carpeta', sugerencia || E.proyecto || undefined, titulo, 'Elegir esta carpeta');
    if (!dir) return;
    for (;;) {
      const datos = await pedirNuevo({ tipo, dir, ico });
      if (!datos) return;
      if (datos.cambiar) {
        const otro = await elegirRuta('carpeta', dir, 'Cambiar carpeta', 'Elegir esta carpeta');
        if (!otro) return;
        dir = otro;
        continue;
      }
      const nombre = datos.extension ? `${datos.nombre}.${datos.extension}` : datos.nombre;
      // «Crear proyecto» / «Nueva carpeta» con un nombre como «a.php»: casi seguro quería un archivo.
      if (tipo === 'carpeta' && /\.(\w{1,6})$/.test(nombre) && lenguajes[nombre.split('.').pop().toLowerCase()]) {
        const r = await confirmar('¿Carpeta o archivo?', `«${nombre}» parece un archivo. ¿Crear una carpeta con ese nombre?`, [
          { texto: 'Cancelar', valor: null }, { texto: 'Crear carpeta', valor: 'carpeta' }, { texto: 'Crear archivo', valor: 'archivo', principal: true }]);
        if (!r) return;
        if (r === 'archivo') { const creado = await nuevo(dir, nombre, 'archivo'); return creado; }
      }
      const creada = await nuevo(dir, nombre, tipo);
      if (creada && !E.proyecto && tipo === 'carpeta') await abrirProyecto(creada);
      return;
    }
  }
  async function abrirArchivoDialogo() {
    const r = await elegirRuta('archivo', E.proyecto ?? undefined);
    if (r) await abrirArchivo(r);
  }

  const leerJSON = (clave, defecto) => { try { return JSON.parse(almacen.leer(clave, 'null')) ?? defecto; } catch { return defecto; } };
  function guardarSesion() {
    if (!guardarSesionPrincipal) return;
    almacen.guardar('editor.sesion', JSON.stringify({ proyecto: E.proyecto, abiertas: [...E.abiertas], pestanas: E.pestanas.filter(t => !t.eliminado && !t.remoto && !['web', 'vacia'].includes(t.tipo)).map(t => t.ruta), activa: ['web', 'vacia'].includes(E.activa?.tipo) || E.activa?.remoto ? null : E.activa?.ruta ?? null }));
  }


  return { pintarLateral, cambiarLateral, abrirProyecto, abrirCarpetaDialogo, abrirArchivoDialogo, crearNuevo, leerJSON, guardarSesion };
}
