// Tienda: programas para instalar o quitar y actualizaciones del sistema. El catálogo (profiles/kiosk/tienda/catalogo.json) y todas las
// operaciones con apt las maneja solhd; aquí solo se muestra, se pide y se sigue el avance de cada trabajo. Las herramientas para agentes
// (OpenSpec, REA, Gentle AI) se instalan igual desde aquí, pero en la carpeta personal y sin sudo (ver solhd/src/tienda.rs).
import { api, ErrorApi } from './api.js';
import { h, ico } from './dom.js';

const quitarAcentos = t => t.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().trim();
const mensaje = e => (e instanceof ErrorApi ? e.message : 'Ocurrió un error inesperado.');

/** Color de la ficha de un programa: el del catálogo o uno estable derivado de su id. */
function colorDe(app) {
  if (app.color) return app.color;
  let n = 0;
  for (const c of app.id) n = (n * 31 + c.charCodeAt(0)) >>> 0;
  return `hsl(${n % 360} 55% 45%)`;
}

export async function montar(contenedor, { sincronizarComplementos }) {
  const T = { datos: null, act: null, vista: 'inicio', busqueda: '', detalle: null, trabajo: null, confirmar: null, error: '', cargando: true };
  let temporizador = null;

  const buscador = h('input', { type: 'search', class: 'tn-buscar', placeholder: 'Buscar programas', 'aria-label': 'Buscar programas',
    oninput: () => { T.busqueda = buscador.value; T.detalle = null; pintar(); } });
  const lateral = h('nav', { class: 'tn-lateral', 'aria-label': 'Secciones de la Tienda' });
  const titulo = h('h2', { class: 'tn-titulo' });
  const cuerpo = h('div', { class: 'tn-cuerpo' });
  const avisoError = h('p', { class: 'tn-error', role: 'alert', hidden: true });
  const panelTrabajo = h('section', { class: 'tn-trabajo', 'aria-label': 'Operación en curso', hidden: true });
  // Se actualizó el núcleo de SOLH (solhd, el shell…): la sesión sigue corriendo el código viejo hasta que se reinicie.
  const avisoReinicio = h('section', { class: 'tn-reinicio', role: 'status', hidden: true });
  const principal = h('div', { class: 'tn-principal' }, h('header', { class: 'tn-cab' }, titulo), avisoReinicio, avisoError, cuerpo, panelTrabajo);
  const raiz = h('div', { class: 'tn' }, h('aside', { class: 'tn-barra' }, buscador, lateral), principal);
  contenedor.replaceChildren(raiz);

  // ---------------------------------------------------------------- datos
  async function cargar() {
    try {
      T.datos = await api('/api/tienda/catalogo');
      T.error = '';
      const estado = await api('/api/tienda/pendientes').catch(() => ({}));
      T.reinicio = Boolean(estado.reinicio);
      document.dispatchEvent(new CustomEvent('solh:tienda-pendientes', { detail: { n: T.datos.actualizaciones ?? 0, reinicio: T.reinicio } }));
    } catch (e) { T.error = mensaje(e); }
    T.cargando = false;
    pintar();
    pintarReinicio();
  }
  function pintarReinicio() {
    avisoReinicio.hidden = !T.reinicio;
    if (!T.reinicio) return;
    const aviso = h('p', { texto: 'SOLH se actualizó. Reinicia la sesión para estrenar la versión nueva: se cerrarán las aplicaciones abiertas, así que guarda antes lo que tengas.' });
    const boton = h('button', { type: 'button', class: 'tn-boton principal', texto: T.confirmarReinicio ? 'Sí, reiniciar la sesión ahora' : 'Reiniciar la sesión', onclick: async () => {
      if (!T.confirmarReinicio) { T.confirmarReinicio = true; pintarReinicio(); return; }
      boton.disabled = true;
      try { await api('/api/sesion/reiniciar-sesion', { metodo: 'POST' }); boton.textContent = 'Reiniciando la sesión…'; }
      catch (e) { T.confirmarReinicio = false; T.error = mensaje(e); pintar(); pintarReinicio(); }
    } });
    avisoReinicio.replaceChildren(aviso, boton);
  }
  async function cargarActualizaciones() {
    try { T.act = await api('/api/tienda/actualizaciones'); T.error = ''; } catch (e) { T.error = mensaje(e); }
    pintar();
  }

  const ocupado = () => Boolean(T.trabajo && !T.trabajo.fin);

  /** Lanza una operación y sigue su avance hasta que termina; al final vuelve a leer el estado. */
  async function operar(ruta, params, descripcion) {
    if (ocupado()) return;
    T.confirmar = null;
    T.error = '';
    T.trabajo = { titulo: descripcion, lineas: [], total: 0, fin: false, ok: false, abierto: true };
    pintar();
    try {
      const { trabajo } = await api('/api/tienda/' + ruta, { metodo: 'POST', params });
      await seguir(trabajo);
    } catch (e) {
      T.trabajo = { ...T.trabajo, fin: true, ok: false, lineas: [...T.trabajo.lineas, mensaje(e)] };
    }
    pintar();
    // Registra las aplicaciones en el menú antes de mostrar «Abrir» en el catálogo.
    await sincronizarComplementos();
    await Promise.all([cargar(), cargarActualizaciones()]);
    if (T.trabajo?.fin && T.trabajo.ok) { clearTimeout(temporizador); temporizador = setTimeout(() => { if (T.trabajo?.ok) { T.trabajo = null; pintar(); } }, 7000); }
  }

  async function seguir(id) {
    for (;;) {
      const r = await api('/api/tienda/trabajo', { params: { id, desde: T.trabajo.total } });
      T.trabajo.lineas.push(...r.lineas);
      T.trabajo.total = r.total;
      T.trabajo.fin = r.fin;
      T.trabajo.ok = r.ok;
      pintarTrabajo();
      // Aunque se cierre la ventana se sigue consultando hasta el final: al terminar, `operar` registra en el menú lo instalado.
      if (r.fin) return;
      await new Promise(res => setTimeout(res, 600));
    }
  }

  const instalar = a => operar('instalar', { id: a.id }, `Instalando ${a.nombre}`);
  const quitar = a => operar('quitar', { id: a.id }, `Quitando ${a.nombre}`);
  const actualizar = a => operar('actualizar', { id: a.id }, `Actualizando ${a.nombre}`);
  async function abrir(a) {
    if (a.app) { document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: a.app } })); return; } // un complemento: se abre dentro del shell
    try { await api('/api/tienda/abrir', { metodo: 'POST', params: { id: a.id } }); T.error = ''; } catch (e) { T.error = mensaje(e); }
    pintar();
  }

  // ---------------------------------------------------------------- piezas
  const ficha = (a, grande = false) => h('span', { class: 'tn-ficha' + (grande ? ' grande' : ''), style: `--c:${colorDe(a)}`, 'aria-hidden': 'true' },
    a.icono ? ico(a.icono) : h('b', { texto: a.nombre[0] }));

  function estadoDe(a) {
    if (a.actualizable) return h('span', { class: 'tn-etiqueta actualizar', texto: 'Actualización' });
    if (a.instalado) return h('span', { class: 'tn-etiqueta instalado' }, ico('hecho'), 'Instalado');
    return null;
  }

  const tarjeta = a => h('button', { type: 'button', class: 'tn-tarjeta', onclick: () => { T.detalle = a.id; pintar(); } },
    ficha(a), h('span', { class: 'tn-tarjeta-texto' }, h('strong', { texto: a.nombre }), h('small', { texto: a.descripcion })), estadoDe(a));

  const rejilla = apps => apps.length ? h('div', { class: 'tn-rejilla' }, ...apps.map(tarjeta)) : h('p', { class: 'tn-vacio', texto: 'No hay programas para mostrar.' });
  const seccion = (texto, apps) => apps.length ? h('section', { class: 'tn-seccion' }, h('h3', { texto }), rejilla(apps)) : null;

  function boton(texto, clase, accion, desactivado = false, iconoNombre = null) {
    return h('button', { type: 'button', class: 'tn-boton ' + clase, disabled: desactivado || ocupado(), onclick: accion }, iconoNombre ? ico(iconoNombre) : null, texto);
  }

  // ---------------------------------------------------------------- vistas
  function vistaDetalle(a) {
    const cat = T.datos.categorias.find(c => c.id === a.categoria)?.nombre ?? '';
    const confirmando = T.confirmar === a.id;
    const acciones = [];
    if (!a.instalado) acciones.push(boton('Instalar', 'principal', () => instalar(a), false, 'descargas'));
    else {
      if (a.abrible) acciones.push(boton('Abrir', 'principal', () => abrir(a)));
      if (a.actualizable) acciones.push(boton('Actualizar', a.abrible ? '' : 'principal', () => actualizar(a), false, 'actualizar'));
      // Herramientas para agentes: solhd consulta su última versión al buscar actualizaciones y marca «actualizable» si hay una más nueva.
      // Las que no tienen versión que consultar conservan «Actualizar a la última», que vuelve a correr su instalador.
      if (a.herramienta && !a.version_consultable) acciones.push(boton('Actualizar a la última', '', () => actualizar(a), false, 'actualizar'));
      if (confirmando) {
        acciones.push(h('span', { class: 'tn-confirmar', role: 'group', 'aria-label': 'Confirmar' }, h('span', { texto: `¿Quitar ${a.nombre}?` }),
          boton('Quitar', 'peligro', () => quitar(a)), boton('Cancelar', '', () => { T.confirmar = null; pintar(); })));
      } else acciones.push(boton('Quitar', 'peligro-suave', () => { T.confirmar = a.id; pintar(); }));
    }
    return h('article', { class: 'tn-detalle' },
      h('button', { type: 'button', class: 'tn-volver', onclick: () => { T.detalle = null; T.confirmar = null; pintar(); } }, ico('atras'), 'Volver'),
      h('div', { class: 'tn-detalle-cab' }, ficha(a, true), h('div', {}, h('h3', { texto: a.nombre }), h('p', { class: 'tn-cat', texto: cat }))),
      h('p', { class: 'tn-desc', texto: a.descripcion }),
      h('div', { class: 'tn-acciones' }, ...acciones),
      h('dl', { class: 'tn-datos' },
        h('dt', { texto: 'Estado' }), h('dd', { texto: a.instalado ? (a.actualizable ? `Instalado, hay una versión nueva (${a.version_nueva})` : 'Instalado') : 'No instalado' }),
        a.instalado && a.version ? [h('dt', { texto: 'Versión' }), h('dd', { texto: a.version })] : null,
        a.herramienta
          ? [h('dt', { texto: 'Dónde' }), h('dd', { texto: 'En tu carpeta personal, sin permisos de administrador. Se usa desde la Terminal o el panel de agentes del Editor (Ctrl+I).' })]
          : [h('dt', { texto: 'Paquetes' }), h('dd', { texto: a.paquetes.join(', ') })]),
      ocupado() ? h('p', { class: 'tn-nota', texto: 'Hay una operación en curso: los botones se activan cuando termine.' }) : null);
  }

  function vistaActualizaciones() {
    const act = T.act;
    const cantidad = act?.actualizaciones?.length ?? 0;
    const barra = h('div', { class: 'tn-barra-act' },
      boton('Buscar actualizaciones', '', () => operar('indices', {}, 'Buscando actualizaciones'), false, 'actualizar'),
      boton(cantidad ? `Actualizar todo (${cantidad})` : 'Actualizar todo', 'principal', () => operar('actualizar-todo', {}, 'Actualizando el sistema'), !cantidad, 'descargas'));
    let contenido;
    if (!act) contenido = h('p', { class: 'tn-vacio', texto: 'Cargando…' });
    else if (!act.indices && !cantidad) contenido = h('p', { class: 'tn-vacio', texto: 'Todavía no se buscaron actualizaciones. Pulsá «Buscar actualizaciones» (necesita internet).' });
    else if (!cantidad) contenido = h('p', { class: 'tn-vacio', texto: 'Todo está al día.' });
    else contenido = h('ul', { class: 'tn-lista-act' }, ...act.actualizaciones.map(u => h('li', {},
      h('span', { class: 'tn-act-nombre' }, h('strong', { texto: u.programa ?? u.paquete }), u.programa ? h('small', { texto: u.paquete }) : null),
      h('span', { class: 'tn-act-ver', texto: `${u.actual || '—'} → ${u.nueva}` }))));
    return h('div', {}, barra, contenido);
  }

  function pintarLateral() {
    const cats = T.datos?.categorias ?? [];
    const n = T.datos?.actualizaciones ?? 0;
    const item = (id, texto, iconoNombre, extra) => h('button', { type: 'button', class: 'tn-nav', 'aria-current': String(T.vista === id && !T.busqueda), onclick: () => { T.vista = id; T.busqueda = ''; buscador.value = ''; T.detalle = null; T.confirmar = null; pintar(); if (id === 'actualizaciones') cargarActualizaciones(); } },
      ico(iconoNombre), h('span', { texto }), extra);
    lateral.replaceChildren(
      item('inicio', 'Inicio', 'tienda'), item('instalado', 'Instalado', 'lista'),
      item('actualizaciones', 'Actualizaciones', 'actualizar', n ? h('span', { class: 'tn-contador', texto: String(n), 'aria-label': `${n} pendientes` }) : null),
      h('hr'), h('h4', { texto: 'Categorías' }), ...cats.map(c => item('cat:' + c.id, c.nombre, c.icono || 'files')));
  }

  function pintarTrabajo() {
    const t = T.trabajo;
    panelTrabajo.hidden = !t;
    if (!t) return;
    const estado = !t.fin ? 'En curso…' : t.ok ? 'Listo' : 'Falló';
    const registro = panelTrabajo.querySelector('.tn-registro');
    const abierto = registro ? !registro.hidden : t.abierto;
    panelTrabajo.className = 'tn-trabajo ' + (!t.fin ? 'activo' : t.ok ? 'ok' : 'falla');
    panelTrabajo.replaceChildren(
      h('div', { class: 'tn-trabajo-cab' },
        h('span', { class: 'tn-giro', 'aria-hidden': 'true' }), h('strong', { texto: t.titulo }), h('span', { class: 'tn-trabajo-estado', role: 'status', texto: estado }),
        h('button', { type: 'button', class: 'tn-boton', texto: abierto ? 'Ocultar detalles' : 'Ver detalles', onclick: () => { t.abierto = !abierto; pintarTrabajo(); } }),
        t.fin ? h('button', { type: 'button', class: 'tn-boton', 'aria-label': 'Cerrar', onclick: () => { T.trabajo = null; pintar(); } }, ico('cerrar')) : null),
      h('pre', { class: 'tn-registro', hidden: !abierto, texto: t.lineas.slice(-200).join('\n') }));
    const r = panelTrabajo.querySelector('.tn-registro');
    if (r && !r.hidden) r.scrollTop = r.scrollHeight;
  }

  function pintar() {
    pintarLateral();
    avisoError.hidden = !T.error;
    avisoError.textContent = T.error;
    pintarTrabajo();
    if (T.cargando) { titulo.textContent = 'Tienda'; cuerpo.replaceChildren(h('p', { class: 'tn-vacio', texto: 'Cargando el catálogo…' })); return; }
    if (!T.datos) { titulo.textContent = 'Tienda'; cuerpo.replaceChildren(h('p', { class: 'tn-vacio', texto: 'No se pudo cargar el catálogo.' })); return; }
    const apps = T.datos.apps;
    const detalle = apps.find(a => a.id === T.detalle);
    if (detalle) { titulo.textContent = detalle.nombre; cuerpo.replaceChildren(vistaDetalle(detalle)); return; }
    const q = quitarAcentos(T.busqueda);
    if (q) {
      titulo.textContent = `Resultados para «${T.busqueda.trim()}»`;
      cuerpo.replaceChildren(rejilla(apps.filter(a => quitarAcentos(`${a.nombre} ${a.descripcion} ${a.paquetes.join(' ')}`).includes(q))));
      return;
    }
    if (T.vista === 'actualizaciones') { titulo.textContent = 'Actualizaciones'; cuerpo.replaceChildren(vistaActualizaciones()); return; }
    if (T.vista === 'instalado') { titulo.textContent = 'Instalado'; cuerpo.replaceChildren(rejilla(apps.filter(a => a.instalado))); return; }
    if (T.vista.startsWith('cat:')) {
      const cat = T.datos.categorias.find(c => 'cat:' + c.id === T.vista);
      titulo.textContent = cat?.nombre ?? 'Categoría';
      cuerpo.replaceChildren(rejilla(apps.filter(a => cat && a.categoria === cat.id)));
      return;
    }
    titulo.textContent = 'Inicio';
    // `replaceChildren(null)` escribe el texto «null»: las secciones vacías se descartan.
    cuerpo.replaceChildren(...[
      seccion('Destacados', apps.filter(a => a.destacado)),
      ...T.datos.categorias.map(c => seccion(c.nombre, apps.filter(a => a.categoria === c.id && !a.destacado)))].filter(Boolean));
  }

  pintar();
  await Promise.all([cargar(), cargarActualizaciones()]);
  return { mostrar() { buscador.focus({ preventScroll: true }); } };
}
