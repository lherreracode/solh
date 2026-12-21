// Gestor de archivos: navegación, selección y operaciones sobre el sistema de archivos.
import { api, urlVer } from './api.js';
import { crearDialogos } from './dialogos.js';
import { crearFtp } from './archivos-ftp.js';
import { EXTENSIONES, CATEGORIA_POR_EXT, DESCOMPRIMIBLE, ETIQUETA, ICONO_CATEGORIA, ICONO_LUGAR, extension, categoria, etiquetaTipo, unir, collator, soloFecha, fechaCorta, ordenar, errorDeUnidad, firmaUnidades, montajesPerdidos, unidadListable } from './archivos-tipos.js';
import { esImagenVisible, mostrarImagen } from './archivos-visor.js';
import { crearOperaciones } from './archivos-operaciones.js';
import { crearHerramientas } from './archivos-herramientas.js';
import { crearVisores } from './archivos-visores.js';
import { crearMenu } from './archivos-menu.js';
import { crearArrastre } from './archivos-arrastre.js';
import { crearRecuadro } from './archivos-recuadro.js';
import { crearEventos } from './archivos-eventos.js';
// categoria, etiquetaTipo, unir y ordenar se siguen importando desde aquí (Editor y otras apps).
export { categoria, etiquetaTipo, unir, ordenar } from './archivos-tipos.js';
import { h, ico, bytes, tasa, almacen, horaHs, SOLTAR_RUTAS } from './dom.js';

const conexionesFtp = new Map();
const portapapeles = { datos: null };
// Ventanas de Archivos abiertas: las conexiones FTP y el portapapeles son compartidos y solo se sueltan al cerrar la última.
let ventanasAbiertas = 0;
let siguientePanel = 0;
export async function montar(contenedor) {
  ventanasAbiertas++;
  // Hasta cuatro paneles (2×2): el principal y tres más que se muestran a pedido. Cada uno tiene su carpeta, su historial y su selección;
  // el portapapeles es uno solo, y los cambios de archivos en un panel refrescan a los demás.
  const nodos = [0, 1, 2, 3].map(i => h('div', { class: 'fm-panel', hidden: i > 0 }));
  const paneles = h('div', { class: 'fm-paneles' }, ...nodos);
  const vivos = [];
  const vida = new AbortController();
  let visibles = [0];
  let cambiandoDisposicion = false;
  // Una sola barra de herramientas (arriba) y una sola lista de Lugares (a la izquierda) para todos los paneles: muestran las del panel activo y
  // actúan sobre él. Cada panel conserva las suyas en memoria (con su carpeta, historial y selección) y `activar` las cambia de lugar.
  const cabecera = h('div', { class: 'fm-cabecera' });
  const lateral = h('div', { class: 'fm-lateral' });
  let activo = 0;
  function activar(i) {
    if (!vivos[i] || nodos[i].hidden) return;
    activo = i;
    nodos.forEach((x, k) => x.classList.toggle('fm-activo', k === i));
    if (cabecera.firstElementChild !== vivos[i].barra) cabecera.replaceChildren(vivos[i].barra);
    if (lateral.firstElementChild !== vivos[i].lugares) lateral.replaceChildren(vivos[i].lugares);
  }
  // el panel que se toca o recibe el foco pasa a ser el activo (pointerdown en captura: antes de que actúe lo que se pulsó)
  nodos.forEach((x, i) => { x.addEventListener('pointerdown', () => activar(i), true); x.addEventListener('focusin', () => activar(i)); });
  const DISPOSICIONES = [[1, 'vista1', 'Un panel'], [2, 'dividir', 'Dos paneles'], [4, 'cuadricula', 'Cuatro paneles (2×2)']];
  function mostrarPaneles(destino) {
    const n = visibles.length;
    paneles.className = 'fm-paneles' + (n > 1 ? ` fm-dividido fm-n${n}` : '');
    nodos.forEach((nodo, i) => {
      const posicion = visibles.indexOf(i);
      nodo.hidden = posicion < 0;
      nodo.classList.toggle('fm-secundario', posicion > 0);
      nodo.classList.toggle('fm-p2', posicion === 2);
      nodo.classList.toggle('fm-p3', posicion === 3);
      vivos[i]?.barra.querySelectorAll('[data-paneles]').forEach(b => b.setAttribute('aria-pressed', String(Number(b.dataset.paneles) === n)));
    });
    activar(destino);
    vivos[destino].enfocar();
  }
  const control = {
    n: () => visibles.length,
    disposiciones: DISPOSICIONES,
    /** Los paneles nuevos abren en la carpeta del activo. Al reducir la disposición se conserva su carpeta. */
    async poner(nuevo, desde = 0, ruta = vivos[0]?.ruta()) {
      const antes = visibles.length;
      if (cambiandoDisposicion || !DISPOSICIONES.some(([k]) => k === nuevo) || nuevo === antes) return;
      cambiandoDisposicion = true;
      try {
        const posicion = visibles.indexOf(desde);
        if (nuevo > antes) {
          const nuevos = nodos.map((_, i) => i).filter(i => !visibles.includes(i)).slice(0, nuevo - antes);
          for (const i of nuevos) {
            if (!vivos[i]) vivos[i] = await montarPanel(nodos[i], portapapeles, control, i, ruta, vida.signal);
            else await vivos[i].ubicar(ruta);
          }
          visibles = visibles.concat(nuevos).sort((a, b) => a - b);
          mostrarPaneles(nuevos[0]);
        } else {
          const destino = visibles[posicion % nuevo];
          if (posicion >= nuevo && vivos[desde]?.ruta()) await vivos[destino].ubicar(vivos[desde].ruta());
          visibles = visibles.slice(0, nuevo);
          mostrarPaneles(destino);
        }
      } finally {
        cambiandoDisposicion = false;
      }
    },
    cerrar(i) {
      if (cambiandoDisposicion || visibles.length < 2 || !visibles.includes(i)) return;
      const posicion = visibles.indexOf(i);
      visibles = visibles.filter(k => k !== i);
      mostrarPaneles(visibles.includes(activo) ? activo : visibles[Math.min(posicion, visibles.length - 1)]);
    },
    /** F3: un panel → dos → cuatro → un panel. Con tres, completa la cuadrícula. */
    ciclar: (desde, ruta) => control.poner(visibles.length === 1 ? 2 : visibles.length < 4 ? 4 : 1, desde, ruta),
  };
  const marco = h('div', { class: 'fm-marco' }, cabecera, h('div', { class: 'fm-cuerpo' }, lateral, paneles));
  contenedor.replaceChildren(marco);
  vivos[0] = await montarPanel(nodos[0], portapapeles, control, 0, undefined, vida.signal);
  activar(0);
  return {
    cerrar: () => { vida.abort(); if (--ventanasAbiertas === 0) { conexionesFtp.clear(); portapapeles.datos = null; } },
    dimensionar(nodo) {
      const { width, height } = nodo.getBoundingClientRect();
      nodo.style.width = Math.min(width, 1206) + 'px';
      nodo.style.height = Math.min(height, 884) + 'px';
    },
    // El escritorio llama a `mostrar` en cada cambio de foco dentro de la ventana: si el foco ya está en el gestor (la barra de ubicación, otro panel)
    // no se le quita; solo se lo da al panel activo cuando la ventana se trae al frente desde fuera.
    mostrar: () => { if (!marco.contains(document.activeElement)) vivos[activo].mostrar(); },
    ubicar: ruta => vivos[activo].ubicar(ruta),
  };
}

