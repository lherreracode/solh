// Docker: contenedores, imágenes, volúmenes, redes y proyectos (Dockerfile y Compose), sobre el motor local por su API.
// Hablar con el socket de Docker equivale a administrar el equipo: cada acción que cambia algo pasa por aquí con su confirmación.
import { api } from '../../api.js';
import { h, ico, almacen, bytes, hace } from '../../dom.js';
import { crearDialogos } from '../../dialogos.js';
import { elegirRutas } from '../../dialogo-archivos.js';

const SECCIONES = [
  ['contenedores', 'Contenedores', 'docker', 'Administra las aplicaciones y sus contenedores locales.'],
  ['imagenes', 'Imágenes', 'imagen', 'Descarga imágenes y crea contenedores a partir de ellas.'],
  ['volumenes', 'Volúmenes', 'disk', 'Gestiona el almacenamiento persistente de los contenedores.'],
  ['redes', 'Redes', 'red', 'Consulta y administra las redes que conectan tus contenedores.'],
  ['proyecto', 'Proyecto', 'carpeta', 'Construye imágenes con Dockerfile y administra servicios con Compose.'],
  ['operaciones', 'Operaciones', 'lista', 'Consulta el historial de acciones de Docker en SOLH.'],
];
const REDES_BASE = ['bridge', 'host', 'none'];
const nombreDe = c => (c.Names?.[0] ?? c.Id.slice(0, 12)).replace(/^\//, '');
const puertosDe = c => [...new Map((c.Ports ?? []).filter(p => p.PublicPort).map(p => [`${p.IP}:${p.PublicPort}:${p.PrivatePort}`, `${p.IP === '::' ? '[::]' : p.IP}:${p.PublicPort}→${p.PrivatePort}/${p.Type}`])).values()].join(', ');
const hacia = seg => hace(Date.now() - seg * 1000);

// Docker devuelve la marca inicial de forma inclusiva. Se cuenta cada aparición
// para conservar incluso mensajes idénticos registrados en el mismo nanosegundo.
function leerRegistros(texto) {
  const entradas = [];
  for (const linea of texto.match(/[^\n]*\n|[^\n]+$/g) ?? []) {
    const m = /^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)(?:\.(\d{1,9}))?Z /.exec(linea);
    if (m) {
      const segundos = Date.parse(m[1] + 'Z') / 1000;
      entradas.push({ marca: `${segundos}.${(m[2] ?? '').padEnd(9, '0')}`, texto: linea.slice(m[0].length) });
    } else if (entradas.length) entradas[entradas.length - 1].texto += linea;
    else entradas.push({ marca: null, texto: linea });
  }
  return entradas;
}

