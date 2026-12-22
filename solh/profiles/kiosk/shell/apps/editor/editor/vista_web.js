// Pestañas «Vista web» del Editor: barra de dirección propia y, por cada solapa, una página en el visor de SOLH (CEF) sobre el hueco del editor. Cada solapa tiene su vista nativa
// (identificada por `tab.id`); solo la de la solapa activa se muestra, las demás siguen vivas y ocultas.

import { h, ico, bytes } from '../../../dom.js';
import { disponible as hayVisor, enviar } from '../../../puente.js';
import { esYoutube, esVideoYoutube, esperarTrabajo } from '../../../descargas_web.js';
import { esSitioEntero } from './actividad.js';
import { crearSimulador } from '../../../dispositivos/simulador.js';

export function crearVistaWeb({ E, activar, pintarTabs, decir, signal, tabs, barraWeb, direccion, mensajeWeb, huecoWeb, dispositivosWeb, vigilar }) {
  let siguienteId = 1;
  const webs = () => E.pestanas.filter(t => t.tipo === 'web');
  /** Hace que cada solapa web revise si debe mostrar u ocultar su vista (cambió la activa, el marco o el tamaño). */
  const reiniciarVistas = () => { for (const t of webs()) t.vista?.reiniciar(); };
  const simulador = crearSimulador({
    area: huecoWeb.parentElement,
    hueco: huecoWeb,
    alElegir: id => {
      const tab = E.activa;
      if (tab?.tipo !== 'web') return;
      tab.dispositivo = id;
      tab.modo = id ? 'dispositivo' : 'escritorio';
      pintarDispositivos();
    },
    alAjustar: reiniciarVistas,
    alRotar: () => {
      const tab = E.activa;
      if (tab?.tipo !== 'web') return;
      tab.rotado = !tab.rotado;
      pintarDispositivos();
    },
    // Captura la página entera (no solo lo que se ve) y la guarda como PNG en Descargas. Con un dispositivo elegido, sale al ancho de ese dispositivo. Al
    // terminar, el visor avisa con una notificación del escritorio.
    capturarPagina: () => {
      const tab = E.activa;
      if (tab?.tipo !== 'web' || !tab.urlActual) return;
      enviar('solh', { app: 'editor-web', instancia: tab.id, orden: 'captura' });
      decir('Capturando la página completa…');
    },
    avisar: decir,
  });
  const ancho = simulador.ancho;
  const botones = new Map([
    ['escritorio', botonModo('escritorio', 'Escritorio', 'monitor')],
  ]);
  dispositivosWeb.append(ancho, simulador.control, simulador.rotar, ...botones.values(), simulador.foto, simulador.grabar);

  // Controles de YouTube: descargar el vídeo o el MP3 que se ve. Cerrar es la X de la solapa. Solo se ven
  // mientras la solapa muestra YouTube; las descargas, solo en una página de vídeo.
  let descargando = false;
  const botonBajar = (modo, icono, nombre) => h('button', {
    type: 'button', class: 'ed-web-bajar', disabled: true, 'aria-label': nombre, title: nombre, onclick: () => descargarYoutube(modo),
  }, h('span', { class: 'ed-web-glifo', 'aria-hidden': 'true' }, ico(icono), ico('descargas')));
  const bajarVideo = botonBajar('video', 'video', 'Descargar vídeo');
  const bajarAudio = botonBajar('audio', 'musica', 'Descargar MP3');
  // Volver a la página anterior de la solapa activa (el visor ignora la orden si no hay historial).
  const atrasWeb = h('button', {
    type: 'button', class: 'ed-web-bajar', 'aria-label': 'Volver a la página anterior', title: 'Volver a la página anterior',
    onclick: () => { const tab = E.activa; if (tab?.tipo === 'web') enviar('solh', { app: 'editor-web', instancia: tab.id, orden: 'atras' }); },
  }, ico('atras'));
  const grupoYoutube = h('div', { class: 'ed-web-youtube', role: 'group', 'aria-label': 'Controles de YouTube', hidden: true },
    atrasWeb, bajarVideo, bajarAudio);
  dispositivosWeb.prepend(grupoYoutube);

  /** La dirección que de verdad muestra la vista (la avisa el visor); mientras no llegue, o si no es web (una página de error), la pedida. */
  const direccionActual = tab => (/^https?:/.test(tab.urlActual ?? '') ? tab.urlActual : tab.url);

  function pintarYoutube() {
    const tab = E.activa;
    const enYoutube = tab?.tipo === 'web' && esYoutube(direccionActual(tab));
    grupoYoutube.hidden = !enYoutube;
    // YouTube, Teams, Outlook y WhatsApp usan toda la ventana: editor.css oculta el lateral y los paneles sin cambiar su estado, así vuelven al salir de la solapa.
    huecoWeb.closest('.ed')?.classList.toggle('ed-solo-sitio', tab?.tipo === 'web' && esSitioEntero(direccionActual(tab)));
    const hayVideo = enYoutube && esVideoYoutube(tab.urlActual);
    for (const boton of [bajarVideo, bajarAudio]) {
      boton.disabled = descargando || !hayVideo;
      boton.title = descargando ? 'Hay una descarga en curso'
        : hayVideo ? boton.getAttribute('aria-label') : 'Abre un vídeo de YouTube para descargarlo';
    }
  }

  async function descargarYoutube(modo) {
    const tab = E.activa;
    if (descargando || tab?.tipo !== 'web' || !esVideoYoutube(tab.urlActual)) return;
    descargando = true;
    pintarYoutube();
    decir(modo === 'audio' ? 'Descargando MP3…' : 'Descargando vídeo…');
    try {
      const r = await esperarTrabajo({ accion: 'descargar-youtube', url: tab.urlActual, modo },
        { signal, alAvance: b => { if (b) decir(`${modo === 'audio' ? 'Descargando MP3' : 'Descargando vídeo'}… ${bytes(b)}`); } });
      if (signal.aborted) return;
      const carpeta = String(r.carpeta ?? '').replace(/^\/home\/[^/]+/, '~');
      decir(`Descarga lista: ${r.salida}${carpeta ? ' · ' + carpeta : ''}`, 'ok');
    } catch (e) {
      if (!signal.aborted) decir('No se pudo completar la descarga: ' + e.message, 'error');
    } finally {
      descargando = false;
      pintarYoutube();
    }
  }

  // El visor avisa de cada cambio de dirección de la vista; la dirección es un dato, nunca código.
  window.addEventListener('solh:webapp-uri', e => {
    if (e.detail?.app !== 'editor-web') return;
    const tab = webs().find(t => t.id === e.detail.instancia);
    if (!tab) return;
    tab.urlActual = typeof e.detail.url === 'string' ? e.detail.url : '';
    if (E.activa === tab) pintarYoutube();
  }, { signal });

  // Descargas de las páginas (por ejemplo «Descargar» en WhatsApp Web): el visor avisa del avance y del final. Las capturas y los avisos de otras apps no son de aquí.
  // Al terminar o fallar, `webapp.js` además lanza la notificación del escritorio.
  window.addEventListener('solh:tewha-descarga', e => {
    const d = e.detail;
    if (d?.app !== 'editor-web' || d.captura) return;
    const nombre = typeof d.nombre === 'string' && d.nombre ? d.nombre : 'archivo';
    if (d.estado === 'en curso') {
      const avance = d.recibidos > 0 ? ` · ${bytes(d.recibidos)}${d.total > 0 ? ` de ${bytes(d.total)}` : ''}` : '';
      decir(`Descargando ${nombre}…${avance}`);
    } else if (d.estado === 'terminada') {
      decir(`Descarga lista: ${nombre}${d.carpeta ? ' · ' + d.carpeta : ''}`, 'ok');
    } else if (d.estado === 'cancelada') {
      decir(`Descarga cancelada: ${nombre}`);
    } else if (d.estado === 'fallida') {
      decir(`No se pudo descargar ${nombre}${d.error ? ': ' + d.error : ''}`, 'error');
    }
  }, { signal });

  const medidas = new ResizeObserver(([entrada]) => {
    const px = Math.round(entrada.contentRect.width);
    ancho.hidden = !px || E.activa?.modo !== 'celular';
    if (!ancho.hidden) ancho.textContent = `${px} px`;
  });

  function botonModo(modo, nombre, icono) {
    return h('button', {
      type: 'button', 'data-modo': modo, 'aria-label': nombre, title: nombre, 'aria-pressed': 'false',
      onclick: () => {
        const tab = E.activa;
        if (tab?.tipo !== 'web' || tab.modo === modo) return;
        tab.modo = modo;
        // Cambiar el hueco deja intacto el contador de cargas. El visor mueve la misma página.
        pintarDispositivos();
      },
    }, ico(icono));
  }

  function pintarDispositivos() {
    const tab = E.activa;
    const visible = tab?.tipo === 'web';
    dispositivosWeb.hidden = !visible;
    pintarYoutube();
    medidas.disconnect();
    ancho.hidden = true;
    if (!visible) return;
    simulador.poner(tab.modo === 'dispositivo' ? tab.dispositivo : '', tab.rotado);
    reiniciarVistas();
    for (const [modo, boton] of botones) boton.setAttribute('aria-pressed', String(tab.modo === modo));
    huecoWeb.classList.toggle('ed-web-celular', tab.modo === 'celular');
    if (tab.modo === 'celular') medidas.observe(huecoWeb);
  }

  /** Cuántas solapas web puede haber a la vez: cada una es un navegador completo (el visor pone el mismo tope). */
  const MAX_WEB = 8;

  /** Crea una solapa web nueva (sin página todavía) o, si ya hay `MAX_WEB`, avisa y devuelve `null`. */
  function nuevaSolapaWeb(nombre) {
    if (webs().length >= MAX_WEB) {
      decir(`Ya hay ${MAX_WEB} solapas web abiertas: cierra alguna para abrir otra.`, 'error');
      return null;
    }
    const id = `w${siguienteId++}`;
    const tab = { tipo: 'web', id, nombre, ruta: `vista-web-${id}`, url: '', carga: 0, modo: 'escritorio' };
    E.pestanas.push(tab);
    mensajeWeb.hidden = true;
    return tab;
  }

  /** «+»: una solapa de Vista web nueva y vacía, con la barra de dirección lista para escribir. */
  function abrirVistaWeb() {
    const tab = nuevaSolapaWeb('Vista web');
    if (tab) editarDireccionWeb(tab);
  }

  /** Abre una solapa de Vista web apuntada a `texto`, una dirección HTTP o HTTPS. Si ya hay una solapa que muestra ese sitio (`yaAhi(dirección actual)`), solo se la trae al
   *  frente: la página no se recarga y, por ejemplo, un video sigue sonando. Cada sitio tiene así su propia solapa. */
  function abrirSitioWeb(texto, yaAhi = () => false) {
    const url = new URL(texto);
    let tab = webs().find(t => t.url && yaAhi(direccionActual(t)));
    const nueva = !tab;
    if (nueva) tab = nuevaSolapaWeb(url.host);
    else tab.editandoDireccion = false;
    if (!tab) return;
    activar(tab);
    // Como en `editarDireccionWeb`: si CodeMirror está cerrando un diálogo, `activar` termina en el siguiente turno.
    setTimeout(() => { if (E.activa === tab && nueva) cargarUrl(tab, url); }, 0);
  }

  function editarDireccionWeb(tab) {
    if (!tab.editandoDireccion) {
      tab.editandoDireccion = true;
      direccion.value = tab.url;
      direccion.setCustomValidity('');
    }
    activar(tab);
    // Si CodeMirror está cerrando un diálogo, activar termina en el siguiente turno.
    setTimeout(() => { if (E.activa === tab) { direccion.focus(); direccion.select(); } }, 0);
  }

  barraWeb.addEventListener('submit', e => {
    e.preventDefault();
    const tab = E.activa;
    const texto = direccion.value.trim();
    if (tab?.tipo !== 'web' || !texto) return;
    const conEsquema = /^[a-z][a-z\d+.-]*:/i.test(texto);
    const conPuerto = /^(?:localhost|[^/:]+\.[^/:]+):\d+(?:[/?#]|$)/i.test(texto);
    // Sin esquema, el equipo propio (localhost, 127.x.x.x, [::1]) va por HTTP: los servidores locales de desarrollo no suelen tener TLS.
    const local = /^(?:localhost|127(?:\.\d{1,3}){3}|\[::1\])(?::\d+)?(?:[/?#]|$)/i.test(texto);
    let url;
    try { url = new URL(conEsquema && !conPuerto ? texto : (local ? 'http://' : 'https://') + texto); } catch { /* se informa abajo */ }
    if (!url || !['http:', 'https:'].includes(url.protocol) || url.username || url.password) {
      direccion.setCustomValidity('Ingresá una dirección HTTP o HTTPS válida.');
      direccion.reportValidity();
      return;
    }
    cargarUrl(tab, url);
  });
  /** Lleva la pestaña de Vista web a `url` (ya validada) y la carga en el visor. Lo usan la barra de dirección y los botones de sitios. */
  function cargarUrl(tab, url) {
    tab.url = url.href;
    tab.urlActual = url.href; // hasta que el visor avise la dirección real
    tab.nombre = url.host;
    plegarDireccionWeb(tab);
    pintarYoutube();
    if (hayVisor('solh')) {
      tab.carga++;
      tab.vista ??= vigilar(huecoWeb, 'editor-web', {
        instancia: tab.id, activa: () => E.activa === tab, soloDerecha: true, enfocar: false, datos: () => ({ url: tab.url, carga: tab.carga, escala: simulador.escala }),
      });
      tab.vista.reiniciar();
    } else {
      mensajeWeb.textContent = 'La vista web está disponible en el visor de SOLH.';
      mensajeWeb.hidden = false;
    }
  }
  function plegarDireccionWeb(tab) {
    tab.editandoDireccion = false;
    pintarTabs();
    tabs.querySelector('[aria-selected="true"]')?.focus();
  }
  barraWeb.addEventListener('keydown', e => {
    if (e.key !== 'Escape' || !E.activa?.url) return;
    e.preventDefault();
    e.stopPropagation();
    plegarDireccionWeb(E.activa);
  });
  direccion.addEventListener('input', () => direccion.setCustomValidity(''));
  return {
    abrirVistaWeb,
    abrirSitioWeb,
    editarDireccionWeb,
    pintarDispositivos,
    /** Al cerrar una solapa web (`cerrar(tab)`) o el Editor (`cerrar()`, todas): suelta la vista del visor. */
    cerrar(tab) {
      for (const t of tab ? [tab] : webs()) { t.vista?.cerrar(); t.vista = null; }
      if (!tab) { simulador.cerrar(); medidas.disconnect(); }
    },
  };
}
