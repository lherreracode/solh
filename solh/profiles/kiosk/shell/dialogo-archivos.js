// The one file and folder picker of SOLH. Every app uses it through `elegirRutas()`; an app never draws its own (same look everywhere, with the
// places on the side). Pages in web views reach it too: the visor no longer shows CEF's GTK dialog for `<input type="file">` and «Save as…», it sends
// `solh:archivos` `{tipo: "elegir", pedido, modo, titulo, nombre, filtros}` and waits for `{pedido, rutas}` on the `archivos` channel (`rutas: null`
// cancels). See visor/src/dialogo_archivos.rs. Requests are shown one at a time.

import { h, ico } from './dom.js';
import { api } from './api.js';
import { enviar, escuchar } from './puente.js';
import { ICONO_CATEGORIA, ICONO_LUGAR, categoria, unir, collator } from './archivos-tipos.js';

const MODOS = ['abrir', 'abrir-varios', 'carpeta', 'guardar'];

/** Does `nombre` match one of the filter's extensions (case-insensitive)? An empty filter matches everything. */
export function coincide(nombre, extensiones) {
  if (!extensiones.length) return true;
  const n = String(nombre).toLowerCase();
  return extensiones.some(e => n.length > e.length && n.endsWith(e));
}

/** Why `nombre` cannot be used as the name of a file to save, or '' if it can. */
export function nombreInvalido(nombre) {
  const n = String(nombre ?? '').trim();
  if (!n) return 'Escribe un nombre para el archivo.';
  if (n.includes('/') || n.includes('\0') || n === '.' || n === '..') return 'El nombre no puede contener «/» ni ser «.» o «..».';
  return '';
}

/** The visor's request, cleaned up; null when it is not one (the event is data, never code). */
export function solicitudValida(d) {
  if (d?.tipo !== 'elegir' || !Number.isInteger(d.pedido) || d.pedido < 0 || !MODOS.includes(d.modo)) return null;
  const filtros = (Array.isArray(d.filtros) ? d.filtros : [])
    .filter(f => f && typeof f === 'object' && Array.isArray(f.extensiones))
    .map(f => ({ descripcion: String(f.descripcion ?? '').slice(0, 100), extensiones: f.extensiones.filter(e => typeof e === 'string' && e.startsWith('.')) }))
    .filter(f => f.extensiones.length);
  return { pedido: d.pedido, modo: d.modo, titulo: String(d.titulo ?? '').slice(0, 200), nombre: typeof d.nombre === 'string' ? d.nombre : '', filtros };
}

/** Is `ruta` the root folder or inside it? Without a root there is no limit. */
export function dentroDe(ruta, raiz) {
  if (!raiz) return true;
  const r = raiz.length > 1 ? raiz.replace(/\/+$/, '') : raiz;
  return ruta === r || ruta.startsWith(r === '/' ? '/' : r + '/');
}

const absoluta = x => typeof x === 'string' && x.startsWith('/') && x.length < 4096 && !x.split('/').includes('..') ? x : '';

/** The app's extra options, cleaned up: starting folder, accept button text, «Nueva carpeta», and a root folder it cannot leave. */
export function opcionesValidas({ inicial, boton, crearCarpeta, raiz, region } = {}) {
  const r = absoluta(raiz);
  // `region`: el rectángulo de un monitor donde mostrar el selector (con varios monitores); sin él va al principal.
  const enRegion = region && ['x', 'y', 'w', 'h'].every(k => Number.isFinite(region[k])) && region.w > 0 && region.h > 0
    ? { region: { x: region.x, y: region.y, w: region.w, h: region.h } } : {};
  const i = absoluta(inicial);
  return {
    inicial: i && dentroDe(i, r) ? i : '',
    boton: typeof boton === 'string' ? boton.slice(0, 40) : '',
    crearCarpeta: crearCarpeta === true,
    raiz: r,
    ...enRegion,
  };
}