async function montarPanel(contenedor, portapapeles, control, indice, rutaInicial, signal) {
  const S = {
    ruta: null, padre: null, historial: [], i: -1, entradas: [], visibles: [], truncado: false,
    orden: { campo: 'nombre', asc: true },
    vista: almacen.leer('fm.vista', 'detalles'),
    ocultos: almacen.leer('fm.ocultos', '0') === '1',
    filtro: '', sel: new Set(), ancla: -1, activa: -1, error: null, cargando: false, mensaje: '', lugares: [], cargado: 0,
  };
  const prefijo = `fm-p${++siguientePanel}-`;
  let secuencia = 0;
  // Conexión FTP/SFTP que se está mirando en este panel (null = disco local).
  let remoto = null;
  let arbolFtp = null;

  // ---------- estructura ----------
  const btn = (clase, icono, etiqueta, titulo, onclick) => h('button', { type: 'button', class: 'fm-btn ' + clase, 'aria-label': etiqueta, title: titulo, onclick }, ico(icono));
  const bAtras = btn('', 'atras', 'Atrás', 'Atrás (Alt+Izquierda)', () => irIndice(S.i - 1));
  const bAdelante = btn('', 'adelante', 'Adelante', 'Adelante (Alt+Derecha)', () => irIndice(S.i + 1));
  const bSubir = btn('', 'subir', 'Subir', 'Subir (Alt+Arriba)', () => subir());
  const bActualizar = btn('', 'actualizar', 'Actualizar', 'Actualizar (F5)', () => refrescar());
  const campoRuta = h('input', { class: 'fm-ruta', type: 'text', 'aria-label': 'Ubicación', spellcheck: 'false', autocomplete: 'off' });
  const campoFiltro = h('input', { class: 'fm-filtro', type: 'search', 'aria-label': 'Filtrar por nombre', placeholder: 'Filtrar…', autocomplete: 'off' });
  const bDetalles = btn('', 'lista', 'Vista de detalles', 'Detalles', () => cambiarVista('detalles'));
  const bIconos = btn('', 'carpeta', 'Vista de iconos', 'Vista de iconos', () => cambiarVista('iconos'));
  const disposicion = h('div', { role: 'group', class: 'fm-disposicion', 'aria-label': 'Distribución de paneles' },
    ...control.disposiciones.map(([cantidad, icono, nombre]) => {
      const boton = btn('', icono, nombre, nombre + ' (F3 alterna)', () => control.poner(cantidad, indice, S.ruta));
      boton.dataset.paneles = cantidad;
      boton.setAttribute('aria-pressed', String(control.n() === cantidad));
      return boton;
    }));
  const bOcultos = btn('', 'ojo', 'Archivos ocultos', 'Mostrar archivos ocultos (Ctrl+H)', () => alternarOcultos());
  const bMenu = h('button', { type: 'button', class: 'fm-btn fm-acciones', 'aria-haspopup': 'menu', 'aria-label': 'Acciones', title: 'Acciones', onclick: () => {
    const r = bMenu.getBoundingClientRect();
    abrirMenu(r.left, r.bottom);
  } }, ico('puntos'));
  const bNueva = btn('', 'carpeta-mas', 'Nueva carpeta', 'Nueva carpeta (Ctrl+Mayús+N)', () => crear('carpeta'));
  const bBuscar = btn('', 'buscar', 'Buscar archivos', 'Buscar archivos (Ctrl+F)', () => buscarArchivos());
  const bNuevoArchivo = btn('', 'archivo-mas', 'Nuevo archivo', 'Nuevo archivo', () => crear('archivo'));
  // Campo y sentido del orden, también sin la vista de detalles. Elegir el campo que ya está puesto invierte el sentido; por fecha, lo más nuevo primero.
  const CAMPOS = { nombre: 'Nombre', tamano: 'Tamaño', modificado: 'Fecha de modificado', tipo: 'Tipo' };
  function ordenarPor(campo) {
    S.orden = { campo, asc: S.orden.campo === campo ? !S.orden.asc : campo !== 'modificado' };
    S.sel.clear(); S.activa = -1; repintar();
  }
  const bOrden = h('button', { type: 'button', class: 'fm-btn fm-orden', 'aria-haspopup': 'menu', onclick: () => {
    const r = bOrden.getBoundingClientRect();
    abrirMenu(r.left, r.bottom, Object.entries(CAMPOS).map(([campo, texto]) =>
      [S.orden.campo === campo ? `${texto} ${S.orden.asc ? '↑' : '↓'}` : texto, () => ordenarPor(campo), true]));
  } });
  const bProyecto = h('button', { type: 'button', class: 'fm-btn fm-proyecto', 'aria-label': 'Abrir como proyecto', title: 'Abrir esta carpeta como proyecto en el Editor', onclick: () => abrirEditor(S.ruta, true) }, ico('editor'));
  const bCerrarPanel = btn('fm-cerrar-panel', 'cerrar', 'Cerrar este panel', 'Cerrar este panel', () => control.cerrar(indice));
  // Ubicación como migas (cada carpeta se puede pulsar); el lápiz, Ctrl+L o un clic en el hueco permiten escribirla.
  const migas = h('nav', { class: 'fm-migas', 'aria-label': 'Ruta' });
  const bEditarRuta = btn('fm-editar-ruta', 'redactar', 'Escribir la ruta', 'Escribir la ruta (Ctrl+L)', () => editarRuta());
  const cajaRuta = h('div', { class: 'fm-caja-ruta' }, migas, campoRuta, bEditarRuta);
  const barra = h('header', { class: 'fm-barra' }, bAtras, bAdelante, bSubir, bActualizar, cajaRuta, campoFiltro, bBuscar, h('span', { class: 'fm-sep' }),
    bNueva, bNuevoArchivo, disposicion, bDetalles, bIconos, bOrden, bOcultos);
  const buscarSistema = h('button', { type: 'button', class: 'fm-lugar fm-buscar-sistema', title: 'Buscar desde / (Ctrl+Mayús+F)',
    onclick: () => buscarArchivos(true) }, ico('buscar'), 'Buscar en el sistema');
  const lugares = h('nav', { class: 'fm-lugares', 'aria-label': 'Lugares' });
  const aviso = h('div', { class: 'fm-aviso', role: 'alert', hidden: true });
  const lista = h('div', { class: 'fm-lista', role: 'listbox', 'aria-multiselectable': 'true', 'aria-label': 'Archivos', tabindex: '0' });
  const bVaciar = h('button', { type: 'button', class: 'fm-vaciar', hidden: true, onclick: () => vaciar() }, ico('papelera'), 'Vaciar papelera');
  const centro = h('section', { class: 'fm-centro' }, aviso, bVaciar, lista);
  const estado = h('footer', { class: 'fm-estado' });
  // La barra y la lista de Lugares no van dentro del panel: `montar` muestra las del panel activo, una sola vez para todos los paneles.
  const raiz = h('div', { class: 'fm' }, h('div', { class: 'fm-controles-panel' }, bCerrarPanel), centro, estado);
  contenedor.replaceChildren(raiz);
  const dialogos = crearDialogos(contenedor, () => lista);
  const ftp = crearFtp(dialogos, pintarLugares, signal, conexionesFtp, navegarFtp, () => remoto?.perfil.id ?? null, volverLocal, pintarArbolFtp);
  const soloLocal = () => {
    if (!remoto) return false;
    S.error = 'Esta acción solo está disponible para archivos locales.';
    pintarBarra();
    return true;
  };
  /** Entra a una conexión remota (o cambia de carpeta en ella). Si no se puede listar, el panel queda como estaba. */
  async function navegarFtp(conexion, ruta) {
    const previo = { remoto, historial: S.historial, i: S.i };
    if (remoto !== conexion) { remoto = conexion; S.historial = []; S.i = -1; }
    const ok = await ir(ruta || '.');
    if (!ok) { remoto = previo.remoto; S.historial = previo.historial; S.i = previo.i; repintar(); }
    pintarLugares();
    return ok;
  }
  /** Sale de la conexión remota y vuelve a una carpeta local (historial nuevo: atrás/adelante no mezclan local y remoto). */
  async function irLocal(ruta) {
    if (remoto) { remoto = null; arbolFtp = null; S.historial = []; S.i = -1; }
    const ok = await ir(ruta);
    pintarLugares();
    return ok;
  }
  function volverLocal() { irLocal(S.lugares.find(l => l.id === 'casa')?.ruta ?? '/'); }
  const menu = h('div', { class: 'fm-menu', role: 'menu', hidden: true });
  contenedor.append(menu);
  let favoritos = [];
  try { favoritos = JSON.parse(almacen.leer('fm.favoritos', '[]')); } catch { /* preferencias antiguas */ }
  if (!Array.isArray(favoritos)) favoritos = [];
  let unidades = [];
  const transferencias = h('div', { class: 'fm-trabajos', 'aria-label': 'Operaciones' });
  contenedor.append(transferencias);

  // ---------- datos ----------
  async function cargarLugares() {
    // Dos lecturas independientes: se piden juntas y se pinta una sola vez.
    const [lugares, dispositivos] = await Promise.all([
      api('/api/archivos/lugares').catch(() => []),
      api('/api/archivos/unidades').catch(() => null),
    ]);
    S.lugares = lugares ?? [];
    unidades = dispositivos?.blockdevices ?? [];
    pintarLugares();
  }

  async function leerCarpeta(ruta) {
    const mia = ++secuencia;
    S.cargando = true;
    pintarBarra();
    try {
      const d = remoto ? await ftp.listar(remoto, ruta, signal) : await api('/api/archivos/lista', { params: { ruta } });
      if (mia !== secuencia) return null;
      if (!remoto) await sumarEquipos(d);
      return mia === secuencia ? d : null;
    } catch (e) {
      if (mia !== secuencia) return null;
      S.error = e.message;
      return null;
    } finally {
      if (mia === secuencia) { S.cargando = false; }
    }
  }

  /** Los equipos enlazados conectados se ven como carpetas dentro de Compartida (y «Subir» desde ellos vuelve ahí). */
  async function sumarEquipos(d) {
    const compartida = S.lugares.find(l => l.id === 'compartida');
    if (!compartida) return;
    if (d.ruta === compartida.real || d.ruta === compartida.ruta) {
      // Se consulta de nuevo: el otro equipo se conecta y desconecta mientras Archivos está abierto.
      const lugares = await api('/api/archivos/lugares').catch(() => S.lugares);
      d.entradas = [...d.entradas, ...lugares.filter(l => l.id.startsWith('equipo-') && l.conectado)
        .map(l => ({ nombre: l.nombre, tipo: 'carpeta', tamano: 0, modificado: 0, oculto: false, enlace: false, roto: false, equipo: { ruta: l.ruta, ip: l.ip } }))];
    } else if (S.lugares.some(l => l.id.startsWith('equipo-') && l.ruta === d.ruta)) d.padre = compartida.real ?? compartida.ruta;
  }

  // Cada carpeta visitada aporta sus subcarpetas al lateral. Plegar una rama conserva la carpeta visible en el panel.
  function registrarCarpetaFtp(d) {
    const dentroDe = (ruta, base) => ruta === base || ruta.startsWith(base === '/' ? '/' : base + '/');
    if (arbolFtp?.conexion !== remoto || !dentroDe(d.ruta, arbolFtp.raiz)) {
      arbolFtp = { conexion: remoto, raiz: d.ruta, carpetas: new Map(), abiertas: new Set() };
    }
    if (!arbolFtp.carpetas.has(d.ruta)) arbolFtp.abiertas.add(d.ruta);
    arbolFtp.carpetas.set(d.ruta, d.entradas.filter(e => e.tipo === 'carpeta'));
  }

  function pintarArbolFtp() {
    const arbol = arbolFtp;
    if (!arbol || arbol.conexion !== remoto) return null;
    function rama(ruta, nombre) {
      const abierta = arbol.abiertas.has(ruta);
      const hijos = arbol.carpetas.get(ruta);
      const contenido = h('ul', { class: 'fm-ftp-ramas', hidden: !abierta });
      if (abierta && hijos) {
        for (const carpeta of ordenar(hijos.filter(e => S.ocultos || !e.oculto), { campo: 'nombre', asc: true })) {
          const destino = unir(ruta, carpeta.nombre);
          const sub = rama(destino, carpeta.nombre);
          contenido.append(h('li', {}, h('div', { class: 'fm-lugar-fila' }, sub.control,
            h('button', { type: 'button', class: 'fm-lugar', title: destino,
              'aria-current': S.ruta === destino ? 'location' : null, onclick: () => abrir(destino),
            }, ico('carpeta', 't-carpeta'), h('span', { texto: carpeta.nombre }))), sub.contenido));
        }
      }
      const etiqueta = `${abierta ? 'Plegar' : 'Desplegar'} ${nombre}`;
      const control = h('button', { type: 'button', class: 'fm-ftp-rama', 'aria-expanded': String(abierta),
        'aria-label': etiqueta, title: etiqueta, 'data-rama-ftp': ruta,
        onclick: async () => {
          if (abierta) arbol.abiertas.delete(ruta);
          else if (hijos) arbol.abiertas.add(ruta);
          else { await abrir(ruta, true); return; }
          pintarLugares();
          enfocarRama(ruta);
        },
      }, ico('chevron', 'fm-ftp-flecha'));
      return { control, contenido };
    }
    function enfocarRama(ruta) {
      lugares.querySelector(`[data-rama-ftp="${CSS.escape(ruta)}"]`)?.focus();
    }
    async function abrir(ruta, desdeFlecha = false) {
      const ok = await ir(ruta);
      if (desdeFlecha) enfocarRama(ruta);
      else if (ok) lista.focus();
    }
    return rama(arbol.raiz, remoto.perfil.nombre);
  }

  function aplicar(d) {
    S.ruta = d.ruta; S.padre = d.padre; S.entradas = d.entradas; S.truncado = d.truncado; S.cargado = Date.now();
    S.libre = d.libre ?? null; S.total = d.total ?? null;
    if (remoto) registrarCarpetaFtp(d);
    else almacen.guardar('fm.ruta', d.ruta);
  }

  /** Va a una carpeta nueva y la añade al historial. */
  async function ir(ruta) {
    S.error = null;
    const d = await leerCarpeta(ruta);
    if (d) {
      aplicar(d);
      S.historial = S.historial.slice(0, S.i + 1);
      if (S.historial[S.historial.length - 1] !== d.ruta) S.historial.push(d.ruta);
      S.i = S.historial.length - 1;
      S.sel.clear(); S.ancla = -1; S.activa = -1; S.filtro = ''; campoFiltro.value = '';
      lista.scrollTop = 0;
    }
    repintar();
    return !!d;
  }
  async function irIndice(j) {
    if (j < 0 || j >= S.historial.length) return;
    S.error = null;
    const d = await leerCarpeta(S.historial[j]);
    if (d) { aplicar(d); S.i = j; S.sel.clear(); S.ancla = -1; S.activa = -1; S.filtro = ''; campoFiltro.value = ''; lista.scrollTop = 0; }
    repintar();
  }
  async function subir() { if (S.padre) await ir(S.padre); }
  async function refrescar() {
    if (!S.ruta) return;
    S.error = null;
    const previa = new Set([...S.sel].map(i => S.visibles[i]?.nombre));
    const d = await leerCarpeta(S.ruta);
    if (d) {
      aplicar(d);
      calcularVisibles();
      S.sel = new Set(S.visibles.map((e, i) => (previa.has(e.nombre) ? i : -1)).filter(i => i >= 0));
    }
    repintar();
  }

  // ---------- vista ----------
  function calcularVisibles() {
    const q = S.filtro.trim().toLowerCase();
    const base = S.entradas.filter(e => (S.ocultos || !e.oculto) && (!q || e.nombre.toLowerCase().includes(q)));
    S.visibles = ordenar(base, S.orden);
  }
  function lugarActivo() {
    if (remoto) return null;
    let mejor = null;
    for (const l of S.lugares) {
      if (S.ruta === l.ruta || (S.ruta && S.ruta.startsWith(l.ruta === '/' ? '/' : l.ruta + '/'))) {
        if (!mejor || l.ruta.length > mejor.ruta.length) mejor = l;
      }
    }
    return mejor?.id ?? null;
  }
  /** Clase de color del ícono de una unidad: sistema (raíz), arranque (EFI), USB o removible, y el resto de discos. `hotplug` viene de lsblk (booleano o «1»). */
  function tipoUnidad(u) {
    if (u.mountpoint === '/' || /raiz|ra[ií]z/i.test(u.label ?? '')) return 'u-sistema';
    if (/efi/i.test(u.label ?? '') || (u.fstype === 'vfat' && /boot|efi/i.test(u.mountpoint ?? ''))) return 'u-efi';
    if (u.hotplug === true || u.hotplug === 1 || u.hotplug === '1') return 'u-usb';
    return 'u-disco';
  }
  function pintarLugares() {
    const activo = lugarActivo();
    const links = S.lugares.filter(l => !l.id.startsWith('equipo-')).map(l =>
      h('li', {}, h('button', { type: 'button', class: l.llena ? 'fm-lugar fm-lugar-llena' : 'fm-lugar', 'data-lugar': l.id, title: l.llena ? `${l.ruta} (con contenido)` : l.ruta, 'aria-current': l.id === activo ? 'true' : null, onclick: () => { irLocal(l.ruta).then(() => lista.focus()); } },
        ico(ICONO_LUGAR[l.icono] ?? 'carpeta'), h('span', { texto: l.nombre })),
        null));
    const anclados = favoritos.map(ruta => h('li', { class: 'fm-lugar-fila' },
      h('button', { type: 'button', class: 'fm-lugar', title: ruta, onclick: () => irLocal(ruta) }, ico('carpeta'), h('span', { texto: ruta.split('/').pop() || ruta })),
      btn('', 'cerrar', 'Quitar acceso', 'Quitar acceso', () => guardarFavoritos(favoritos.filter(p => p !== ruta)))));
    const discos = unidades.filter(unidadListable);
    // `replaceChildren(null)` escribe el texto «null»: los grupos que no hay se descartan.
    lugares.replaceChildren(...[buscarSistema, h('h3', { texto: 'Lugares' }), h('ul', {}, links),
      anclados.length ? h('h3', { texto: 'Anclados' }) : null, anclados.length ? h('ul', {}, anclados) : null,
      discos.length ? h('h3', { texto: 'Unidades' }) : null,
      discos.length ? h('ul', {}, discos.map(u => conMenuDeUnidad(h('li', { class: 'fm-lugar-fila' },
        h('button', { type: 'button', class: 'fm-lugar', title: u.mountpoint || u.path, onclick: () => {
          if (u.mountpoint) irLocal(u.mountpoint);
          else cambiarUnidad(u, 'mount');
        } }, ico('disk', tipoUnidad(u)), h('span', { texto: u.label || u.path.split('/').pop() },
          u.mountpoint ? (u.fsavail != null ? h('small', { texto: bytes(Number(u.fsavail)) + ' libres' }) : null)
            : h('small', { texto: 'Sin montar' + (u.size ? ' · ' + bytes(Number(u.size)) : '') }))),
        u.mountpoint && u.mountpoint !== '/' ? btn('', 'subir', 'Desmontar unidad', 'Desmontar unidad', () => cambiarUnidad(u, 'unmount'))
          : !u.mountpoint ? btn('fm-montar', 'subir', 'Montar unidad', 'Montar y abrir', () => cambiarUnidad(u, 'mount')) : null), u))) : null, ...ftp.pintar()].filter(Boolean));
  }
  /** Clic derecho sobre una unidad de la lista: siempre lista «Montar y abrir» (o «Abrir»), «Desmontar» y «Formatear…»; lo que no se puede hacer queda deshabilitado.
   *  Formatear lo hace el complemento Discos: si no está instalado, la opción lleva a la Tienda. */
  function conMenuDeUnidad(fila, u) {
    fila.addEventListener('contextmenu', e => {
      e.preventDefault();
      const montada = !!u.mountpoint;
      const sistema = u.mountpoint === '/';
      const hayFormatear = (document.documentElement.dataset.pedidos ?? '').split(' ').includes('solh:formatear-unidad');
      const items = [
        [montada ? 'Abrir' : 'Montar y abrir', () => { if (u.mountpoint) irLocal(u.mountpoint); else cambiarUnidad(u, 'mount'); }],
        ['Desmontar', () => cambiarUnidad(u, 'unmount'), '', !montada || sistema],
        hayFormatear ? ['Formatear…', () => document.dispatchEvent(new CustomEvent('solh:formatear-unidad', { detail: { ruta: u.path } })), 'peligro', sistema]
          : ['Formatear… (instalar Discos)', () => document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'tienda' } })), 'peligro', sistema],
      ];
      menu.replaceChildren(...items.map(([texto, accion, clase, deshabilitado]) => h('button', { type: 'button', role: 'menuitem', class: clase ?? '', disabled: !!deshabilitado, texto, onclick: () => { menu.hidden = true; lista.focus(); accion(); } })));
      menu.hidden = false;
      menu.style.left = Math.max(5, Math.min(e.clientX, window.innerWidth - menu.offsetWidth - 5)) + 'px';
      menu.style.top = Math.max(5, Math.min(e.clientY, window.innerHeight - menu.offsetHeight - 5)) + 'px';
      menu.querySelector('button:not(:disabled)')?.focus();
    });
    return fila;
  }

  function pintarBarra() {
    bAtras.disabled = S.i <= 0;
    bAdelante.disabled = S.i >= S.historial.length - 1;
    bSubir.disabled = !S.padre;
    bNueva.disabled = !S.ruta || !!enPapelera();
    bVaciar.hidden = !S.ruta || S.ruta !== rutaPapelera();
    bVaciar.disabled = !S.entradas.length || S.cargando;
    bBuscar.disabled = !S.ruta || !!remoto;
    bActualizar.classList.toggle('girando', S.cargando);
    bActualizar.title = S.cargando ? 'Cargando…' : 'Actualizar (F5)';
    if (document.activeElement !== campoRuta) campoRuta.value = S.ruta ?? '';
    pintarMigas();
    bNuevoArchivo.disabled = !S.ruta || !!enPapelera() || !!remoto;
    bProyecto.disabled = !S.ruta || !!enPapelera() || !!remoto;
    bOrden.replaceChildren(h('span', { 'aria-hidden': 'true', texto: S.orden.asc ? '↑' : '↓' }));
    bOrden.title = `Ordenar (ahora por ${CAMPOS[S.orden.campo].toLowerCase()}, ${S.orden.asc ? 'ascendente' : 'descendente'})`;
    bOrden.setAttribute('aria-label', bOrden.title);
    bDetalles.setAttribute('aria-pressed', String(S.vista === 'detalles'));
    bIconos.setAttribute('aria-pressed', String(S.vista === 'iconos'));
    bOcultos.setAttribute('aria-pressed', String(S.ocultos));
    bOcultos.firstElementChild.firstElementChild.setAttribute('href', S.ocultos ? '#i-ojo' : '#i-ojo-no');
    aviso.hidden = !S.error;
    aviso.replaceChildren(...(S.error ? [h('span', { texto: S.error }), h('button', { type: 'button', 'aria-label': 'Cerrar el aviso', onclick: () => { S.error = null; pintarBarra(); } }, ico('cerrar'))] : []));
  }
  function pintarMigas() {
    if (!S.ruta) { migas.replaceChildren(); return; }
    const partes = S.ruta.split('/').filter(Boolean);
    const nodos = [h('button', { type: 'button', class: 'fm-miga', title: '/', onclick: () => ir('/') }, '/')];
    partes.forEach((p, i) => {
      const destino = '/' + partes.slice(0, i + 1).join('/');
      nodos.push(h('span', { class: 'fm-miga-sep', 'aria-hidden': 'true', texto: '›' }),
        h('button', { type: 'button', class: 'fm-miga' + (i === partes.length - 1 ? ' actual' : ''), title: destino, 'aria-current': i === partes.length - 1 ? 'location' : null, onclick: () => ir(destino).then(() => lista.focus()), texto: p }));
    });
    migas.replaceChildren(...nodos);
    migas.scrollLeft = migas.scrollWidth; // en rutas largas se ve el final
  }
  function editarRuta() {
    cajaRuta.classList.add('editando');
    campoRuta.value = S.ruta ?? '';
    campoRuta.focus(); campoRuta.select();
  }
  function pintarEstado() {
    const carpetas = S.visibles.filter(e => e.tipo === 'carpeta').length, archivos = S.visibles.length - carpetas;
    const pesan = S.visibles.reduce((t, e) => t + (e.tipo === 'archivo' ? Number(e.tamano) || 0 : 0), 0);
    const ocultos = S.ocultos ? 0 : S.entradas.filter(e => e.oculto).length;
    const partes = [`${carpetas} carpeta${carpetas === 1 ? '' : 's'} y ${archivos} archivo${archivos === 1 ? '' : 's'}${archivos ? ` (${bytes(pesan)})` : ''}${ocultos ? ` · ${ocultos} oculto${ocultos === 1 ? '' : 's'}` : ''}`];
    const sel = [...S.sel].map(i => S.visibles[i]).filter(Boolean);
    if (sel.length === 1) partes.push(sel[0].tipo === 'archivo' ? `«${sel[0].nombre}» · ${bytes(sel[0].tamano)}` : `«${sel[0].nombre}»`);
    else if (sel.length > 1) partes.push(`${sel.length} seleccionados`);
    if (S.truncado) partes.push('Se muestran solo los primeros 5.000 elementos');
    estado.replaceChildren(...partes.map(t => h('span', { texto: t })), h('span', { class: 'fm-mensaje', role: 'status', texto: S.mensaje }),
      ...(S.total ? [h('span', { class: 'fm-espacio', texto: `${bytes(S.libre)} libres de ${bytes(S.total)}` })] : []));
  }
  function nodoEntrada(e, i) {
    const cat = categoria(e);
    const clases = ['', S.sel.has(i) ? '' : '', e.oculto ? 'fm-oculto' : '', e.roto ? 'fm-roto' : '', i === S.activa ? 'activa' : ''].filter(Boolean).join(' ');
    const base = { draggable: 'false', role: 'option', id: prefijo + i, 'data-i': i, 'aria-selected': String(S.sel.has(i)), title: e.nombre + (e.enlace ? ' (enlace)' : '') };
    const icono = ico(e.equipo ? ICONO_LUGAR.anfitrion : ICONO_CATEGORIA[cat] ?? 'archivo', 't-' + cat);
    const ip = e.equipo?.ip ? h('small', { class: 'fm-equipo-ip', texto: e.equipo.ip }) : null;
    if (S.vista !== 'detalles') {
      let vista = icono;
      if (S.vista === 'iconos') {
        vista = h('div', { class: 'fm-icono-vista', 'aria-hidden': 'true' }, icono);
        if (!remoto && S.ruta && esImagenVisible(e)) {
          const imagen = h('img', {
            alt: '', loading: 'lazy', decoding: 'async', draggable: 'false',
            onload: () => vista.classList.add('con-miniatura'),
            onerror: () => imagen.remove(),
          });
          vista.append(imagen);
          imagen.src = urlVer(unir(S.ruta, e.nombre));
        }
      }
      return h('div', { ...base, class: ('fm-icono ' + clases).trim() },
        vista, h('span', { texto: e.nombre }), ip,
        e.tipo === 'archivo' ? h('small', { class: 'fm-icono-tam', texto: bytes(e.tamano) }) : null);
    }
    return h('div', { ...base, class: ('fm-fila ' + (e.equipo ? 'fm-fila-equipo ' : '') + clases).trim() },
      h('div', { class: 'fm-nombre' }, icono, h('span', {}, e.nombre, ip)),
      h('div', { class: 'fm-tam', texto: e.tipo === 'carpeta' ? '' : bytes(e.tamano) }),
      h('div', { class: 'fm-fecha', texto: e.modificado ? fechaCorta.format(new Date(e.modificado * 1000)) : '' }),
      h('div', { class: 'fm-tipo', texto: etiquetaTipo(e) }));
  }
  function cabecera() {
    const col = (campo, texto) => h('button', { type: 'button', 'data-campo': campo, 'aria-label': `Ordenar por ${texto.toLowerCase()}` },
      texto, S.orden.campo === campo ? h('span', { 'aria-hidden': 'true', texto: S.orden.asc ? '▲' : '▼' }) : null);
    return h('div', { class: 'fm-cab', role: 'presentation' }, col('nombre', 'Nombre'), col('tamano', 'Tamaño'), col('modificado', 'Modificado'), col('tipo', 'Tipo'),
      h('div', { class: 'fm-cab-acc' }, bProyecto));
  }
  function pintarLista() {
    const marco = document.createDocumentFragment();
    if (S.vista === 'detalles') marco.append(cabecera());
    if (!S.visibles.length) {
      marco.append(h('div', { class: 'fm-vacio', texto: S.filtro ? 'Ningún elemento coincide con el filtro.' : S.entradas.length && !S.ocultos ? 'Esta carpeta solo tiene elementos ocultos (Ctrl+H para verlos).' : 'Esta carpeta está vacía.' }));
    } else {
      const cuerpo = h('div', { class: S.vista === 'compacta' ? 'fm-iconos fm-compacta' : S.vista === 'iconos' ? 'fm-iconos' : '', role: 'presentation' });
      const f = document.createDocumentFragment();
      S.visibles.forEach((e, i) => f.append(nodoEntrada(e, i)));
      cuerpo.append(f);
      marco.append(cuerpo);
    }
    lista.replaceChildren(marco);
    if (S.activa >= 0) lista.setAttribute('aria-activedescendant', prefijo + S.activa); else lista.removeAttribute('aria-activedescendant');
  }
  function repintar() {
    calcularVisibles();
    if (S.activa >= S.visibles.length) S.activa = -1;
    pintarBarra(); pintarLugares(); pintarLista(); pintarEstado();
  }
  function marcarSeleccion() {
    // Solo se actualizan los atributos: no se reconstruye la lista al seleccionar.
    lista.querySelectorAll('[data-i]').forEach(n => {
      const i = Number(n.dataset.i);
      n.setAttribute('aria-selected', String(S.sel.has(i)));
      n.classList.toggle('activa', i === S.activa);
    });
    if (S.activa >= 0) { lista.setAttribute('aria-activedescendant', prefijo + S.activa); document.getElementById(prefijo + S.activa)?.scrollIntoView({ block: 'nearest' }); }
    pintarEstado();
  }

  // ---------- acciones ----------
  function cambiarVista(v) { S.vista = v; almacen.guardar('fm.vista', v); repintar(); }
  function alternarOcultos() { S.ocultos = !S.ocultos; almacen.guardar('fm.ocultos', S.ocultos ? '1' : '0'); S.sel.clear(); S.activa = -1; repintar(); }
  function abrir(i) {
    const e = S.visibles[i];
    if (!e) return;
    if (e.tipo === 'carpeta') { ir(rutaDe(e)).then(() => lista.focus()); return; }
    if (remoto) {
      document.dispatchEvent(new CustomEvent('solh:abrir-editor', {
        detail: { remoto: { conexion: remoto, carpeta: S.ruta, nombre: e.nombre } },
      }));
      return;
    }
    verArchivo(e, unir(S.ruta, e.nombre));
  }
  function seleccionar(i, { extender = false, alternar = false } = {}) {
    if (i < 0 || i >= S.visibles.length) return;
    if (extender && S.ancla >= 0) {
      S.sel = new Set();
      const [a, b] = [Math.min(S.ancla, i), Math.max(S.ancla, i)];
      for (let k = a; k <= b; k++) S.sel.add(k);
    } else if (alternar) {
      if (S.sel.has(i)) S.sel.delete(i); else S.sel.add(i);
      S.ancla = i;
    } else {
      S.sel = new Set([i]);
      S.ancla = i;
    }
    S.activa = i;
    S.mensaje = '';
    marcarSeleccion();
  }
  function columnas() {
    if (S.vista === 'detalles') return 1;
    const nodos = lista.querySelectorAll('.fm-icono');
    if (nodos.length < 2) return 1;
    const y = nodos[0].offsetTop;
    let n = 0;
    while (n < nodos.length && nodos[n].offsetTop === y) n++;
    return Math.max(1, n);
  }


  const rutaDe = e => e.equipo?.ruta ?? unir(S.ruta, e.nombre);
  const seleccion = () => [...S.sel].map(i => S.visibles[i]).filter(e => e && !e.equipo);
  const rutasSeleccion = () => seleccion().map(e => unir(S.ruta, e.nombre));
  const rutaPapelera = () => S.lugares.find(l => l.id === 'papelera')?.ruta;
  const enPapelera = () => !remoto && rutaPapelera() && (S.ruta === rutaPapelera() || S.ruta?.startsWith(rutaPapelera() + '/'));
  const confirmar = (titulo, mensaje, texto = 'Aceptar') => dialogos.confirmar(titulo, mensaje, [
    { texto: 'Cancelar', valor: null }, { texto, valor: true, peligro: true },
  ]);
  const post = (ruta, params) => api(ruta, { metodo: 'POST', params });

  async function ejecutar(accion) {
    try { return await accion(); }
    catch (e) { S.error = e.message; pintarBarra(); return null; }
  }

  function guardarFavoritos(lista) {
    favoritos = lista;
    almacen.guardar('fm.favoritos', JSON.stringify(lista));
    pintarLugares();
  }

  function anclar(ruta) {
    if (soloLocal()) return;
    if (ruta && !favoritos.includes(ruta)) guardarFavoritos([...favoritos, ruta]);
  }

  async function cambiarUnidad(unidad, accion) {
    if (accion === 'unmount' && !(await confirmar('Desmontar unidad', unidad.label || unidad.path, 'Desmontar'))) return;
    await ejecutar(async () => {
      if (accion === 'mount' && unidad.fstype === 'crypto_LUKS') throw new Error('La unidad está cifrada y Archivos todavía no puede desbloquearla.');
      let d;
      try { d = await post('/api/archivos/unidades', { accion, ruta: unidad.path }); }
      catch (e) {
        await refrescarUnidades();
        throw new Error(errorDeUnidad(e.message, accion));
      }
      await aplicarUnidades(d.blockdevices ?? []);
      const cambio = unidades.find(u => u.path === unidad.path);
      if (accion === 'mount' && cambio?.mountpoint) await ir(cambio.mountpoint);
    });
  }

  /** Repaints the drive list and leaves any folder whose drive is gone (unmounted here or elsewhere, or unplugged). */
  async function aplicarUnidades(nuevas) {
    const perdidos = montajesPerdidos(unidades, nuevas);
    unidades = nuevas;
    pintarLugares();
    if (!remoto && perdidos.some(p => S.ruta === p || S.ruta?.startsWith(p + '/'))) {
      await ir(S.lugares.find(l => l.id === 'casa')?.ruta ?? '/');
    }
  }

  // ---------- módulos del panel ----------
  // Contexto del panel para los módulos archivos-*.js: lo leen como P.nombre al llamar (las variables, con getters para ver el valor actual).
  const P = { S, rutaDe, abrir, alternarOcultos, anclar, barra, bMenu, cajaRuta, cambiarVista, campoFiltro, campoRuta, cargarLugares, columnas, confirmar, contenedor, control, dialogos, editarRuta, ejecutar, enPapelera, ftp, indice, ir, irIndice, lista, lugares, marcarSeleccion, menu, migas, pintarEstado, pintarMigas, portapapeles, post, raiz, refrescar, get remoto() { return remoto; }, repintar, rutaPapelera, rutasSeleccion, seleccion, seleccionar, signal, soloLocal, subir, transferencias };
  const { esperar, trabajo, borrarVarios, operarRemoto, crear, renombrar, borrarRemoto, guardarSeleccion, politicaColision, transferir, seguirSubida, subirArchivos, pegar, descartar, restaurar, vaciar, comprimir, descomprimirAqui } = Object.assign(P, crearOperaciones(P));
  const { explorarTamanos, buscarArchivos, mostrarArchivoEnLista } = Object.assign(P, crearHerramientas(P));
  const { propiedades, abrirEditor, verArchivo, vistaDatos } = Object.assign(P, crearVisores(P));
  const { abrirMenu } = Object.assign(P, crearMenu(P));
  const { terminarArrastre, soltarArrastre, preguntarAlSoltar } = Object.assign(P, crearArrastre(P));
  crearRecuadro(P); // seleccionar varios arrastrando un recuadro desde el vacío: archivos-recuadro.js
  crearEventos(P); // ratón, teclado, barra de ruta y filtro: archivos-eventos.js

  // Hay cambios que este panel no hace (conectar o quitar un USB, otro panel, la terminal): se consulta cada pocos segundos mientras la
  // ventana está visible y al volver a ella, sin avisos (si falla, queda la lista anterior). Solo se repinta cuando algo cambió.
  async function refrescarUnidades() {
    const d = await api('/api/archivos/unidades').catch(() => null);
    if (!d?.blockdevices || signal.aborted || firmaUnidades(d.blockdevices) === firmaUnidades(unidades)) return;
    await aplicarUnidades(d.blockdevices);
  }
  const vigia = setInterval(() => { if (!document.hidden) refrescarUnidades(); }, 4000);
  signal.addEventListener('abort', () => clearInterval(vigia), { once: true });
  window.addEventListener('focus', refrescarUnidades, { signal });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) refrescarUnidades(); }, { signal });

  // ---------- arranque ----------
  await cargarLugares();
  const casa = S.lugares.find(l => l.id === 'casa')?.ruta ?? '/';
  const ultima = rutaInicial ?? almacen.leer('fm.ruta', casa);
  if (!(await ir(ultima)) && ultima !== casa) { S.error = null; await ir(casa); }
  pintarBarra();

  return {
    async ubicar(ruta) {
      if (!await irLocal(ruta)) await mostrarArchivoEnLista(ruta);
      lista.focus();
    },
    ruta: () => S.ruta,
    barra,
    lugares,
    enfocar: () => lista.focus(),
    mostrar() {
      lista.focus();
      if (Date.now() - S.cargado > 5000) refrescar();
    },
  };
}
