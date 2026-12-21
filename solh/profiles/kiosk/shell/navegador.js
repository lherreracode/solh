// Navegador SOLH: una ventana más del escritorio, con pestañas, barra de direcciones y descargas propias del shell. La página de cada pestaña la dibuja el visor
// (solh-visor, CEF) en una vista nativa que pone sobre el hueco de la ventana, como en el Editor (ver `webapp.js` y `visor/src/navegador.rs`).
//
// Órdenes al visor: canal `navegador` de `puente.js` (JSON). Respuestas: evento `solh:navegador` en `window` (estado de cada pestaña, pestañas
// que abre una página, atajos de teclado pulsados dentro de la página, descargas, historial). Todo lo que llega es dato: se pinta como texto.
import { api } from './api.js';
import { bytes, h, ico, cambiarIco } from './dom.js';
import { vigilar } from './webapp.js';
import { crearSimulador } from './dispositivos/simulador.js';
import { crearBarraDispositivo } from './navegador-dispositivo.js';
import { favoritosDe, iconoValido, urlFavorita } from './navegador-favoritos.js';
import * as puente from './puente.js';
import { conectarArrastreFavoritos } from './navegador-favoritos-arrastre.js';
import { conectarOrdenPestanas } from './navegador-orden.js';
import { medidasSugerencias } from './navegador-sugerencias.js';