const TITULOS = { abrir: 'Abrir archivo', 'abrir-varios': 'Abrir archivos', carpeta: 'Elegir carpeta', guardar: 'Guardar archivo' };
const BOTONES = { abrir: 'Abrir', 'abrir-varios': 'Abrir', carpeta: 'Elegir esta carpeta', guardar: 'Guardar' };

/** Set by `iniciarDialogoArchivos`: shows a request in turn and resolves to the chosen paths, or null. */
let pedirAlSelector = null;

/**
 * The picker for apps: resolves to the chosen absolute paths (an array), or null when cancelled, invalid, or before the shell started it.
 * - `modo`: 'abrir', 'abrir-varios', 'carpeta' or 'guardar'.
 * - `filtros`: `[{ descripcion: 'Documentos', extensiones: ['.docx', '.odt'] }]` ('Todos los archivos' is always added last).
 * - `nombre`: suggested name when saving. `inicial`: folder to start in (otherwise the last one used, or the home folder).
 * - `boton`: text of the accept button. `crearCarpeta`: shows «Nueva carpeta». `raiz`: the user cannot leave this folder.
 * `const [carpeta] = await elegirRutas({ modo: 'carpeta', titulo: 'Carpeta para el respaldo' }) ?? [];`
 */
export function elegirRutas({ modo = 'carpeta', titulo = '', nombre = '', filtros = [], ...extra } = {}) {
  const s = solicitudValida({ tipo: 'elegir', pedido: 0, modo, titulo, nombre, filtros });
  return s && pedirAlSelector ? pedirAlSelector({ ...s, ...opcionesValidas(extra) }) : Promise.resolve(null);
}