export async function montar(contenedor) {
  const D = { seccion: 'contenedores', estado: null, contenedores: [], imagenes: [], volumenes: [], redes: [], filtro: '', todos: true, detalle: null,
    ops: (() => { try { return JSON.parse(almacen.leer('docker.ops', '[]')); } catch { return []; } })(), carpeta: almacen.leer('docker.carpeta', ''), casa: '/', ocupado: false };
  const nav = h('nav', { class: 'dk-nav', 'aria-label': 'Secciones de Docker' });
  const pie = h('div', { class: 'dk-pie' });
  const cuerpo = h('div', { class: 'dk-cuerpo' });
  const marca = h('div', { class: 'dk-marca' }, ico('docker'), h('span', { texto: 'Docker local' }));
  const raiz = h('div', { class: 'dk' }, h('aside', { class: 'dk-lateral' }, marca, nav, pie), h('section', { class: 'dk-principal' }, cuerpo));
  contenedor.replaceChildren(raiz);
  const { modal, confirmar, aviso } = crearDialogos(raiz, () => nav);

  const llamar = (ruta, op = {}) => api('/api/docker/' + ruta, op);
  const registrar = (texto, ok = true) => { D.ops.unshift({ t: Date.now(), texto, ok }); D.ops = D.ops.slice(0, 100); almacen.guardar('docker.ops', JSON.stringify(D.ops)); if (D.seccion === 'operaciones') pintar(); };

  let visible = false;
  const sondeos = new Map();
  function detenerSondeo(s) {
    clearInterval(s.intervalo);
    s.intervalo = null;
  }
  function activarSondeo(s) {
    if (visible && s.intervalo === null) {
      s.intervalo = setInterval(() => {
        if (visible && raiz.isConnected && !document.hidden) s.consultar();
      }, s.cada);
    }
  }
  function quitarSondeo(clave) {
    const s = sondeos.get(clave);
    if (s) detenerSondeo(s);
    sondeos.delete(clave);
  }
  function programarSondeo(clave, cada, consultar) {
    quitarSondeo(clave);
    const s = { cada, consultar, intervalo: null };
    sondeos.set(clave, s);
    activarSondeo(s);
  }
  function cerrarDetalle() {
    D.detalle = null;
    quitarSondeo('detalle');
    quitarSondeo('cabecera');
  }

  // ---------------------------------------------------------------- datos
  async function cargarEstado() {
    try { D.estado = await llamar('estado'); } catch (e) { D.estado = { disponible: false, error: e.message }; }
  }
  async function cargar(quien = D.seccion) {
    if (!D.estado?.disponible) return;
    try {
      if (quien === 'contenedores' || quien === 'imagenes') D.contenedores = await llamar('contenedores');
      if (quien === 'imagenes') D.imagenes = await llamar('imagenes');
      if (quien === 'volumenes') D.volumenes = (await llamar('volumenes')).Volumes ?? [];
      if (quien === 'redes') D.redes = await llamar('redes');
      D.error = null;
    } catch (e) { D.error = e.message; }
    if (D.seccion === quien) pintar();
    pintarNav();
  }

  // ---------------------------------------------------------------- estructura
  let estadoEnPie;
  function pintarNav() {
    const n = { contenedores: D.contenedores.length, imagenes: D.imagenes.length, volumenes: D.volumenes.length, redes: D.redes.length };
    for (const [indice, [id, texto, icono]] of SECCIONES.entries()) {
      let item = nav.children[indice];
      if (!item) {
        item = h('button', { type: 'button', class: 'dk-nav-item', onclick: () => ir(id), title: texto, 'aria-label': texto }, ico(icono), h('span', { texto }), h('small'));
        nav.append(item);
      }
      item.classList.toggle('activa', D.seccion === id && !D.detalle);
      const actual = D.seccion === id ? 'page' : null;
      if (actual) item.setAttribute('aria-current', actual); else item.removeAttribute('aria-current');
      const contador = item.lastElementChild;
      const valor = n[id] ? String(n[id]) : '';
      if (contador.textContent !== valor) contador.textContent = valor;
      contador.hidden = !valor;
    }
    const e = D.estado;
    if (estadoEnPie === e && pie.firstChild) return;
    estadoEnPie = e;
    pie.replaceChildren(e?.disponible ? h('div', {}, h('span', { class: 'dk-punto marcha' }), ` Docker ${e.version}`, h('small', { texto: `${e.compose ? `Compose ${e.compose}` : 'sin Compose'} · ${e.cpus} CPU · ${bytes(e.memoria)}` }))
      : h('div', {}, h('span', { class: 'dk-punto' }), ' Sin motor'));
  }
  function ir(id) { D.seccion = id; cerrarDetalle(); cuerpo.replaceChildren(); pintarNav(); pintar(); cargar(id); }

  function barra(...hijos) { return h('div', { class: 'dk-barra' }, ...hijos.filter(Boolean)); }
  const boton = (texto, f, clase = '') => h('button', { type: 'button', class: 'aj-boton ' + clase, texto, onclick: f });
  const mini = (titulo, f, contenido, clase = '') => h('button', { type: 'button', class: 'dk-mini ' + clase, title: titulo, 'aria-label': titulo, onclick: e => { e.stopPropagation(); f(); } }, contenido);
  const vacio = (texto, detalle, ...acciones) => {
    const [, , icono] = SECCIONES.find(([id]) => id === D.seccion);
    return h('div', { class: 'dk-vacio' }, h('span', { class: 'dk-vacio-icono', 'aria-hidden': 'true' }, ico(icono)),
      h('strong', { texto }), detalle ? h('p', { texto: detalle }) : null, ...acciones);
  };
  const tabla = (cab, filas) => h('div', { class: 'dk-scroll' }, h('table', { class: 'dk-grilla dk-tabla' }, h('thead', {}, h('tr', {}, ...cab.map(c => h('th', { texto: c })))), h('tbody', {}, ...filas)));

  let listaActiva;
  function tablaActualizable(cabeceras, obtener, crearFila, crearVacio) {
    const panel = tabla(cabeceras, []);
    const cuerpoTabla = panel.querySelector('tbody');
    let filas = new Map(), vacia, sinContenedores;
    function actualizar() {
      const datos = obtener();
      if (!datos.length) {
        const sinDatos = D.seccion === 'contenedores' && !D.contenedores.length;
        if (!vacia || sinContenedores !== sinDatos) {
          vacia?.remove();
          vacia = crearVacio(); panel.append(vacia);
          sinContenedores = sinDatos;
        }
      } else if (vacia) { vacia.remove(); vacia = null; }
      cuerpoTabla.closest('table').hidden = !datos.length;
      const nuevas = new Map();
      const foco = document.activeElement;
      let recuperar;
      for (const [indice, dato] of datos.entries()) {
        let fila = filas.get(dato.clave);
        const firma = JSON.stringify(dato.visible);
        if (!fila || fila.firma !== firma) {
          const nodo = crearFila(dato);
          if (fila) {
            if (fila.nodo.contains(foco)) {
              recuperar = [...nodo.querySelectorAll('button')].find(b => b.title === (foco.dataset.tooltip ?? foco.title)) ?? nodo;
            }
            fila.nodo.replaceWith(nodo);
          }
          fila = { nodo, firma };
        }
        if (cuerpoTabla.children[indice] !== fila.nodo) cuerpoTabla.insertBefore(fila.nodo, cuerpoTabla.children[indice] ?? null);
        nuevas.set(dato.clave, fila);
      }
      for (const [clave, fila] of filas) if (!nuevas.has(clave)) fila.nodo.remove();
      filas = nuevas;
      if (recuperar) recuperar.focus({ preventScroll: true });
      else if (foco?.isConnected && cuerpoTabla.contains(foco) && document.activeElement !== foco) foco.focus({ preventScroll: true });
    }
    listaActiva = { seccion: D.seccion, error: D.error, panel, actualizar };
    actualizar();
    return panel;
  }

  function pintar() {
    const e = D.estado;
    if (!e) { cuerpo.replaceChildren(vacio('Conectando con Docker…')); return; }
    if (!e.disponible) { cuerpo.replaceChildren(pantallaSinMotor()); return; }
    if (D.detalle) return; // el detalle se pinta solo
    if (listaActiva?.seccion === D.seccion && listaActiva.error === D.error && cuerpo.contains(listaActiva.panel)) {
      listaActiva.actualizar();
      return;
    }
    listaActiva = null;
    const v = { contenedores: vistaContenedores, imagenes: vistaImagenes, volumenes: vistaVolumenes, redes: vistaRedes, proyecto: vistaProyecto, operaciones: vistaOperaciones }[D.seccion];
    const previo = cuerpo.querySelector('.dk-filtro');
    const foco = previo && document.activeElement === previo;
    const [, titulo, icono, descripcion] = SECCIONES.find(([id]) => id === D.seccion);
    const cabecera = h('header', { class: 'dk-cabecera' }, h('span', { class: 'dk-cabecera-icono', 'aria-hidden': 'true' }, ico(icono)),
      h('div', {}, h('h2', { texto: titulo }), h('p', { texto: descripcion })));
    cuerpo.replaceChildren(cabecera, ...[D.error ? h('div', { class: 'dk-error', role: 'alert' }, D.error) : null, v()].filter(Boolean));
    if (foco) { const n = cuerpo.querySelector('.dk-filtro'); n?.focus();  }
  }

  function pantallaSinMotor() {
    // Docker funciona sin root: cada usuario tiene su motor (docker-rootless.socket), que arranca solo al usarlo. Nunca se sugiere el grupo «docker»,
    // que equivale a ser administrador sin contraseña.
    const e = D.estado;
    const cmd = 'systemctl --user enable --now docker-rootless.socket\nsystemctl --user status docker-rootless.service';
    return h('div', { class: 'dk-sin' }, ico('docker', 'dk-sin-icono'), h('h2', { texto: 'Docker no está disponible' }),
      h('p', { class: 'aj-sub', texto: e.error }),
      h('p', { class: 'aj-sub', texto: 'El motor de Docker sin root arranca solo la primera vez que se usa. Si no arranca, ejecuta esto en una terminal (no hace falta ser administrador) y vuelve a comprobar:' }),
      h('pre', { class: 'dk-salida', texto: cmd }),
      h('p', { class: 'dk-nota', texto: 'Los contenedores corren con tus permisos, no con los del equipo: no se pueden publicar puertos menores a 1024.' }),
      h('div', { class: 'dk-botones' }, boton('Volver a comprobar', async () => { await cargarEstado(); pintarNav(); pintar(); cargar(); }, 'principal'), boton('Copiar los comandos', () => navigator.clipboard?.writeText(cmd))));
  }

  // ---------------------------------------------------------------- trabajos largos (descargas, compilación, compose)
  function seguirTrabajo(titulo, id, alTerminar) {
    const salida = h('pre', { class: 'dk-salida dk-consola', 'aria-live': 'polite' }), estado = h('p', { class: 'dk-nota', texto: 'En curso…' });
    let hecho = false, desde = 0, perdidas = 0;
    const avisoSalto = h('p', { class: 'dk-nota', hidden: true });
    const cerrar = () => raiz.querySelectorAll('.dk-trabajo').forEach(v => v.remove());
    const p = modal({ titulo, ancho: 760, cuerpoNodo: h('div', { class: 'dk-trabajo' }, avisoSalto, salida, estado), botones: [{ texto: 'Cerrar', valor: null }] });
    (async () => {
      while (!hecho && raiz.isConnected) {
        try {
          const r = await llamar('trabajo', { params: { id, desde: String(desde) } });
          if (r.lineas.length) {
            const abajo = salida.scrollTop + salida.clientHeight >= salida.scrollHeight - 8;
            const primera = r.primera ?? 0;
            if (primera > desde) {
              perdidas += primera - desde;
              avisoSalto.hidden = false;
              avisoSalto.textContent = `Líneas omitidas entre consultas: ${perdidas}.`;
            }
            // Cada nodo representa una línea y el servicio indica cuáles siguen en la ventana.
            const conservar = Math.max(0, desde - primera);
            while (salida.childNodes.length > conservar) salida.firstChild.remove();
            const lote = document.createDocumentFragment();
            for (const linea of r.lineas) lote.append(document.createTextNode(linea + '\n'));
            salida.append(lote);
            if (abajo) salida.scrollTop = salida.scrollHeight;
          }
          desde = r.total;
          if (r.fin) { hecho = true; decir(estado, r.ok ? 'Terminó bien.' : 'Terminó con errores.', r.ok ? 'ok' : 'error'); registrar(`${titulo}: ${r.ok ? 'correcto' : 'con errores'}`, r.ok); alTerminar?.(r.ok); }
        } catch (e) { hecho = true; decir(estado, e.message, 'error'); }
        if (!hecho) await new Promise(r => setTimeout(r, 700));
      }
    })();
    return p.then(() => { hecho = true; });
  }
  const decir = (n, t, c = '') => { n.className = 'dk-nota ' + c; n.textContent = t; };

  // ---------------------------------------------------------------- contenedores
  const estadoClase = s => ({ running: 'marcha', paused: 'pausa', restarting: 'error', dead: 'error', exited: '', created: '' })[s] ?? '';
  async function hacer(c, op, extra = {}) {
    const nombre = nombreDe(c);
    try { D.ocupado = true; await llamar('contenedor/accion', { metodo: 'POST', params: { id: c.Id, op, ...extra } }); registrar(`${op} · ${nombre}`); }
    catch (e) { registrar(`${op} · ${nombre}: ${e.message}`, false); await aviso('No se pudo completar', e.message); }
    D.ocupado = false; await cargar('contenedores');
  }
  async function borrarContenedor(c) {
    const f = h('input', { type: 'checkbox', id: 'dk-f', checked: c.State === 'running' }), v = h('input', { type: 'checkbox', id: 'dk-v' });
    const r = await modal({ titulo: `Eliminar «${nombreDe(c)}»`, cuerpoNodo: h('div', {}, h('p', { class: 'ed-modal-texto', texto: 'El contenedor se borra; la imagen no.' }),
      h('label', { class: 'dk-check', for: 'dk-f' }, f, 'Forzar si está en marcha'), h('label', { class: 'dk-check', for: 'dk-v' }, v, 'Borrar también sus volúmenes anónimos')),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Eliminar', valor: 'ok', peligro: true, principal: true }] });
    if (r === 'ok') { cerrarDetalle(); await hacer(c, 'remove', { forzar: f.checked ? '1' : '0', volumenes: v.checked ? '1' : '0' }); if (D.seccion === 'contenedores') { pintarNav(); pintar(); } }
  }
  function acciones(c) {
    const en = c.State === 'running', pa = c.State === 'paused';
    return h('span', { class: 'dk-acc' },
      en || pa ? null : mini('Iniciar', () => hacer(c, 'start'), ico('play')),
      en ? mini('Detener', () => hacer(c, 'stop'), ico('stop')) : null,
      en ? mini('Reiniciar', () => hacer(c, 'restart'), ico('actualizar')) : null,
      en ? mini('Pausar', () => hacer(c, 'pause'), '⏸') : null, pa ? mini('Reanudar', () => hacer(c, 'unpause'), ico('play')) : null,
      en ? mini('Abrir una terminal dentro del contenedor', () => document.dispatchEvent(new CustomEvent('solh:abrir-terminal', { detail: { contenedor: c.Id } })), ico('terminal')) : null,
      mini('Registros y detalle', () => abrirDetalle(c), ico('lista')),
      mini('Eliminar', () => borrarContenedor(c), ico('cerrar'), 'peligro'));
  }
  async function exponerPuertos() {
    let datos;
    try { datos = await llamar('exposiciones'); }
    catch (e) { await aviso('No se pudieron leer los puertos', e.message); return; }
    const todos = datos.contenedores.flatMap(c => c.puertos.map(p => ({ ...p, id: c.id, nombre: c.nombre })));
    if (!todos.length) {
      await aviso('No hay puertos para exponer', 'Inicia un contenedor que publique un puerto TCP (por ejemplo 8080:80 al crearlo).');
      return;
    }
    const libres = todos.filter(p => !p.externo);
    const abiertos = todos.filter(p => p.externo);
    const describir = p => `${p.nombre} · ${p.puerto}→${p.contenedor} · ${p.directo ? 'publicado a la red' : 'solo este equipo'}`;
    const direccion = puerto => `${datos.direccion ?? 'la dirección de este equipo'}:${puerto}`;
    const cual = h('select', { class: 'aj-select ed-campo', 'aria-label': 'Puerto a exponer' }, libres.map((p, i) => h('option', { value: String(i), texto: describir(p) })));
    const externo = h('input', { class: 'aj-campo ed-campo', type: 'number', min: '1024', max: '65535', 'aria-label': 'Puerto externo' });
    const clave = h('input', { class: 'aj-campo ed-campo', type: 'password', autocomplete: 'current-password', spellcheck: 'false', 'aria-label': 'Contraseña' });
    const ayuda = h('p', { class: 'ed-modal-texto' });
    function elegir() {
      const p = libres[Number(cual.value)];
      externo.disabled = p.directo;
      externo.value = p.directo ? p.puerto : p.puerto + (p.puerto + 10000 > 65535 ? -10000 : 10000);
      ayuda.textContent = p.directo ? 'Se abre ese mismo puerto en el cortafuegos.'
        : 'SOLH retransmite desde el puerto externo; el contenedor no verá la dirección del visitante.';
    }
    cual.addEventListener('change', elegir);
    const campo = (texto, control) => h('label', { class: 'dk-campo' }, h('span', { texto }), control);
    const lista = abiertos.map(p => {
      const fila = h('div', { class: 'dk-expuesto' }, h('span', { texto: `${p.nombre} · ${direccion(p.externo)} → ${p.contenedor}` }));
      const cerrar = boton('Cerrar', async () => {
        cerrar.disabled = true;
        try {
          await llamar('exposiciones/cerrar', { metodo: 'POST', params: { puerto: String(p.externo) } });
          registrar(`Cerrar puerto ${p.externo} · ${p.nombre}`);
          fila.replaceChildren(h('span', { texto: `Puerto ${p.externo} cerrado.` }));
        } catch (e) { cerrar.disabled = false; fila.append(h('span', { class: 'dk-nota error', texto: e.message })); }
      });
      fila.append(cerrar);
      return fila;
    });
    const formulario = libres.length ? [campo('Puerto del contenedor', cual), campo('Puerto externo', externo), campo('Tu contraseña', clave), ayuda] : [];
    if (libres.length) elegir();
    const cuerpoNodo = h('div', { class: 'dk-exponer' },
      h('p', { class: 'ed-modal-texto', texto: 'Otros equipos de la red podrán conectarse. El puerto se cierra solo si el contenedor se detiene, se reinicia o se borra.' }),
      lista, formulario);
    const r = await modal({ titulo: 'Exponer puertos', ancho: 560, cuerpoNodo,
      botones: [{ texto: libres.length ? 'Cancelar' : 'Aceptar', valor: null }, ...(libres.length ? [{ texto: 'Exponer', valor: 'ok', principal: true }] : [])] });
    if (r !== 'ok') return;
    const p = libres[Number(cual.value)];
    try {
      const res = await llamar('exposiciones', { metodo: 'POST', texto: JSON.stringify({ id: p.id, puerto: p.puerto, externo: Number(externo.value) || null, clave: clave.value }) });
      registrar(`Exponer puerto ${res.externo} · ${p.nombre}`);
      await aviso('Puerto expuesto', `Disponible en la red en ${direccion(res.externo)}.`);
    } catch (e) {
      registrar(`Exponer puerto · ${p.nombre}: ${e.message}`, false);
      await aviso('No se pudo exponer', e.message);
    }
    clave.value = '';
  }
  function vistaContenedores() {
    function obtener() {
      const f = D.filtro.toLowerCase();
      return D.contenedores.filter(c => (D.todos || c.State === 'running') && (!f || (nombreDe(c) + c.Image + c.Status).toLowerCase().includes(f)))
        .map(c => ({ clave: c.Id, c, visible: [nombreDe(c), c.Image, c.State, c.Status, puertosDe(c)] }));
    }
    const filtro = h('input', { class: 'aj-campo dk-filtro', type: 'search', placeholder: 'Buscar por nombre, imagen o estado…', 'aria-label': 'Filtrar contenedores', value: D.filtro, oninput: e => { D.filtro = e.target.value; pintar(); } });
    const todos = h('input', { type: 'checkbox', id: 'dk-todos', checked: D.todos, onchange: e => { D.todos = e.target.checked; pintar(); } });
    return h('div', { class: 'dk-vista' }, barra(boton('Nuevo contenedor…', () => nuevoContenedor(), 'principal'), boton('Limpiar detenidos…', () => podar('contenedores', 'los contenedores detenidos')), boton('Exponer puertos…', () => exponerPuertos()),
      h('span', { class: 'dk-sep' }), h('label', { class: 'dk-check', for: 'dk-todos' }, todos, 'Mostrar detenidos'), h('label', { class: 'dk-busqueda' }, ico('buscar'), filtro)),
      tablaActualizable(['Nombre', 'Imagen', 'Estado', 'Puertos', 'Acciones'], obtener, ({ c, visible }) => {
        const tr = h('tr', { class: 'dk-fila', tabindex: '0', onclick: () => abrirDetalle(c), onkeydown: e => { if (e.target === e.currentTarget && e.key === 'Enter') abrirDetalle(c); } },
          h('td', { class: 'dk-nombre', texto: nombreDe(c) }), h('td', { texto: c.Image }), h('td', {}, h('span', { class: 'dk-estado' }, h('span', { class: 'dk-punto ' + estadoClase(c.State) }), c.Status)), h('td', { texto: visible[4] || '—' }), h('td', {}, acciones(c)));
        return tr;
      }, () => D.contenedores.length ? vacio('Ningún contenedor coincide', 'Prueba otra búsqueda o muestra los contenedores detenidos.')
        : vacio('Todavía no hay contenedores', 'Crea un contenedor a partir de una imagen local o de un registro.', boton('Nuevo contenedor…', () => nuevoContenedor(), 'principal'))));
  }

  function lineasLista(t) { return t.split('\n').map(x => x.trim()).filter(Boolean); }
  async function nuevoContenedor(previo = {}) {
    const c = {};
    const campo = (id, etiqueta, valor = '', extra = {}) => { c[id] = h('input', { class: 'aj-campo ed-campo', type: 'text', value: valor, 'aria-label': etiqueta, spellcheck: 'false', autocomplete: 'off', ...extra }); return h('label', { class: 'dk-campo' }, h('span', { texto: etiqueta }), c[id]); };
    const area = (id, etiqueta, ayuda) => { c[id] = h('textarea', { class: 'aj-campo ed-campo bd-area', rows: '3', 'aria-label': etiqueta, placeholder: ayuda, spellcheck: 'false' }); return h('label', { class: 'dk-campo' }, h('span', { texto: etiqueta }), c[id]); };
    const reinicio = h('select', { class: 'aj-select ed-campo', 'aria-label': 'Reinicio' }, [['no', 'No reiniciar'], ['unless-stopped', 'Siempre, salvo que se detenga a mano'], ['always', 'Siempre'], ['on-failure', 'Solo si falla']].map(([v, t]) => h('option', { value: v, texto: t })));
    const redes = h('select', { class: 'aj-select ed-campo', 'aria-label': 'Red' }, [h('option', { value: '', texto: 'Predeterminada (bridge)' }), ...D.redes.filter(r => !['host', 'none'].includes(r.Name) && r.Name !== 'bridge').map(r => h('option', { value: r.Name, texto: r.Name }))]);
    const publico = h('input', { type: 'checkbox', id: 'dk-pub' }), iniciar = h('input', { type: 'checkbox', id: 'dk-ini', checked: true });
    if (!D.redes.length) { try { D.redes = await llamar('redes'); redes.append(...D.redes.filter(r => !REDES_BASE.includes(r.Name)).map(r => h('option', { value: r.Name, texto: r.Name }))); } catch { /* sin redes */ } }
    const grupo = (titulo, descripcion, ...campos) => h('section', { class: 'dk-form-grupo' },
      h('div', { class: 'dk-form-cab' }, h('h4', { texto: titulo }), h('p', { texto: descripcion })),
      h('div', { class: 'dk-form-campos' }, campos));
    const cuerpoNodo = h('div', { class: 'dk-form' },
      grupo('Imagen y ejecución', 'Elige una imagen disponible o indica una imagen para descargar.',
        campo('imagen', 'Imagen', previo.imagen ?? '', { placeholder: 'nginx:latest' }),
        campo('nombre', 'Nombre (opcional)'), campo('comando', 'Comando (opcional)', '', { placeholder: 'sleep infinity' })),
      grupo('Conexión', 'Configura los puertos y la red del contenedor.',
        campo('puertos', 'Puertos', '', { placeholder: '8080:80, 5432 (sin puerto del equipo, Docker elige uno)' }),
        h('label', { class: 'dk-check dk-form-check', for: 'dk-pub' }, publico, 'Permitir conexiones desde otros equipos'),
        h('label', { class: 'dk-campo' }, h('span', { texto: 'Red' }), redes)),
      grupo('Datos y variables', 'Añade configuración opcional para la aplicación.',
        area('env', 'Variables de entorno (una por línea)', 'CLAVE=valor'),
        area('volumenes', 'Volúmenes (uno por línea)', '/ruta/en/el/equipo:/ruta/en/el/contenedor[:ro]')),
      grupo('Al iniciar', 'Define qué debe hacer Docker cuando arranca el equipo.',
        h('label', { class: 'dk-campo' }, h('span', { texto: 'Política de reinicio' }), reinicio),
        h('label', { class: 'dk-check dk-form-check', for: 'dk-ini' }, iniciar, 'Iniciar el contenedor al crearlo')));
    const r = await modal({ titulo: 'Nuevo contenedor', cuerpoNodo, ancho: 760, enfocar: () => c.imagen, botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Crear', valor: 'ok', principal: true }] });
    if (r !== 'ok') return;
    const puertos = []; 
    for (const t of c.puertos.value.split(/[,\s]+/).filter(Boolean)) {
      const m = /^(?:(\d+)?:)?(\d+)(?:\/(tcp|udp))?$/.exec(t);
      if (!m) { await aviso('Puerto no válido', `«${t}» no se entiende. Usa 8080:80 o 80.`); return nuevoContenedor(previo); }
      puertos.push({ host: Number(m[1] ?? 0), contenedor: Number(m[2]), proto: m[3] ?? 'tcp', publico: publico.checked });
    }
    const datos = { imagen: c.imagen.value.trim(), nombre: c.nombre.value.trim(), comando: c.comando.value, puertos, env: lineasLista(c.env.value), volumenes: lineasLista(c.volumenes.value), reinicio: reinicio.value, red: redes.value, iniciar: iniciar.checked };
    try {
      const res = await llamar('contenedor/crear', { metodo: 'POST', texto: JSON.stringify(datos) });
      registrar(`Crear · ${datos.nombre || datos.imagen}${res.iniciado ? '' : ' (no se inició)'}`);
      if (res.error) await aviso('Se creó, pero no arrancó', res.error);
    } catch (e) {
      if (/no such image/i.test(e.message)) {
        const o = await confirmar('La imagen no está en este equipo', `Se puede descargar «${datos.imagen}» ahora y crear el contenedor después.`, [{ texto: 'Cancelar', valor: null }, { texto: 'Descargar', valor: 'ok', principal: true }]);
        if (o === 'ok') await descargarImagen(datos.imagen, () => nuevoContenedor({ imagen: datos.imagen }));
      } else { registrar(`Crear · ${datos.imagen}: ${e.message}`, false); await aviso('No se pudo crear', e.message); return nuevoContenedor(previo); }
    }
    ir('contenedores');
  }

  // ---------------------------------------------------------------- detalle de un contenedor
  async function abrirDetalle(c0) {
    cerrarDetalle(); D.detalle = c0.Id; pintarNav();
    let vista = 'resumen', seguir = true, info = null;
    const contenido = h('div', { class: 'dk-detalle-cont' });
    const tabs = h('div', { class: 'dk-tabs', role: 'tablist' });
    const cab = h('div', { class: 'dk-detalle-cab' });
    const ver = h('div', { class: 'dk-detalle' }, barra(boton('‹ Volver', () => salir()), cab), tabs, contenido);
    cuerpo.replaceChildren(ver);
    const salir = () => ir('contenedores');
    const actual = () => D.contenedores.find(c => c.Id === c0.Id) ?? c0;
    const pintarTabs = () => tabs.replaceChildren(...[['resumen', 'Resumen'], ['registros', 'Registros'], ['comando', 'Comandos'], ['recursos', 'Recursos']].map(([id, t]) => h('button', { type: 'button', role: 'tab', 'aria-selected': String(vista === id), onclick: () => { vista = id; pintarTabs(); cargarVista(); }, texto: t })));
    const pintarCab = () => { const c = actual(); cab.replaceChildren(ico('docker'), h('div', { class: 'dk-detalle-identidad' }, h('b', { texto: nombreDe(c) }), h('small', { texto: c.Image })), h('span', { class: 'dk-estado' }, h('span', { class: 'dk-punto ' + estadoClase(c.State) }), c.Status), acciones(c)); };
    let generacion = 0;
    async function cargarVista() {
      const turno = ++generacion;
      quitarSondeo('detalle'); contenido.replaceChildren(vacio('Cargando…'));
      try {
        if (vista === 'resumen') {
          info = await llamar('contenedor', { params: { id: c0.Id } });
          if (turno !== generacion || !ver.isConnected) return;
          const fila = (k, v) => h('tr', {}, h('th', { texto: k }), h('td', { texto: v }));
          const puertos = Object.entries(info.NetworkSettings?.Ports ?? {}).map(([k, v]) => `${k}${v ? ' → ' + v.map(x => `${x.HostIp || '0.0.0.0'}:${x.HostPort}`).join(', ') : ''}`).join('\n') || '—';
          contenido.replaceChildren(h('table', { class: 'dk-grilla dk-resumen' }, h('tbody', {},
            fila('ID', info.Id.slice(0, 12)), fila('Imagen', info.Config.Image), fila('Creado', new Date(info.Created).toLocaleString('es')), fila('Comando', [...(info.Config.Entrypoint ?? []), ...(info.Config.Cmd ?? [])].join(' ') || '—'),
            fila('Estado', info.State.Status + (info.State.ExitCode ? ` (código ${info.State.ExitCode})` : '')), fila('Reinicio', info.HostConfig.RestartPolicy?.Name || 'no'), fila('Puertos', puertos),
            fila('Redes', Object.entries(info.NetworkSettings?.Networks ?? {}).map(([n, v]) => `${n} ${v.IPAddress || ''}`.trim()).join('\n') || '—'),
            fila('Volúmenes', (info.Mounts ?? []).map(m => `${m.Source || m.Name} → ${m.Destination}${m.RW ? '' : ' (solo lectura)'}`).join('\n') || '—'),
            fila('Variables', (info.Config.Env ?? []).join('\n') || '—'))));
        } else if (vista === 'registros') {
          const sal = h('pre', { class: 'dk-salida dk-consola dk-registros', tabindex: '0', 'aria-label': 'Registros', 'aria-live': 'off' });
          const chk = h('input', { type: 'checkbox', id: 'dk-seguir', checked: seguir, onchange: e => { seguir = e.target.checked; } });
          const error = h('p', { class: 'dk-error', hidden: true });
          let enCurso = false, marca = null, repetidos = 0, cantidad = 0;
          const refrescar = async () => {
            if (enCurso) return;
            enCurso = true;
            try {
              const params = { id: c0.Id, tail: '1000', marcas: '1' };
              if (marca) params.desde = marca;
              const r = await llamar('logs', { params });
              if (turno !== generacion || !sal.isConnected) return;
              error.hidden = true;
              const entradas = leerRegistros(r.texto);
              const completa = !marca || entradas.length >= 1000;
              let inicio = 0;
              if (!completa) {
                while (inicio < repetidos && entradas[inicio]?.marca === marca) inicio++;
                if (inicio === entradas.length) return;
              }
              const abajo = !cantidad || sal.scrollTop + sal.clientHeight >= sal.scrollHeight - 12;
              const posicion = sal.scrollTop;
              if (completa) {
                sal.replaceChildren();
                cantidad = 0; marca = null; repetidos = 0;
              }
              if (!cantidad) sal.textContent = '';
              for (const entrada of entradas.slice(inicio)) {
                repetidos = entrada.marca === marca ? repetidos + 1 : 1;
                marca = entrada.marca;
                sal.append(document.createTextNode(entrada.texto));
                cantidad++;
              }
              const altura = sal.scrollHeight;
              while (cantidad > 1000) { sal.firstChild.remove(); cantidad--; }
              if (!cantidad) sal.textContent = '(sin registros)';
              sal.scrollTop = abajo ? sal.scrollHeight : Math.max(0, posicion - (altura - sal.scrollHeight));
            } catch (e) {
              if (turno === generacion && sal.isConnected) { error.textContent = e.message; error.hidden = false; }
            } finally { enCurso = false; }
          };
          contenido.replaceChildren(barra(boton('Actualizar', refrescar), h('label', { class: 'dk-check', for: 'dk-seguir' }, chk, 'Seguir (cada 2 s)'), boton('Copiar', () => navigator.clipboard?.writeText(sal.textContent))), error, sal);
          programarSondeo('detalle', 2000, () => { if (seguir) refrescar(); });
          await refrescar();
        } else if (vista === 'comando') {
          const hist = h('pre', { class: 'dk-salida dk-consola dk-registros', 'aria-live': 'polite' });
          const entrada = h('input', { class: 'aj-campo ed-campo', type: 'text', placeholder: 'ls -la /  (cada comando corre por separado: el directorio no se conserva)', 'aria-label': 'Comando dentro del contenedor', spellcheck: 'false', autocomplete: 'off',
            onkeydown: async e => { if (e.key !== 'Enter' || !entrada.value.trim()) return; const cmd = entrada.value; entrada.value = ''; entrada.disabled = true; hist.append(document.createTextNode(`$ ${cmd}\n`));
              try { const r = await llamar('ejecutar', { metodo: 'POST', params: { id: c0.Id }, texto: cmd }); hist.append(document.createTextNode(r.salida + (r.codigo ? `[código ${r.codigo}]\n` : ''))); registrar(`Comando en ${nombreDe(actual())}: ${cmd.slice(0, 60)}`, !r.codigo); }
              catch (er) { hist.append(document.createTextNode(`Error: ${er.message}\n`)); }
              entrada.disabled = false; entrada.focus(); hist.scrollTop = hist.scrollHeight; } });
          contenido.replaceChildren(hist, h('div', { class: 'dk-entrada' }, h('span', { texto: '$' }), entrada), h('p', { class: 'dk-nota pad', texto: 'Hace falta que el contenedor esté en marcha y tenga «sh». Para una terminal interactiva usa el botón de terminal del contenedor.' })); entrada.focus();
        } else {
          const barras = h('div', { class: 'dk-recursos' });
          const refrescar = async () => { try { const s = await llamar('stats', { params: { id: c0.Id } });
            const medidor = (t, v, max, txt) => h('div', { class: 'dk-medidor' }, h('span', { texto: t }), h('div', { class: 'dk-barra-m' }, h('i', { style: `width:${Math.min(100, max ? v / max * 100 : v)}%` })), h('b', { texto: txt }));
            barras.replaceChildren(medidor('CPU', s.cpu, 100, `${s.cpu.toFixed(1)} %`), medidor('Memoria', s.mem_uso, s.mem_limite, `${bytes(s.mem_uso)} de ${bytes(s.mem_limite)}`), h('p', { texto: `Red: ↓ ${bytes(s.red_rx)} · ↑ ${bytes(s.red_tx)} · Procesos: ${s.procesos ?? '—'}` })); } catch (e) { barras.replaceChildren(vacio(e.message)); } };
          contenido.replaceChildren(barras);
          programarSondeo('detalle', 2000, refrescar);
          await refrescar();
        }
      } catch (e) { if (turno === generacion && ver.isConnected) contenido.replaceChildren(h('div', { class: 'dk-error' }, e.message)); }
    }
    pintarTabs(); pintarCab(); cargarVista();
    programarSondeo('cabecera', 3000, async () => {
      try { D.contenedores = await llamar('contenedores'); pintarCab(); } catch { /* se reintenta */ }
    });
  }

  // ---------------------------------------------------------------- imágenes
  async function descargarImagen(nombre, despues) {
    try { const r = await llamar('imagen/descargar', { metodo: 'POST', params: { nombre } }); await seguirTrabajo(`Descargar ${nombre}`, r.trabajo, ok => { if (ok) cargar('imagenes'); }); despues?.(); } catch (e) { await aviso('No se pudo descargar', e.message); }
  }
  async function podar(tipo, que) {
    const r = await confirmar('Limpiar', `Se eliminarán ${que} que no se usan. No se puede deshacer.`, [{ texto: 'Cancelar', valor: null }, { texto: 'Limpiar', valor: 'ok', peligro: true, principal: true }]);
    if (r !== 'ok') return;
    try { const res = await llamar('podar', { metodo: 'POST', params: { tipo } }); const n = (res.ContainersDeleted ?? res.ImagesDeleted ?? res.VolumesDeleted ?? res.NetworksDeleted ?? []).length; registrar(`Limpiar ${que}: ${n} elemento${n === 1 ? '' : 's'}${res.SpaceReclaimed ? `, ${bytes(res.SpaceReclaimed)} liberados` : ''}`); await aviso('Listo', `${n} elemento${n === 1 ? '' : 's'} eliminado${n === 1 ? '' : 's'}${res.SpaceReclaimed ? ` (${bytes(res.SpaceReclaimed)} liberados)` : ''}.`); }
    catch (e) { await aviso('No se pudo limpiar', e.message); }
    cargar();
  }
  function vistaImagenes() {
    function obtener() {
      const uso = new Map(); for (const c of D.contenedores) uso.set(c.ImageID, (uso.get(c.ImageID) ?? 0) + 1);
      return D.imagenes.flatMap(i => (i.RepoTags?.length ? i.RepoTags : ['<sin etiqueta>']).map(t => ({
        clave: JSON.stringify([i.Id, t]), i, t, visible: [bytes(i.Size), hacia(i.Created), uso.get(i.Id) ?? 0],
      })));
    }
    return h('div', { class: 'dk-vista' }, barra(boton('Descargar imagen…', async () => { const n = await pedir('Descargar imagen', 'Nombre (por ejemplo nginx:latest)'); if (n) descargarImagen(n); }, 'principal'), boton('Limpiar sin etiqueta…', () => podar('imagenes-colgadas', 'las imágenes sin etiqueta'))),
      tablaActualizable(['Imagen', 'ID', 'Tamaño', 'Creada', 'En uso', 'Acciones'], obtener, ({ i, t, visible: [tamano, creada, uso] }) => h('tr', {}, h('td', { class: 'dk-nombre', texto: t }), h('td', { texto: i.Id.replace('sha256:', '').slice(0, 12) }), h('td', { texto: tamano }), h('td', { texto: creada }), h('td', { texto: uso ? `${uso} contenedor${uso === 1 ? '' : 'es'}` : '—' }),
        h('td', {}, h('span', { class: 'dk-acc' }, t === '<sin etiqueta>' ? null : mini('Crear un contenedor con esta imagen', () => nuevoContenedor({ imagen: t }), ico('play')), mini('Eliminar la imagen', () => borrarImagen(i, t), ico('cerrar'), 'peligro')))), () => vacio('No hay imágenes locales', 'Descarga una imagen de un registro o constrúyela desde Proyecto.')));
  }
  async function borrarImagen(i, t) {
    const r = await confirmar('Eliminar imagen', `Se elimina «${t}».`, [{ texto: 'Cancelar', valor: null }, { texto: 'Eliminar', valor: 'ok', peligro: true, principal: true }]);
    if (r !== 'ok') return;
    try { await llamar('imagen/borrar', { metodo: 'POST', params: { nombre: t === '<sin etiqueta>' ? i.Id : t } }); registrar(`Eliminar imagen · ${t}`); } catch (e) { registrar(`Eliminar imagen · ${t}: ${e.message}`, false); await aviso('No se pudo eliminar', e.message); }
    cargar('imagenes');
  }
  async function pedir(titulo, etiqueta, valor = '') {
    const campo = h('input', { class: 'aj-campo ed-campo', type: 'text', value: valor, 'aria-label': etiqueta, spellcheck: 'false', autocomplete: 'off' });
    const r = await modal({ titulo, cuerpoNodo: h('div', {}, h('label', { class: 'ed-modal-texto', texto: etiqueta }), campo), botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Aceptar', valor: 'ok', principal: true }], enfocar: () => campo });
    return r === 'ok' ? campo.value.trim() : null;
  }

  // ---------------------------------------------------------------- volúmenes y redes
  function vistaVolumenes() {
    const enUso = new Set(); for (const c of D.contenedores) for (const m of c.Mounts ?? []) if (m.Name) enUso.add(m.Name);
    return h('div', { class: 'dk-vista' }, barra(boton('Nuevo volumen…', async () => { const n = await pedir('Nuevo volumen', 'Nombre'); if (!n) return; try { await llamar('volumen/crear', { metodo: 'POST', params: { nombre: n } }); registrar(`Crear volumen · ${n}`); } catch (e) { await aviso('No se pudo crear', e.message); } cargar('volumenes'); }, 'principal'), boton('Limpiar sin usar…', () => podar('volumenes', 'los volúmenes sin usar'))),
      D.volumenes.length ? tabla(['Nombre', 'Driver', 'Ubicación', 'Creado', 'Acciones'], D.volumenes.map(v => h('tr', {}, h('td', { class: 'dk-nombre', texto: v.Name }), h('td', { texto: v.Driver }), h('td', { texto: v.Mountpoint }), h('td', { texto: v.CreatedAt ? new Date(v.CreatedAt).toLocaleDateString('es') : '—' }),
        h('td', {}, h('span', { class: 'dk-acc' }, enUso.has(v.Name) ? h('small', { texto: 'en uso' }) : mini('Eliminar el volumen', () => borrarGenerico('volumen/borrar', { nombre: v.Name }, `el volumen «${v.Name}» y sus datos`, 'volumenes'), ico('cerrar'), 'peligro')))))) : vacio('No hay volúmenes', 'Crea un volumen para conservar datos entre contenedores.'));
  }
  async function borrarGenerico(ruta, params, que, recarga) {
    const r = await confirmar('Eliminar', `Se elimina ${que}. No se puede deshacer.`, [{ texto: 'Cancelar', valor: null }, { texto: 'Eliminar', valor: 'ok', peligro: true, principal: true }]);
    if (r !== 'ok') return;
    try { await llamar(ruta, { metodo: 'POST', params }); registrar(`Eliminar ${que}`); } catch (e) { registrar(`Eliminar ${que}: ${e.message}`, false); await aviso('No se pudo eliminar', e.message); }
    cargar(recarga);
  }
  function vistaRedes() {
    return h('div', { class: 'dk-vista' }, barra(boton('Nueva red…', async () => { const n = await pedir('Nueva red', 'Nombre'); if (!n) return; try { await llamar('red/crear', { metodo: 'POST', params: { nombre: n } }); registrar(`Crear red · ${n}`); } catch (e) { await aviso('No se pudo crear', e.message); } cargar('redes'); }, 'principal'), boton('Limpiar sin usar…', () => podar('redes', 'las redes sin usar'))),
      D.redes.length ? tabla(['Nombre', 'Driver', 'Alcance', 'Subred', 'Contenedores', 'Acciones'], D.redes.map(r => h('tr', {}, h('td', { class: 'dk-nombre', texto: r.Name }), h('td', { texto: r.Driver }), h('td', { texto: r.Scope }), h('td', { texto: (r.IPAM?.Config ?? []).map(c => c.Subnet).filter(Boolean).join(', ') || '—' }), h('td', { texto: String(Object.keys(r.Containers ?? {}).length) }),
        h('td', {}, h('span', { class: 'dk-acc' }, REDES_BASE.includes(r.Name) ? h('small', { texto: 'del sistema' }) : mini('Eliminar la red', () => borrarGenerico('red/borrar', { id: r.Id }, `la red «${r.Name}»`, 'redes'), ico('cerrar'), 'peligro')))))) : vacio('No hay redes', 'Crea una red para conectar contenedores entre sí.'));
  }

  // ---------------------------------------------------------------- proyecto (Dockerfile y Compose)
  function vistaProyecto() {
    const ruta = h('input', { class: 'aj-campo ed-campo', type: 'text', value: D.carpeta || D.casa, 'aria-label': 'Carpeta del proyecto', spellcheck: 'false' });
    const info = h('div', { class: 'dk-proyecto-info' }, vacio('Selecciona una carpeta', 'Elige una carpeta con Dockerfile o Compose y pulsa Detectar.'));
    async function detectar() {
      D.carpeta = ruta.value.trim(); almacen.guardar('docker.carpeta', D.carpeta);
      try {
        const p = await llamar('proyecto', { params: { ruta: D.carpeta } });
        const partes = [];
        if (p.compose) { const b = a => boton(a[1], () => compose(p.ruta, a[0]), a[2] ?? ''); partes.push(h('section', { class: 'dk-seccion' }, h('h4', { texto: `Compose · ${p.compose}` }), h('div', { class: 'dk-botones' }, ...[['up', 'Levantar (up -d --build)', 'principal'], ['down', 'Bajar (down)'], ['ps', 'Estado'], ['logs', 'Registros'], ['restart', 'Reiniciar'], ['pull', 'Descargar imágenes'], ['build', 'Construir']].map(b)))); }
        if (p.dockerfiles.length) {
          const sel = h('select', { class: 'aj-select', 'aria-label': 'Dockerfile' }, p.dockerfiles.map(d => h('option', { value: d, texto: d }))), et = h('input', { class: 'aj-campo', type: 'text', value: `${p.ruta.split('/').pop().toLowerCase().replace(/[^a-z0-9_.-]/g, '-') || 'app'}:latest`, 'aria-label': 'Etiqueta de la imagen', spellcheck: 'false' });
          partes.push(h('section', { class: 'dk-seccion' }, h('h4', { texto: 'Dockerfile' }), h('div', { class: 'dk-botones' }, sel, et, boton('Construir imagen', async () => { try { const r = await llamar('construir', { metodo: 'POST', params: { ruta: p.ruta, dockerfile: sel.value, etiqueta: et.value.trim() } }); await seguirTrabajo(`Construir ${et.value.trim()}`, r.trabajo, () => cargar('imagenes')); } catch (e) { await aviso('No se pudo construir', e.message); } }, 'principal'))));
        }
        if (!partes.length) partes.push(vacio('No hay Dockerfile ni archivo de Compose en esa carpeta.'));
        info.replaceChildren(...partes);
      } catch (e) { info.replaceChildren(h('div', { class: 'dk-error' }, e.message)); }
    }
    async function compose(r, accion) {
      if (accion === 'down') { const o = await confirmar('Bajar el proyecto', 'Se detienen y eliminan los contenedores y redes del proyecto (los volúmenes se conservan).', [{ texto: 'Cancelar', valor: null }, { texto: 'Bajar', valor: 'ok', peligro: true, principal: true }]); if (o !== 'ok') return; }
      try { const t = await llamar('compose', { metodo: 'POST', params: { ruta: r, accion } }); await seguirTrabajo(`Compose ${accion}`, t.trabajo, () => cargar('contenedores')); } catch (e) { await aviso('No se pudo ejecutar', e.message); }
    }
    queueMicrotask(() => { if (D.carpeta) detectar(); });
    return h('div', { class: 'dk-vista' }, barra(h('label', { class: 'dk-campo dk-ruta' }, h('span', { texto: 'Carpeta del proyecto (dentro de tu carpeta personal)' }), ruta), boton('Explorar…', async () => {
      const [elegida] = await elegirRutas({ modo: 'carpeta', titulo: 'Elegir carpeta del proyecto', raiz: D.casa, inicial: ruta.value.trim() }) ?? [];
      if (!elegida || !ruta.isConnected) return;
      ruta.value = elegida;
      await detectar();
    }), boton('Detectar', detectar, 'principal')), info);
  }

  // ---------------------------------------------------------------- operaciones
  function vistaOperaciones() {
    return h('div', { class: 'dk-vista' }, barra(boton('Borrar el historial', () => { D.ops = []; almacen.guardar('docker.ops', '[]'); pintar(); })),
      D.ops.length ? tabla(['Cuándo', 'Qué', ''], D.ops.map(o => h('tr', {}, h('td', { texto: hace(Date.now() - o.t) }), h('td', { texto: o.texto }), h('td', {}, o.ok ? ico('ok-marca') : h('b', { class: 'dk-mal', texto: '✕' }))))) : vacio('No hay operaciones registradas', 'Las acciones que realices desde esta app aparecerán aquí.'));
  }

  // ---------------------------------------------------------------- arranque
  try { D.casa = (await api('/api/archivos/lugares'))[0]?.ruta ?? '/'; } catch { /* sin lugares */ }
  await cargarEstado(); pintarNav(); pintar(); await cargar('contenedores');
  programarSondeo('lista', 4000, () => {
    if (D.estado?.disponible && !D.detalle && !D.ocupado && ['contenedores', 'imagenes'].includes(D.seccion) && !raiz.querySelector('.ed-velo')) cargar();
  });
  return {
    mostrar() {
      visible = true;
      for (const s of sondeos.values()) activarSondeo(s);
      nav.querySelector('.activa, button')?.focus();
    },
    ocultar() {
      visible = false;
      for (const s of sondeos.values()) detenerSondeo(s);
    },
  };
}