// El mismo tope que el visor (`MAX_PESTANAS` en visor/src/navegador.rs): aquí se avisa antes de pedir; el visor es quien lo garantiza.
const MAX_PESTANAS = 30;
const disponible = () => puente.disponible('navegador');
// Fuera del visor de SOLH no hay páginas: el mensaje no va a ningún lado.
const enviar = mensaje => puente.enviar('navegador', mensaje);
const sinEsquema = url => url.replace(/^https?:\/\//, '').replace(/\/$/, '');

// Puede haber varias ventanas y el visor es uno solo: los ids no se repiten entre ellas y de las descargas avisa una sola.
let siguienteVentana = 0, siguientePestana = 0;
const abiertas = new Set();

export function montar(contenedor, opciones = {}, senal) {
  const ventana = 'n' + (++siguienteVentana);
  abiertas.add(ventana);
  // `sinVer`: hay descargas nuevas desde la última vez que se abrió el panel (el botón queda resaltado).
  const favoritos = favoritosDe();
  let listaFavoritos = favoritos.listar();
  const E = { pestanas: [], activa: null, descargas: [], sinVer: false, permisos: [] };
  const activa = () => E.pestanas.find(p => p.id === E.activa) ?? null;
  const nuevaPestana = id => ({ id, url: '', urlConfirmada: null, titulo: '', cargando: true, progreso: 0, atras: false, adelante: false, medios: false, dispositivo: '' });

  // ---------------------------------------------------------------- estructura
  const boton = (icono, nombre, onclick, clase = '') => h('button', { type: 'button', class: ('fm-btn ' + clase).trim(), 'aria-label': nombre, title: nombre, onclick }, ico(icono));
  const pestanas = h('div', { class: 'ed-tabs nv-tabs', role: 'tablist', 'aria-label': 'Pestañas del navegador' });
  const ordenPestanas = conectarOrdenPestanas(pestanas, {
    pestanas: () => E.pestanas,
    alTerminar: () => pintarPestanas(),
  });
  // Las pestañas se recorren con flechas, como en el Editor, sin reservar altura para una barra de desplazamiento horizontal.
  const flecha = (icono, nombre, sentido) => h('button', { type: 'button', class: 'ed-tabs-flecha', 'aria-label': nombre, title: nombre,
    onclick: () => pestanas.scrollBy({ left: sentido * Math.max(120, pestanas.clientWidth * .7), behavior: 'auto' }) }, ico(icono));
  const flechaAnterior = flecha('atras', 'Ver pestañas anteriores', -1), flechaSiguiente = flecha('adelante', 'Ver pestañas siguientes', 1);
  const actualizarFlechas = () => {
    flechaAnterior.disabled = pestanas.scrollLeft <= 1;
    flechaSiguiente.disabled = pestanas.scrollLeft + pestanas.clientWidth >= pestanas.scrollWidth - 1;
  };
  pestanas.addEventListener('scroll', actualizarFlechas, { signal: senal });
  const medidaPestanas = new ResizeObserver(actualizarFlechas), cambiosPestanas = new MutationObserver(actualizarFlechas);
  medidaPestanas.observe(pestanas);
  cambiosPestanas.observe(pestanas, { childList: true, subtree: true, characterData: true });
  senal?.addEventListener('abort', () => { medidaPestanas.disconnect(); cambiosPestanas.disconnect(); }, { once: true });
  actualizarFlechas();
  const bNueva = boton('mas', 'Nueva pestaña (Ctrl+T)', () => abrirPestana(), 'nv-nueva');
  const bPrivada = boton('incognito', 'Nueva pestaña de incógnito', () => abrirPestana(null, { privada: true }), 'nv-nueva nv-privada');
  const bAtras = boton('atras', 'Atrás (Alt+Izquierda)', () => hacer('atras'));
  const bAdelante = boton('adelante', 'Adelante (Alt+Derecha)', () => hacer('adelante'));
  const bRecargar = boton('actualizar', 'Recargar (F5)', () => hacer(activa()?.cargando ? 'detener' : 'recargar'));
  const sugerencias = h('div', { class: 'nv-sugerencias', id: 'nv-historial-' + Math.random().toString(36).slice(2), role: 'listbox', 'aria-label': 'Historial de navegación', hidden: true });
  const direccion = h('input', { class: 'campo nv-direccion', type: 'text', 'aria-label': 'Dirección o búsqueda', placeholder: 'Buscá en DuckDuckGo o escribí una dirección',
    autocomplete: 'off', spellcheck: 'false', role: 'combobox', 'aria-autocomplete': 'list', 'aria-controls': sugerencias.id, 'aria-expanded': 'false' });
  const progreso = h('div', { class: 'nv-progreso', 'aria-hidden': 'true' });
  const bFavorito = boton('estrella', 'Guardar esta página en favoritos', alternarFavorito, 'nv-favorito');
  // Cámara y micrófono del sitio: permitidos quedan recordados en el perfil (la página los lee como concedidos); el visor recarga la pestaña al cambiarlo.
  // Dos iconos (cámara y micrófono) en vez del texto; el nombre accesible y el título dicen lo mismo.
  const bMedios = boton('captura', 'Permitir cámara y micrófono en este sitio', alternarMedios, 'nv-medios');
  bMedios.append(ico('microfono'));
  const bFavoritos = boton('lista', 'Favoritos', alternarFavoritos, 'nv-ver-favoritos');
  bFavoritos.setAttribute('aria-expanded', 'false');
  bFavoritos.setAttribute('aria-controls', 'nv-lista-favoritos-' + ventana);
  const bDescargas = boton('descargas', 'Descargas', () => alternarDescargas());
  bDescargas.setAttribute('aria-pressed', 'false');
  const barra = h('nav', { class: 'nv-barra', 'aria-label': 'Barra del navegador' }, bAtras, bAdelante, bRecargar,
    h('div', { class: 'nv-campo' }, direccion, progreso), bMedios, bFavorito, bFavoritos, bDescargas);
  const avisoError = h('div', { class: 'nv-error', role: 'alert', hidden: true });
  // Pedido de cámara o micrófono de la página: va arriba del hueco (no encima), porque la página se dibuja sobre todo el shell. Si se permite, queda recordado
  // para el sitio (se quita con el botón de la cámara de la barra).
  const avisoPermiso = h('div', { class: 'nv-permiso', role: 'alert', hidden: true });
  const hueco = h('div', { class: 'nv-hueco' }, disponible() ? null : h('small', { texto: 'Las páginas del navegador solo se ven en el escritorio de SOLH.' }));
  const vacio = h('div', { class: 'nv-vacio', hidden: true }, ico('browser'), h('p', { texto: 'No hay pestañas abiertas.' }),
    h('button', { type: 'button', class: 'boton-chico', texto: 'Nueva pestaña', onclick: () => abrirPestana() }));
  // El panel de descargas es un popover: mientras está abierto, la página (que se dibuja encima de todo el shell) se esconde sola (ver ENCIMA en webapp.js).
  const panelDescargas = h('section', { class: 'nv-descargas', popover: 'auto', 'aria-label': 'Descargas' });
  panelDescargas.addEventListener('toggle', e => {
    bDescargas.setAttribute('aria-pressed', String(e.newState === 'open'));
    if (e.newState === 'open') { E.sinVer = false; pintarDescargas(); }
  });
  const panelFavoritos = h('section', { class: 'nv-descargas nv-lista-favoritos', id: 'nv-lista-favoritos-' + ventana, tabindex: '-1', popover: 'auto', 'aria-label': 'Favoritos' });
  panelFavoritos.addEventListener('toggle', e => bFavoritos.setAttribute('aria-expanded', String(e.newState === 'open')));
  const area = h('div', { class: 'nv-area' }, hueco, vacio);
  const escena = h('div', { class: 'nv-escena' }, area);
  // Device view, as in the Editor's Vista web: each tab remembers its device; the page is drawn inside the frame and zoomed like it (`escala`).
  const simulador = crearSimulador({
    area, hueco,
    alElegir: id => {
      const p = activa();
      if (!p) return;
      p.dispositivo = id;
      pintarDispositivo();
    },
    alAjustar: () => { controlesDispositivo.ajustar(); vista.reiniciar(); },
    alRotar: () => {
      const p = activa();
      if (!p) return;
      p.rotado = !p.rotado;
      pintarDispositivo();
    },
    // «Página completa» captures the whole page into Descargas (the visor reports it as a download).
    capturarPagina: () => hacer('captura'),
    // Errors go to the bar's warning; a saved photo or video, to a desktop notification. Progress messages are not shown (the button shows the state).
    avisar: (texto, tipo) => {
      if (tipo === 'error') { error(texto); return; }
      if (tipo !== 'ok') return;
      api('/api/notificaciones/notificar', { metodo: 'POST', json: { app: 'Navegador', titulo: 'Navegador', cuerpo: texto } })
        .catch(e => console.error('No se pudo notificar la foto o el vídeo del Navegador:', e));
    },
    claseBoton: 'fm-btn',
  });
  barra.insertBefore(simulador.control, bMedios);
  barra.insertBefore(simulador.ancho, simulador.control);
  const controlesDispositivo = crearBarraDispositivo({ escena, area, barra,
    rotar: simulador.rotar, foto: simulador.foto, grabar: simulador.grabar, medios: bMedios, descargas: bDescargas });
  contenedor.replaceChildren(h('div', { class: 'nv' }, h('div', { class: 'nv-cabecera' }, flechaAnterior, pestanas, flechaSiguiente, bNueva, bPrivada), barra, sugerencias, avisoError, avisoPermiso, escena), panelDescargas, panelFavoritos);
  const tituloVentana = contenedor.closest('section.app')?.querySelector('.ventana-titulo');

  // La vista de la pestaña elegida sigue al hueco (mover, tapar, minimizar…). Sin pestaña elegida, no se muestra ninguna.
  const vista = vigilar(hueco, 'navegador', {
    enfocar: false,
    datos: () => ({ pestana: E.activa, escala: simulador.escala }),
    enviar: m => enviar(m.orden === 'mostrar' && E.activa ? { ...m, ventana } : { orden: 'ocultar', ventana }),
  });

  let temporizadorError = 0;
  function error(mensaje) {
    avisoError.textContent = mensaje; avisoError.hidden = false;
    clearTimeout(temporizadorError); temporizadorError = setTimeout(() => { avisoError.hidden = true; }, 7000);
  }

  // ---------------------------------------------------------------- pintar
  const nombre = p => p.titulo || (p.url && p.url !== 'about:blank' ? sinEsquema(p.url) : 'Nueva pestaña');
  function iconoSitio(icono) {
    const respaldo = () => h('span', { class: 'nv-favicon', 'aria-hidden': 'true' }, ico('browser'));
    if (!iconoValido(icono)) return respaldo();
    const img = h('img', { class: 'nv-favicon', src: icono, alt: '', draggable: 'false' });
    img.addEventListener('error', () => img.replaceWith(respaldo()), { once: true });
    return img;
  }
  function pintarPestanas() {
    // Keep the dragged DOM node alive while native page status updates arrive.
    if (ordenPestanas.enCurso) return;
    pestanas.replaceChildren(...E.pestanas.map(p => {
      const sel = p.id === E.activa;
      const t = h('div', { class: 'ed-tab nv-tab' + (sel ? ' activa' : '') + (p.cargando ? ' cargando' : '') + (p.privada ? ' nv-privada' : ''), role: 'tab', draggable: 'true', 'data-pestana': p.id, 'aria-selected': String(sel), tabindex: sel ? '0' : '-1', title: (p.privada ? 'Incógnito: ' : '') + (p.url || nombre(p)) },
        h('span', { class: 'nv-carga', 'aria-hidden': 'true' }), p.privada ? h('span', { class: 'nv-favicon', 'aria-label': 'Incógnito' }, ico('incognito')) : iconoSitio(p.favicon), h('span', { class: 'ed-tab-nombre', texto: nombre(p) }),
        h('button', { type: 'button', class: 'ed-tab-x', 'aria-label': `Cerrar ${nombre(p)}`, tabindex: '-1', onclick: ev => { ev.stopPropagation(); cerrarPestana(p.id); } }, ico('cerrar')));
      t.addEventListener('click', () => elegir(p.id));
      t.addEventListener('auxclick', ev => { if (ev.button === 1) { ev.preventDefault(); cerrarPestana(p.id); } });
      return t;
    }));
    pestanas.querySelector('.activa')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }
  function pintarBarra() {
    const p = activa();
    pintarEstrella();
    pintarMedios();
    bAtras.disabled = !p?.atras; bAdelante.disabled = !p?.adelante; bRecargar.disabled = !p;
    const cargando = Boolean(p?.cargando);
    cambiarIco(bRecargar.firstElementChild, cargando ? 'cerrar' : 'actualizar');
    bRecargar.title = cargando ? 'Detener la carga' : 'Recargar (F5)';
    bRecargar.setAttribute('aria-label', bRecargar.title);
    if (document.activeElement !== direccion) direccion.value = p?.url && p.url !== 'about:blank' ? p.url : '';
    progreso.style.setProperty('--nv-progreso', cargando ? String(Math.max(0.05, p.progreso ?? 0)) : '0');
    progreso.classList.toggle('activo', cargando);
    vacio.hidden = E.pestanas.length > 0;
    hueco.hidden = !vacio.hidden;
    if (tituloVentana) tituloVentana.textContent = p ? `${nombre(p)} — Navegador` : 'Navegador';
  }
  const pintar = () => { pintarPestanas(); pintarBarra(); pintarPermiso(); };
  /** Shows the active tab's device frame (or none) and moves the page to the gap again. */
  function pintarDispositivo() {
    const mostrando = simulador.poner(activa()?.dispositivo ?? '', activa()?.rotado);
    controlesDispositivo.actualizar(mostrando);
    vista.reiniciar();
  }

  // Se muestra el primer pedido pendiente de la pestaña elegida; los de otras pestañas esperan a que se las elija.
  function pintarPermiso() {
    E.permisos = E.permisos.filter(q => E.pestanas.some(p => p.id === q.pestana));
    const q = E.permisos.find(x => x.pestana === E.activa);
    avisoPermiso.hidden = !q;
    if (!q) { avisoPermiso.replaceChildren(); return; }
    const que = q.camara && q.microfono ? 'la cámara y el micrófono' : q.camara ? 'la cámara' : 'el micrófono';
    const responder = permitir => {
      E.permisos = E.permisos.filter(x => x !== q);
      enviar({ orden: 'permiso-medios', pedido: q.pedido, permitir });
      pintarPermiso();
    };
    avisoPermiso.replaceChildren(h('span', { class: 'nv-permiso-texto', texto: `${q.origen} quiere usar ${que}.` }),
      h('button', { type: 'button', class: 'boton-chico', texto: 'Permitir', onclick: () => responder(true) }),
      h('button', { type: 'button', class: 'boton-chico', texto: 'Bloquear', onclick: () => responder(false) }));
  }

  function pintarMedios() {
    const p = activa();
    const web = Boolean(p && /^https?:\/\//i.test(p.url));
    const permitido = web && p.medios;
    const etiqueta = permitido ? 'Quitar el permiso de cámara y micrófono a este sitio' : 'Permitir cámara y micrófono en este sitio';
    bMedios.disabled = !web;
    bMedios.classList.toggle('nv-activo', permitido);
    bMedios.setAttribute('aria-pressed', String(permitido));
    bMedios.setAttribute('aria-label', etiqueta);
    bMedios.title = etiqueta;
  }
  function alternarMedios() {
    const p = activa();
    if (p && /^https?:\/\//i.test(p.url)) enviar({ orden: 'permiso-sitio', pestana: p.id, permitir: !p.medios });
  }

  // Los favoritos son comunes a todas las ventanas: quien los cambia lo avisa y cada una vuelve a leerlos.
  const avisarFavoritos = () => document.dispatchEvent(new CustomEvent('solh:favoritos'));
  document.addEventListener('solh:favoritos', () => { listaFavoritos = favoritos.listar(); pintarEstrella(); }, { signal: senal });
  function pintarEstrella() {
    const url = activa()?.urlConfirmada;
    const marcado = Boolean(url && listaFavoritos.some(f => f.url === url));
    const etiqueta = marcado ? 'Quitar esta página de favoritos' : 'Guardar esta página en favoritos';
    bFavorito.disabled = !url;
    bFavorito.classList.toggle('nv-activo', marcado);
    bFavorito.setAttribute('aria-pressed', String(marcado));
    bFavorito.setAttribute('aria-label', etiqueta);
    bFavorito.title = etiqueta;
  }
  function alternarFavorito() {
    const p = activa();
    if (!p?.urlConfirmada) return;
    const ok = bFavorito.getAttribute('aria-pressed') === 'true'
      ? favoritos.quitar(p.urlConfirmada) : favoritos.agregar(p.urlConfirmada, nombre(p), p.favicon);
    if (!ok) error('No se pudieron actualizar los favoritos.');
    avisarFavoritos();
    if (panelFavoritos.matches(':popover-open')) pintarFavoritos();
  }
  const carpetasAbiertas = new Set();
  // Aplica un cambio a los favoritos, avisa a las demás ventanas y vuelve a pintar la lista.
  function cambiarFavoritos(ok) {
    if (!ok) error('No se pudieron actualizar los favoritos.');
    avisarFavoritos();
    pintarFavoritos();
  }
  conectarArrastreFavoritos(panelFavoritos, { favoritos, alSoltar: cambiarFavoritos });
  function pintarFavoritos() {
    listaFavoritos = favoritos.listar(); // otra ventana del Navegador pudo cambiarlos
    const enfocarPrimero = () => (panelFavoritos.querySelector('.nv-abrir-favorito') ?? panelFavoritos).focus();
    const fila = ({ url, titulo, icono, carpeta }) => h('div', { class: 'nv-fila-favorito', draggable: 'true', 'data-url': url, 'data-carpeta': carpeta ?? '' },
      h('button', { type: 'button', class: 'boton-chico nv-abrir-favorito', title: url, onclick: () => {
        panelFavoritos.hidePopover();
        ir(url);
      } }, iconoSitio(icono), h('span', { class: 'nv-favorito-titulo', texto: titulo })),
      boton('cerrar', `Quitar ${titulo} de favoritos`, () => {
        cambiarFavoritos(favoritos.quitar(url));
        enfocarPrimero();
      }, 'nv-quitar-favorito'));
    // Las carpetas empiezan cerradas; los favoritos sin carpeta quedan debajo.
    const carpeta = nombre => {
      const dentro = listaFavoritos.filter(f => f.carpeta === nombre);
      const nodo = h('details', { class: 'nv-carpeta-fav', 'data-carpeta': nombre },
        h('summary', { draggable: 'true' }, ico('carpeta'), h('span', { class: 'nv-favorito-titulo', texto: nombre }), h('small', { texto: String(dentro.length) }),
          boton('cerrar', `Borrar la carpeta ${nombre} (sus favoritos quedan sueltos)`, e => {
            e.preventDefault(); // dentro de <summary>: que no abra ni cierre la carpeta
            carpetasAbiertas.delete(nombre);
            cambiarFavoritos(favoritos.quitarCarpeta(nombre));
            enfocarPrimero();
          }, 'nv-quitar-carpeta')),
        ...(dentro.length ? dentro.map(fila) : [h('p', { class: 'nv-vacio-texto', texto: 'Arrastrá favoritos acá.' })]));
      nodo.open = carpetasAbiertas.has(nombre);
      nodo.addEventListener('toggle', () => { if (nodo.open) carpetasAbiertas.add(nombre); else carpetasAbiertas.delete(nombre); });
      return nodo;
    };
    const contenido = [...favoritos.carpetas().map(carpeta), ...listaFavoritos.filter(f => !f.carpeta).map(fila)];
    const campo = h('input', { class: 'campo nv-carpeta-campo', type: 'text', maxlength: '40', 'aria-label': 'Nombre de la carpeta nueva', placeholder: 'Nombre de la carpeta', autocomplete: 'off' });
    const editor = h('div', { class: 'nv-carpeta-editor', hidden: true }, campo, boton('ok-marca', 'Crear la carpeta', () => crear(), 'nv-carpeta-aceptar'));
    function crear() {
      if (!campo.value.trim()) { campo.focus(); return; }
      cambiarFavoritos(favoritos.crearCarpeta(campo.value));
      panelFavoritos.querySelector('.nv-crear-carpeta').focus();
    }
    campo.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); crear(); } });
    const bCarpeta = boton('carpeta', 'Crear carpeta', () => { editor.hidden = !editor.hidden; if (!editor.hidden) campo.focus(); }, 'nv-crear-carpeta');
    panelFavoritos.replaceChildren(h('header', { class: 'nv-descargas-cab' }, h('strong', { texto: 'Favoritos' }), bCarpeta), editor,
      ...(contenido.length ? contenido : [h('p', { class: 'nv-vacio-texto', texto: 'Todavía no hay favoritos.' })]),
      h('p', { class: 'nv-soltar-fuera', texto: 'Soltá acá para sacarlo de la carpeta' }));
  }
  function alternarFavoritos() {
    if (panelFavoritos.matches(':popover-open')) { panelFavoritos.hidePopover(); return; }
    const r = bFavoritos.getBoundingClientRect();
    panelFavoritos.style.top = `${Math.round(r.bottom + 6)}px`;
    panelFavoritos.style.left = `${Math.round(Math.max(8, r.right - 340))}px`;
    pintarFavoritos();
    panelFavoritos.showPopover();
    (panelFavoritos.querySelector('.nv-abrir-favorito') ?? panelFavoritos).focus();
  }

  function pintarDescargas() {
    const enCurso = E.descargas.filter(d => d.estado === 'en curso');
    bDescargas.classList.toggle('nv-activo', E.sinVer || enCurso.length > 0);
    // Mientras descarga, el botón muestra el avance (una barra debajo del icono) y cuántas van; sin tamaño conocido, la barra se mueve sola.
    const total = enCurso.reduce((t, d) => t + d.total, 0);
    const conTotal = enCurso.length > 0 && enCurso.every(d => d.total > 0);
    bDescargas.classList.toggle('nv-descargando', enCurso.length > 0);
    bDescargas.classList.toggle('nv-indefinido', enCurso.length > 0 && !conTotal);
    bDescargas.style.setProperty('--nv-descarga', conTotal ? String(Math.min(1, enCurso.reduce((t, d) => t + d.recibidos, 0) / total)) : '0');
    if (enCurso.length > 1) bDescargas.dataset.cuenta = String(enCurso.length); else delete bDescargas.dataset.cuenta;
    const titulo = enCurso.length ? `Descargas: ${enCurso.length === 1 ? enCurso[0].nombre : enCurso.length + ' en curso'}` : 'Descargas';
    bDescargas.title = titulo;
    bDescargas.setAttribute('aria-label', titulo);
    if (!panelDescargas.matches(':popover-open')) return;
    const fila = d => {
      const pct = d.total > 0 ? Math.min(100, Math.round(d.recibidos * 100 / d.total)) : null;
      const detalle = d.estado === 'en curso'
        ? (pct !== null ? `${pct} % · ${bytes(d.recibidos)} de ${bytes(d.total)}` : bytes(d.recibidos))
        : d.estado === 'terminada' ? `Guardada · ${bytes(d.recibidos)}` : d.estado === 'cancelada' ? 'Cancelada' : `Falló${d.error ? ': ' + d.error : ''}`;
      return h('article', { class: 'nv-descarga' + (d.estado === 'fallida' ? ' fallida' : '') }, h('strong', { texto: d.nombre }), h('p', { texto: detalle }),
        d.estado === 'en curso' ? h('progress', { 'aria-label': `Progreso de ${d.nombre}`, max: d.total > 0 ? d.total : null, value: d.total > 0 ? Math.min(d.recibidos, d.total) : null }) : null,
        d.estado === 'en curso' ? h('button', { type: 'button', class: 'boton-chico', texto: 'Cancelar', onclick: () => enviar({ orden: 'cancelar-descarga', id: d.id }) }) : null,
        d.estado === 'terminada' && d.carpeta ? h('button', { type: 'button', class: 'boton-chico', texto: 'Mostrar en la carpeta', onclick: () => ubicar(d) }) : null);
    };
    panelDescargas.replaceChildren(h('header', { class: 'nv-descargas-cab' }, h('strong', { texto: 'Descargas' })),
      ...(E.descargas.length ? E.descargas.map(fila) : [h('p', { class: 'nv-vacio-texto', texto: 'Todavía no hay descargas.' })]));
  }
  function notificarDescarga(d) {
    const titulo = (d.captura
      ? { terminada: 'Captura guardada', fallida: 'No se pudo guardar la captura' }
      : { terminada: 'Descarga completada', fallida: 'No se pudo completar la descarga' })[d.estado];
    if (!titulo) return;
    const detalle = d.estado === 'terminada' ? d.carpeta : d.error;
    const recorte = d.recortada ? 'La página era más alta que el límite (16.384 px): se recortó.' : '';
    api('/api/notificaciones/notificar', { metodo: 'POST', json: { app: 'Navegador', titulo, cuerpo: [d.nombre, detalle, recorte].filter(Boolean).join('\n'),
      carpeta_descarga: d.estado === 'terminada' ? d.carpeta : undefined } })
      .catch(error => console.error('No se pudo notificar la descarga del Navegador:', error));
  }
  function ubicar(d) {
    panelDescargas.hidePopover();
    document.dispatchEvent(new CustomEvent('solh:ubicar-archivos', { detail: d.carpeta }));
  }
  function alternarDescargas() {
    if (panelDescargas.matches(':popover-open')) { panelDescargas.hidePopover(); return; }
    const r = bDescargas.getBoundingClientRect();
    panelDescargas.style.top = `${Math.round(r.bottom + 6)}px`;
    panelDescargas.style.left = `${Math.round(Math.max(8, r.right - 340))}px`;
    panelDescargas.showPopover();
  }

  // ---------------------------------------------------------------- pestañas
  function abrirPestana(url = null, { enfocarDireccion = !url, privada = false } = {}) {
    if (!disponible()) { error('Las páginas del navegador solo se ven en el escritorio de SOLH.'); return null; }
    if (E.pestanas.length >= MAX_PESTANAS) { error(`Se pueden tener ${MAX_PESTANAS} pestañas abiertas a la vez. Cerrá alguna para abrir otra.`); return null; }
    const p = { ...nuevaPestana('s' + (++siguientePestana)), url: url ?? '', privada };
    E.pestanas.push(p);
    enviar({ orden: 'abrir', pestana: p.id, url, ...(privada ? { privada } : {}) });
    elegir(p.id, { enfocar: !enfocarDireccion });
    if (enfocarDireccion) { direccion.focus(); direccion.select(); }
    return p;
  }
  function elegir(id, { enfocar = true } = {}) {
    if (!E.pestanas.some(p => p.id === id)) return;
    E.activa = id;
    pintarSugerencias();
    pintar();
    pintarDispositivo();
    if (enfocar) enviar({ orden: 'enfocar', pestana: id });
  }
  function quitar(id) {
    const i = E.pestanas.findIndex(p => p.id === id);
    if (i < 0) return;
    E.pestanas.splice(i, 1);
    if (E.activa === id) {
      const otra = E.pestanas[Math.min(i, E.pestanas.length - 1)];
      E.activa = null;
      if (otra) elegir(otra.id); else { pintar(); pintarDispositivo(); }
    } else pintar();
    // Como en cualquier navegador: cerrar la última pestaña cierra la ventana.
    if (!E.pestanas.length) opciones.alVaciar?.();
  }
  function cerrarPestana(id) {
    if (!id) return;
    enviar({ orden: 'cerrar', pestana: id });
    quitar(id);
  }
  function mover(paso) {
    if (E.pestanas.length < 2) return;
    const i = E.pestanas.findIndex(p => p.id === E.activa);
    elegir(E.pestanas[(i + paso + E.pestanas.length) % E.pestanas.length].id);
  }
  function hacer(orden) {
    const p = activa();
    if (p) enviar({ orden, pestana: p.id });
  }
  function ir(texto) {
    if (!texto.trim()) return;
    const p = activa() ?? abrirPestana(null, { enfocarDireccion: false });
    if (!p) return;
    p.urlConfirmada = null;
    pintarEstrella();
    p.url = texto; // hasta que el visor diga la dirección real
    enviar({ orden: 'ir', pestana: p.id, texto });
  }

  // ---------------------------------------------------------------- barra de direcciones
  let historial = [], coincidencias = [], seleccion = -1, buscando = false, versionSugerencias = 0;
  const nativa = disponible();
  if (nativa) { sugerencias.style.opacity = '0'; sugerencias.style.pointerEvents = 'none'; }
  function sincronizarSugerencias() {
    const raiz = contenedor.querySelector('.nv');
    const limite = raiz.getBoundingClientRect();
    const medidas = !sugerencias.hidden && ventanaSugerencias?.classList.contains('ventana-en-foco') && medidasSugerencias(direccion.getBoundingClientRect(), limite, coincidencias.length);
    if (medidas) {
      sugerencias.style.left = `${medidas.x - limite.left}px`;
      sugerencias.style.top = `${medidas.y - limite.top}px`;
      sugerencias.style.width = `${medidas.ancho}px`;
      sugerencias.style.maxHeight = `${medidas.alto}px`;
    }
    if (!nativa || !E.activa) return;
    const estilo = getComputedStyle(sugerencias);
    const color = (valor, defecto) => {
      const numeros = valor.match(/[\d.]+/g)?.map(Number);
      return numeros?.length >= 3 ? (0xff000000 | (numeros[0] << 16) | (numeros[1] << 8) | numeros[2]) >>> 0 : defecto;
    };
    const fondo = color(estilo.backgroundColor, 0xff202835);
    const texto = color(estilo.color, 0xffedf2f8);
    const resalte = (0xff000000 | [16, 8, 0].reduce((n, b) => n | (Math.round(((fondo >>> b) & 255) * .8 + ((texto >>> b) & 255) * .2) << b), 0)) >>> 0;
    enviar({ orden: 'sugerencias', pestana: E.activa, version: ++versionSugerencias,
      ...(medidas || { x: 0, y: 0, ancho: 50, alto: 24 }),
      entradas: medidas ? coincidencias : [], seleccion: medidas ? seleccion : -1,
      fondo, texto, resalte,
    });
  }
  const tamanosSugerencias = new ResizeObserver(() => { if (!sugerencias.hidden) sincronizarSugerencias(); });
  tamanosSugerencias.observe(direccion);
  const movimientoSugerencias = new MutationObserver(() => { if (!sugerencias.hidden) sincronizarSugerencias(); });
  const ventanaSugerencias = contenedor.closest('section.app');
  if (ventanaSugerencias) movimientoSugerencias.observe(ventanaSugerencias, { attributes: true, attributeFilter: ['style', 'class'] });
  addEventListener('resize', () => { if (!sugerencias.hidden) sincronizarSugerencias(); }, { signal: senal });
  function seleccionarSugerencia(indice, sincronizar = true) {
    sugerencias.children[seleccion]?.setAttribute('aria-selected', 'false');
    seleccion = indice;
    const fila = sugerencias.children[indice];
    if (fila) {
      fila.setAttribute('aria-selected', 'true');
      direccion.setAttribute('aria-activedescendant', fila.id);
      fila.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    } else direccion.removeAttribute('aria-activedescendant');
    if (sincronizar) sincronizarSugerencias();
  }
  function pintarSugerencias(buscar = false) {
    buscando = buscar;
    const texto = buscar && document.activeElement === direccion ? direccion.value.trim().toLowerCase() : '';
    coincidencias = texto ? historial.filter(url => url.toLowerCase().includes(texto)).slice(0, 5) : [];
    seleccionarSugerencia(-1, false);
    sugerencias.replaceChildren(...coincidencias.map((url, i) => {
      let dominio = '', ruta = '';
      try {
        const destino = new URL(url);
        dominio = destino.host;
        ruta = destino.pathname + destino.search + destino.hash;
      } catch { /* Mostrar la entrada sin analizar. */ }
      return h('div', {
        id: `${sugerencias.id}-${i}`, role: 'option', 'aria-selected': 'false', 'aria-label': dominio ? dominio + ruta : url,
        onmousedown: ev => ev.preventDefault(),
        onclick: () => navegarDesdeBarra(url, true),
      },
      h('span', { class: 'nv-sugerencia-icono', 'aria-hidden': 'true' }, ico('browser')),
      h('span', { class: 'nv-sugerencia-texto' },
        h('span', { class: 'nv-sugerencia-dominio', texto: dominio || url }),
        dominio ? h('span', { class: 'nv-sugerencia-url', texto: ruta }) : null));
    }));
    sugerencias.hidden = !coincidencias.length;
    direccion.setAttribute('aria-expanded', String(!sugerencias.hidden));
    sincronizarSugerencias();
  }
  function navegarDesdeBarra(texto, desdeHistorial = false) {
    pintarSugerencias();
    if (desdeHistorial) direccion.value = texto;
    ir(texto);
    // Al confirmar una sugerencia termina la edición; el visor puede actualizar la barra si hay una redirección.
    if (desdeHistorial) direccion.blur();
  }
  direccion.addEventListener('keydown', ev => {
    if (ev.isComposing) return;
    if (ev.key === 'Enter') {
      ev.preventDefault();
      const sugerida = coincidencias[seleccion];
      navegarDesdeBarra(sugerida ?? direccion.value, sugerida !== undefined);
    } else if (!sugerencias.hidden && !ev.altKey && (ev.key === 'ArrowDown' || ev.key === 'ArrowUp')) {
      ev.preventDefault();
      const indice = ev.key === 'ArrowDown' ? Math.min(seleccion + 1, coincidencias.length - 1)
        : seleccion < 0 ? coincidencias.length - 1 : seleccion - 1;
      seleccionarSugerencia(indice);
    } else if (ev.key === 'Escape') {
      ev.preventDefault(); ev.stopPropagation();
      if (!sugerencias.hidden) { pintarSugerencias(); return; }
      direccion.blur(); pintarBarra();
      if (E.activa) enviar({ orden: 'enfocar', pestana: E.activa });
    }
  });
  direccion.addEventListener('focus', () => { direccion.select(); enviar({ orden: 'historial' }); });
  direccion.addEventListener('input', () => pintarSugerencias(true));
  // Con la lista nativa, pulsarla quita el foco a la dirección: si se cerrara al instante, el clic no llegaría a la sugerencia.
  let cierreBlur = 0;
  direccion.addEventListener('focus', () => clearTimeout(cierreBlur));
  direccion.addEventListener('blur', () => {
    const cerrar = () => { pintarSugerencias(); pintarBarra(); };
    clearTimeout(cierreBlur);
    if (nativa && !sugerencias.hidden) cierreBlur = setTimeout(cerrar, 400);
    else cerrar();
  });

  // Atajos mientras el teclado está en el shell (barra, pestañas). Dentro de la página los atiende el visor y avisa con `atajo`.
  contenedor.addEventListener('keydown', ev => {
    const ctrl = ev.ctrlKey || ev.metaKey, k = ev.key.toLowerCase();
    let hecho = true;
    if (ctrl && !ev.shiftKey && k === 't') abrirPestana();
    else if (ctrl && !ev.shiftKey && k === 'w') cerrarPestana(E.activa);
    else if ((ctrl && k === 'l') || ev.key === 'F6') { direccion.focus(); direccion.select(); }
    else if (ctrl && ev.key === 'Tab') mover(ev.shiftKey ? -1 : 1);
    else if (ctrl && ev.key === 'PageDown') mover(1);
    else if (ctrl && ev.key === 'PageUp') mover(-1);
    else if (ev.key === 'F12' || (ctrl && ev.shiftKey && k === 'i')) hacer('inspector');
    else if (ev.key === 'F5' || (ctrl && k === 'r')) hacer('recargar');
    else if (ev.altKey && ev.key === 'ArrowLeft' && ev.target !== direccion) hacer('atras');
    else if (ev.altKey && ev.key === 'ArrowRight' && ev.target !== direccion) hacer('adelante');
    else hecho = false;
    if (hecho) { ev.preventDefault(); ev.stopPropagation(); }
  }, { signal: senal });

  // ---------------------------------------------------------------- lo que avisa el visor
  const ATAJOS = {
    nueva: () => abrirPestana(),
    cerrar: () => cerrarPestana(E.activa),
    direccion: () => { direccion.focus(); direccion.select(); },
    siguiente: () => mover(1),
    anterior: () => mover(-1),
  };
  // Un manejador por tipo de aviso del visor (`d`: el detalle; `p`: la pestaña a la que se refiere, si existe). Para un aviso nuevo, se agrega una entrada.
  const AVISOS = {
    estado(d, p) {
      if (!p) return;
      Object.assign(p, {
        favicon: typeof d.favicon === 'string' ? d.favicon : '',
        url: String(d.url ?? ''), urlConfirmada: urlFavorita(d.url), titulo: String(d.titulo ?? ''), cargando: Boolean(d.cargando),
        progreso: Number(d.progreso) || 0, atras: Boolean(d.atras), adelante: Boolean(d.adelante), medios: d.medios === true,
      });
      if (!p.privada && favoritos.ponerIcono(p.urlConfirmada, p.favicon)) {
        avisarFavoritos();
        if (panelFavoritos.matches(':popover-open')) pintarFavoritos();
      }
      if (p.id === E.activa) pintar(); else pintarPestanas();
    },
    // La página abrió una ventana (enlace con target="_blank", window.open con un clic): va en una pestaña nueva al lado de la activa.
    nueva(d, p) {
      const mia = typeof d.origen === 'string' ? E.pestanas.some(x => x.id === d.origen) : abiertas.values().next().value === ventana;
      if (p || !mia || typeof d.pestana !== 'string' || E.pestanas.length >= MAX_PESTANAS) return;
      const i = E.pestanas.findIndex(x => x.id === E.activa);
      E.pestanas.splice(i < 0 ? E.pestanas.length : i + 1, 0, { ...nuevaPestana(d.pestana), privada: d.privada === true });
      elegir(d.pestana);
    },
    cerrada(d, p) {
      if (p && d.motivo) error(String(d.motivo));
      quitar(d.pestana);
    },
    // Clic en la página: la ventana pasa al frente, como al pulsar en cualquier otra parte de ella.
    foco(d, p) {
      if (d.pestana && !p) return;
      pintarSugerencias();
      if (!contenedor.closest('section.app')?.classList.contains('ventana-en-foco')) contenedor.dispatchEvent(new FocusEvent('focusin', { bubbles: true }));
    },
    sugerencia(d, p) {
      if (!p || p.id !== E.activa || d.version !== versionSugerencias || !Number.isInteger(d.indice)) return;
      const url = coincidencias[d.indice];
      if (!sugerencias.hidden && url) navegarDesdeBarra(url, true);
    },
    atajo(d, p) { if ((!d.pestana || p) && Object.hasOwn(ATAJOS, d.atajo)) ATAJOS[d.atajo](); },
    invalida(d, p) {
      if (d.pestana && !p) return;
      error('Escribí una dirección web (http o https) o algo para buscar.');
      if (p && p.id === E.activa) { direccion.focus(); direccion.select(); }
    },
    historial(d) {
      historial = (Array.isArray(d.entradas) ? d.entradas : []).slice(0, 100).filter(u => typeof u === 'string');
      if (buscando) pintarSugerencias(true);
    },
    // La página pide cámara y/o micrófono y el sitio no los tiene permitidos: se pregunta. El visor ya validó que haya al menos uno y nada más (la pantalla nunca).
    'permiso-medios'(d, p) {
      if (!p || !Number.isInteger(d.pedido) || (d.camara !== true && d.microfono !== true)) return;
      E.permisos.push({ pedido: d.pedido, pestana: p.id, origen: String(d.origen ?? '').slice(0, 100), camara: d.camara === true, microfono: d.microfono === true });
      pintarPermiso();
    },
    // El pedido terminó por su cuenta (la pestaña navegó, se cerró o la página lo retiró): se quita el aviso.
    'permiso-medios-fin'(d) {
      E.permisos = E.permisos.filter(q => q.pedido !== d.pedido);
      pintarPermiso();
    },
    descarga(d) {
      const nueva = { id: d.id, nombre: String(d.nombre ?? 'Descarga'), carpeta: typeof d.carpeta === 'string' ? d.carpeta : '', estado: String(d.estado ?? ''),
        error: d.error ? String(d.error) : '', recibidos: Number(d.recibidos) || 0, total: Number(d.total) || 0, captura: d.captura === true, recortada: d.recortada === true };
      const i = E.descargas.findIndex(x => x.id === d.id);
      const previo = i < 0 ? '' : E.descargas[i].estado;
      if (i < 0) {
        E.descargas.unshift(nueva);
        E.descargas.length = Math.min(E.descargas.length, 30);
        // El panel no se abre solo: taparía la página. El botón late una vez y queda resaltado hasta que se lo mire.
        if (!panelDescargas.matches(':popover-open')) E.sinVer = true;
        bDescargas.classList.remove('nv-latido');
        void bDescargas.offsetWidth; // vuelve a empezar la animación si llega otra descarga mientras late
        bDescargas.classList.add('nv-latido');
      } else E.descargas[i] = nueva;
      // Al terminar o fallar, una notificación del escritorio (como las descargas del Editor). La cancelada la pidió el usuario: no se avisa.
      if (nueva.estado !== previo && abiertas.values().next().value === ventana) notificarDescarga(nueva);
      pintarDescargas();
    },
  };
  puente.escuchar('navegador', detalle => {
    const d = detalle ?? {};
    if (!Object.hasOwn(AVISOS, d.tipo)) return;
    AVISOS[d.tipo](d, typeof d.pestana === 'string' ? E.pestanas.find(x => x.id === d.pestana) ?? null : null);
  }, { signal: senal });

  // La primera pestaña se abre después de devolver la ventana: si el navegador se abrió para mostrar una dirección (`abrirUrl`), esa es la primera.
  setTimeout(() => {
    if (E.pestanas.length || senal?.aborted) return;
    const p = abrirPestana(null, { enfocarDireccion: false });
    if (p) p.auto = true;
  }, 0);
  pintar();

  return {
    // El escritorio llama a `mostrar` cada vez que la ventana pasa al frente: el teclado va a la página, salvo que ya esté en la barra o las pestañas.
    mostrar() {
      vista.reiniciar();
      if (E.activa && !contenedor.contains(document.activeElement)) enviar({ orden: 'enfocar', pestana: E.activa });
    },
    /** Abre `url` en una pestaña nueva (enlaces de otras aplicaciones y de otros programas). Sin dirección, solo trae la ventana. */
    abrirUrl(url) {
      // Sin dirección no hay nada más que hacer: la ventana ya está al frente y, si se acaba de abrir, la pestaña de inicio se abre sola.
      if (typeof url !== 'string' || !/^https?:\/\//i.test(url)) return;
      // La pestaña de inicio que se abrió sola y nadie usó se aprovecha (si no, un enlace dejaría dos pestañas al abrir el navegador).
      const inicial = E.pestanas.length === 1 && E.pestanas[0].auto && !E.pestanas[0].atras ? E.pestanas[0] : null;
      if (inicial) { inicial.auto = false; inicial.urlConfirmada = null; inicial.url = url; elegir(inicial.id); enviar({ orden: 'ir', pestana: inicial.id, texto: url }); }
      else abrirPestana(url);
    },
    cerrar() {
      clearTimeout(temporizadorError);
      tamanosSugerencias.disconnect();
      movimientoSugerencias.disconnect();
      simulador.cerrar();
      vista.cerrar();
      abiertas.delete(ventana);
      // Con otra ventana abierta se cierran solo las pestañas de esta.
      if (!abiertas.size) enviar({ orden: 'cerrar-todo' });
      else for (const p of E.pestanas) enviar({ orden: 'cerrar', pestana: p.id });
    },
  };
}