/** Starts the picker: listens to the visor's requests and serves `elegirRutas`. `modal` is the shell's dialog (see `crearDialogos`). */
export function iniciarDialogoArchivos({ modal }) {
  let cola = Promise.resolve();
  let ultima = '';
  // one dialog at a time, whoever asks (the visor or a shell app)
  pedirAlSelector = s => {
    const turno = cola.then(() => mostrar(s));
    cola = turno.catch(() => {});
    return turno.catch(e => { console.error('Selector de archivos:', e); return null; });
  };
  escuchar('archivos', d => {
    const s = solicitudValida(d);
    if (!s) return;
    pedirAlSelector(s).then(rutas => enviar('archivos', { pedido: s.pedido, rutas }));
  });

  async function mostrar(s) {
    const raiz = s.raiz ?? '';
    const lugares = (await api('/api/archivos/lugares').catch(() => [])).filter(l => dentroDe(l.ruta, raiz));
    const casa = raiz || lugares[0]?.ruta || '/';
    let ruta = '';
    let entradas = [];
    let elegidos = new Set();
    let reemplazar = '';
    let resultado = null;
    const filtros = [...s.filtros, { descripcion: 'Todos los archivos', extensiones: [] }];
    let filtro = filtros[0];

    const campoRuta = h('input', { class: 'aj-campo', type: 'text', 'aria-label': 'Ubicación', spellcheck: 'false' });
    const lista = h('div', { class: 'da-lista', role: 'listbox', 'aria-multiselectable': String(s.modo === 'abrir-varios') });
    const msj = h('p', { class: 'aj-msg', role: 'status' });
    const nombre = h('input', { class: 'aj-campo', type: 'text', 'aria-label': 'Nombre del archivo', spellcheck: 'false', value: s.nombre });
    const ocultos = h('input', { type: 'checkbox' });
    const selector = h('select', { class: 'aj-campo', 'aria-label': 'Tipo de archivo', hidden: s.modo === 'carpeta' },
      filtros.map((f, i) => h('option', { value: String(i), texto: f.extensiones.length ? `${f.descripcion} (${f.extensiones.join(', ')})` : f.descripcion })));
    selector.addEventListener('change', () => { filtro = filtros[Number(selector.value)] ?? filtros.at(-1); pintar(); });
    ocultos.addEventListener('change', () => pintar());
    const avisar = (texto, error = true) => { msj.textContent = texto; msj.className = 'aj-msg' + (texto && error ? ' error' : ''); };

    async function cargar(destino) {
      try {
        const d = await api('/api/archivos/lista', { params: { ruta: destino } });
        // the server resolves links: the final folder is what must stay inside the root
        if (!dentroDe(d.ruta, raiz)) { avisar(`Elige una carpeta dentro de ${raiz}.`); campoRuta.value = ruta; return false; }
        ruta = d.ruta; entradas = d.entradas; elegidos = new Set(); reemplazar = '';
        campoRuta.value = ruta; avisar('');
        pintar(d.padre && dentroDe(d.padre, raiz) ? d.padre : null);
        return true;
      } catch (e) { avisar(e.message); campoRuta.value = ruta; return false; }
    }
    let padre = null;
    function pintar(nuevoPadre = padre) {
      padre = nuevoPadre;
      const visibles = entradas
        .filter(e => (ocultos.checked || !e.oculto) && (e.tipo === 'carpeta' || (s.modo !== 'carpeta' && coincide(e.nombre, filtro.extensiones))))
        .sort((a, b) => (a.tipo === 'carpeta') !== (b.tipo === 'carpeta') ? (a.tipo === 'carpeta' ? -1 : 1) : collator.compare(a.nombre, b.nombre));
      lista.replaceChildren(
        ...(padre ? [h('button', { type: 'button', class: 'da-item', onclick: () => cargar(padre) }, ico('subir'), h('span', { texto: '..' }))] : []),
        ...visibles.map(e => {
          const carpeta = e.tipo === 'carpeta';
          const b = h('button', { type: 'button', class: 'da-item' + (elegidos.has(e.nombre) ? ' elegido' : ''), role: 'option', 'aria-selected': String(elegidos.has(e.nombre)), 'data-nombre': carpeta ? null : e.nombre,
            onclick: () => (carpeta ? cargar(unir(ruta, e.nombre)) : elegir(e.nombre)),
            ondblclick: () => { if (!carpeta && s.modo !== 'guardar') { elegidos = new Set([e.nombre]); aceptar(); } } },
          ico(ICONO_CATEGORIA[categoria(e)] ?? 'archivo', 't-' + categoria(e)), h('span', { texto: e.nombre }));
          return b;
        }));
      if (!visibles.length) lista.append(h('p', { class: 'da-vacio', texto: s.modo === 'carpeta' ? 'No hay carpetas aquí.' : 'No hay archivos de este tipo aquí.' }));
    }
    function elegir(n) {
      if (s.modo === 'guardar') { nombre.value = n; reemplazar = ''; nombre.focus(); return; }
      if (s.modo === 'abrir-varios') { if (!elegidos.delete(n)) elegidos.add(n); } else elegidos = new Set([n]);
      avisar('');
      // Marked in place (no re-render), so a double click still lands on the same button.
      for (const b of lista.querySelectorAll('.da-item[data-nombre]')) {
        const si = elegidos.has(b.dataset.nombre);
        b.classList.toggle('elegido', si); b.setAttribute('aria-selected', String(si));
      }
    }
    let caja = null;
    const aceptar = () => caja?.querySelector('.ed-modal-botones .principal')?.click();

    function validar() {
      if (s.modo === 'carpeta') { resultado = [ruta]; return true; }
      if (s.modo === 'guardar') {
        const n = nombre.value.trim();
        const error = nombreInvalido(n);
        if (error) { avisar(error); nombre.focus(); return false; }
        const existe = entradas.find(e => e.nombre === n);
        if (existe?.tipo === 'carpeta') { avisar(`«${n}» es una carpeta.`); return false; }
        if (existe && reemplazar !== n) { reemplazar = n; avisar(`«${n}» ya existe. Pulsa «Guardar» otra vez para reemplazarlo.`); return false; }
        resultado = [unir(ruta, n)]; return true;
      }
      if (!elegidos.size) { avisar(s.modo === 'abrir-varios' ? 'Elige uno o más archivos.' : 'Elige un archivo.'); return false; }
      resultado = [...elegidos].map(n => unir(ruta, n)); return true;
    }

    campoRuta.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); cargar(campoRuta.value.trim()); } });
    nombre.addEventListener('input', () => { reemplazar = ''; avisar(''); });

    // «Nueva carpeta»: a row under the path field; creates the folder where the picker is and goes into it.
    const nombreNueva = h('input', { class: 'aj-campo', type: 'text', 'aria-label': 'Nombre de la carpeta nueva', placeholder: 'Nombre de la carpeta nueva', spellcheck: 'false' });
    const filaNueva = h('div', { class: 'da-barra', hidden: true }, nombreNueva,
      h('button', { type: 'button', class: 'aj-boton principal', texto: 'Crear', onclick: () => crearCarpeta() }),
      h('button', { type: 'button', class: 'aj-boton', texto: 'Cancelar', onclick: () => { filaNueva.hidden = true; lista.focus(); } }));
    async function crearCarpeta() {
      const n = nombreNueva.value.trim();
      const error = nombreInvalido(n).replace('el archivo', 'la carpeta');
      if (error) { avisar(error); nombreNueva.focus(); return; }
      try {
        const r = await api('/api/archivos/crear', { metodo: 'POST', params: { ruta: unir(ruta, n), tipo: 'carpeta' } });
        filaNueva.hidden = true; nombreNueva.value = '';
        if (await cargar(r.ruta ?? unir(ruta, n))) avisar(`Carpeta «${n}» creada.`, false);
      } catch (e) { avisar(e.message); nombreNueva.focus(); }
    }
    nombreNueva.addEventListener('keydown', e => {
      if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); crearCarpeta(); }
      else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); filaNueva.hidden = true; lista.focus(); }
    });
    const botonNueva = s.crearCarpeta
      ? h('button', { type: 'button', class: 'aj-boton', texto: 'Nueva carpeta', title: 'Crear una carpeta aquí', onclick: () => { filaNueva.hidden = false; avisar(''); nombreNueva.focus(); } })
      : null;
    const panelLugares = h('nav', { class: 'da-lugares', 'aria-label': 'Lugares' },
      lugares.map(l => h('button', { type: 'button', class: 'da-lugar', title: l.ruta, onclick: () => cargar(l.ruta) }, ico(ICONO_LUGAR[l.icono] ?? 'carpeta'), h('span', { texto: l.nombre }))));
    const cuerpo = h('div', { class: 'da-cuerpo' }, panelLugares,
      h('div', { class: 'da-principal' },
        h('div', { class: 'da-barra' }, campoRuta, botonNueva),
        filaNueva,
        lista,
        s.modo === 'guardar' ? h('label', { class: 'da-fila' }, h('span', { texto: 'Nombre' }), nombre) : null,
        h('div', { class: 'da-fila' }, selector, h('label', { class: 'da-ocultos' }, ocultos, h('span', { texto: 'Mostrar ocultos' }))),
        msj));

    if (!(s.inicial && await cargar(s.inicial)) && !(ultima && dentroDe(ultima, raiz) && await cargar(ultima))) await cargar(casa);
    const r = await modal({
      titulo: s.titulo || TITULOS[s.modo], icono: s.modo === 'carpeta' ? 'carpeta' : 'archivo', ancho: 860, pantalla: true, region: s.region, clase: 'da-modal', cuerpoNodo: cuerpo,
      botones: [{ texto: 'Cancelar', valor: null }, { texto: s.boton || BOTONES[s.modo], valor: 'ok', principal: true, validar }],
      enfocar: c => { caja = c; return s.modo === 'guardar' ? nombre : lista.querySelector('.da-item') ?? campoRuta; },
    });
    if (r === 'ok' && resultado) ultima = s.modo === 'carpeta' ? resultado[0] : ruta;
    return r === 'ok' ? resultado : null;
  }
}
