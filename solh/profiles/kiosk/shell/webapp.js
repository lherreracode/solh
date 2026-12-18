// Páginas web dentro del escritorio (Editor, Navegador, Reproductor). El shell dibuja su ventana
// (barra, esquinas, botones, mover y cambiar de tamaño) con el contenido vacío, y el visor (solh-visor, CEF) pone encima de ese hueco una vista propia.
// Aquí solo se calcula dónde está el hueco y se le avisa al visor por el canal `solh` de `puente.js`; el detalle y las garantías están en visor/src/webapps.rs.
//
// La vista nativa se dibuja por encima de la página, así que se oculta cuando algo del shell debería quedar delante de ella: otra ventana encima, un menú o diálogo abierto o una
// notificación. El dock no la oculta: se le recorta el borde de abajo para que no lo tape.
import { api } from './api.js';
import * as puente from './puente.js';
import { SOLTAR_RUTAS, ARRASTRE_SOBRE, ARRASTRE_FIN, bytes } from './dom.js';

// Descargas de las vistas web del visor (hoy, la del Editor): al terminar o fallar, una notificación del escritorio. Mientras están en curso no se muestra nada.
puente.escuchar('tewha-descarga', descarga => {
  if (descarga.estado === 'en curso') return;
  const titulo = (descarga.captura ? {
    terminada: 'Captura guardada',
    fallida: 'No se pudo guardar la captura',
  } : {
    terminada: 'Descarga completada',
    fallida: 'No se pudo completar la descarga',
    cancelada: 'Descarga cancelada',
  })[descarga.estado];
  if (!titulo) return;
  const detalle = descarga.estado === 'terminada' ? descarga.carpeta : descarga.error;
  const recorte = descarga.recortada ? 'La página era más alta que el límite (16.384 px): se recortó.' : '';
  api('/api/notificaciones/notificar', { metodo: 'POST', json: {
    app: 'Editor', titulo, cuerpo: [descarga.nombre, detalle, recorte].filter(Boolean).join('\n'),
    carpeta_descarga: descarga.estado === 'terminada' ? descarga.carpeta : undefined,
  } }).catch(error => console.error('No se pudo notificar la descarga:', error));
});

// Files dropped on a web view that were not handed over (too big together, or unreadable): the visor says which, and the desktop tells the user.
puente.escuchar('webapp-soltar', d => {
  const omitidos = Array.isArray(d?.omitidos) ? d.omitidos.filter(n => typeof n === 'string') : [];
  if (!omitidos.length) return;
  api('/api/notificaciones/notificar', { metodo: 'POST', json: {
    app: 'SOLH', titulo: omitidos.length === 1 ? 'No se pudo adjuntar un archivo' : `No se pudieron adjuntar ${omitidos.length} archivos`,
    cuerpo: `${omitidos.slice(0, 5).join('\n')}${omitidos.length > 5 ? '\n…' : ''}\nSe adjuntan hasta ${bytes(Number(d.maximo) || 0)} por vez.`,
  } }).catch(error => console.error('No se pudo notificar:', error));
});

const MINIMO = 120;
const choca = (a, b) => a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;
const lleno = r => r.width > 0 && r.height > 0;
// Lo que se dibuja encima de las ventanas y no debe quedar tapado por la vista web.
const ENCIMA = [':popover-open', '.centro-notif:not([hidden])', '#toasts .toast', '[aria-modal="true"]', '.ed-menu', '.ed-mapa:not([hidden])', '.alternador:not([hidden])', '#detalle:not([hidden])', '.menu[role="menu"]:not([hidden])'];

// Fuera del visor de SOLH no hay vista nativa: el mensaje no va a ningún lado.
const enviar = mensaje => puente.enviar('solh', mensaje);

// Versión sin estados de ENCIMA, más las ventanas y el dock: los elementos cuyos cambios pueden mover o tapar el hueco.
const RELEVANTE = 'section.app, #dock, [popover], .centro-notif, #toasts, #toasts .toast, [aria-modal="true"], .ed-menu, .ed-mapa, .alternador, #detalle, .menu';
const relevante = n => n instanceof Element && (n.matches(RELEVANTE) || n.querySelector(RELEVANTE) !== null);
const importa = m => (m.type === 'attributes' ? m.target instanceof Element && m.target.matches(RELEVANTE) : [...m.addedNodes, ...m.removedNodes].some(relevante));

/**
 * Sigue el hueco de una aplicación web y le dice al visor dónde poner su vista. `opciones.soloDerecha`: el hueco no llega al borde izquierdo de la ventana (solo se redondea la esquina
 * de abajo a la derecha). `opciones.enviar`: otro destino para los mensajes (el Navegador tiene el suyo). `opciones.instancia`: id de una de varias vistas de la misma app (las solapas web
 * del Editor), que va en cada mensaje. `opciones.activa`: si devuelve falso, la vista se oculta aunque el hueco esté a la vista (la solapa no es la activa). Devuelve `{ reiniciar, cerrar }`;
 * `cerrar` libera la vista del visor.
 */
export function vigilar(hueco, app, { soloDerecha = false, enfocar = true, datos = () => ({}), enviar: mandar = enviar, instancia = null, activa = () => true } = {}) {
  const quien = instancia ? { app, instancia } : { app };
  const nodo = hueco.closest('.app');
  let ultimo = '', enFoco = false, cuadro = 0, vivo = true, mostrada = false;

  function calcular() {
    if (!nodo?.isConnected || !nodo.classList.contains('activa') || !activa()) return null;
    const r = hueco.getBoundingClientRect();
    if (r.width < MINIMO || r.height < MINIMO) return null;
    const mio = Number(nodo.style.zIndex) || 0;
    for (const otra of document.querySelectorAll('section.app.activa')) {
      if (otra !== nodo && (Number(otra.style.zIndex) || 0) > mio && choca(r, otra.getBoundingClientRect())) return null;
    }
    for (const sel of ENCIMA) {
      for (const el of document.querySelectorAll(sel)) {
        const b = el.getBoundingClientRect();
        if (lleno(b) && choca(r, b)) return null;
      }
    }
    let alto = r.height;
    const dock = document.getElementById('dock');
    const d = dock && !dock.hidden ? dock.getBoundingClientRect() : null;
    if (d && lleno(d) && choca(r, d)) alto = Math.min(alto, d.top - r.top);
    if (alto < MINIMO) return null;
    return { x: r.left, y: r.top, ancho: r.width, alto, redondo: !nodo.classList.contains('maximizada') && alto === r.height, solo_derecha: soloDerecha };
  }

  function revisar() {
    cuadro = 0;
    if (!vivo) return;
    const foco = enfocar && Boolean(nodo?.classList.contains('ventana-en-foco'));
    const medidas = calcular();
    // El tamaño de la pantalla entra en la clave: el visor recorta la vista con márgenes medidos desde los bordes de su ventana, así que si cambia la pantalla
    // (otro monitor, otra resolución) hay que volver a avisarle aunque el hueco no se haya movido.
    const clave = medidas ? [medidas.x, medidas.y, medidas.ancho, medidas.alto, medidas.redondo, innerWidth, innerHeight].map(n => (typeof n === 'number' ? Math.round(n * 2) / 2 : n)).join() : '';
    if (clave !== ultimo) {
      ultimo = clave;
      mostrada ||= Boolean(medidas);
      mandar(medidas ? { ...quien, orden: 'mostrar', ...datos(), ...medidas, enfocar: foco } : { ...quien, orden: 'ocultar' });
    } else if (medidas && foco && !enFoco) {
      mandar({ ...quien, orden: 'mostrar', ...datos(), ...medidas, enfocar: true }); // la ventana pasó al frente: el teclado va a la vista
    }
    enFoco = foco;
    // Tras un cambio se sigue midiendo cuadro a cuadro un rato corto: cubre animaciones (la entrada de un toast) y arrastres sin depender de que cada paso avise.
    if (performance.now() < hasta) cuadro = requestAnimationFrame(revisar);
  }

  // Antes esto corría en cada cuadro (60 veces por segundo, con varios getBoundingClientRect) mientras la aplicación estuviera abierta, aunque nada se moviera, y sin GPU
  // eso mantenía ocupado el único hilo de la página. Ahora se mide solo cuando algo puede haber cambiado: mover o redimensionar ventanas (cambian `style` y `class`),
  // abrir menús, diálogos o notificaciones (nodos nuevos, `hidden`, popovers), el tamaño de la pantalla o el del propio hueco. Un repaso lento cubre lo que se escape.
  const RAFAGA = 400;
  let hasta = 0;
  function despertar() {
    if (!vivo) return;
    hasta = performance.now() + RAFAGA;
    if (!cuadro) cuadro = requestAnimationFrame(revisar);
  }
  // Solo cuentan los cambios en lo que puede mover o tapar el hueco: las ventanas, el dock y lo que va encima. El resto del DOM cambia todo el tiempo (la terminal, las
  // métricas del panel) y no debe despertar nada.
  const mutaciones = new MutationObserver(lista => { if (lista.some(importa)) despertar(); });
  mutaciones.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['style', 'class', 'hidden', 'aria-modal', 'popover', 'open'] });
  const tamanos = new ResizeObserver(despertar);
  tamanos.observe(hueco);
  const eventos = new AbortController();
  for (const tipo of ['resize', 'toggle', 'focusin', 'transitionend', 'animationend', 'pointerup']) addEventListener(tipo, despertar, { capture: true, passive: true, signal: eventos.signal });
  const repaso = setInterval(() => { if (!cuadro) cuadro = requestAnimationFrame(revisar); }, 1000);
  despertar();

  // El arrastre de archivos del shell es propio (no nativo) y la vista nativa está encima del hueco, así que no recibe nada por sí sola: lo soltado sobre el hueco se le entrega al visor,
  // que lo pasa a la página como un arrastre desde fuera (WhatsApp Web lo toma como adjunto). Las coordenadas van relativas a la vista.
  hueco.addEventListener(SOLTAR_RUTAS, e => {
    const { rutas, x, y } = e.detail;
    // Not `ultimo`: the view is hidden while the window the files come from overlaps this one. `activa` tells apart the tabs that share the slot.
    if (!mostrada || !activa() || !rutas?.length || !Number.isFinite(x) || !Number.isFinite(y)) return;
    const r = hueco.getBoundingClientRect();
    e.stopPropagation();
    if (!ultimo) { // bring the window to the front so the view, and what it does with the files, can be seen
      nodo?.dispatchEvent(new PointerEvent('pointerdown'));
      revisar();
    }
    mandar({ ...quien, orden: 'soltar', rutas, x: x - r.left, y: y - r.top });
  }, { signal: eventos.signal });
  // While a Files drag is over the view, the shell's badge is hidden under it: the visor draws one inside the page instead (at most once per frame).
  let sobre = null, cuadroArrastre = 0, arrastrando = false;
  hueco.addEventListener(ARRASTRE_SOBRE, e => {
    if (!ultimo) return;
    e.preventDefault();
    e.detail.receptor = hueco;
    const r = hueco.getBoundingClientRect();
    sobre = { x: e.detail.x - r.left, y: e.detail.y - r.top, n: e.detail.n };
    arrastrando = true;
    cuadroArrastre ||= requestAnimationFrame(() => { cuadroArrastre = 0; if (sobre && arrastrando) mandar({ ...quien, orden: 'arrastre', ...sobre }); sobre = null; });
  }, { signal: eventos.signal });
  hueco.addEventListener(ARRASTRE_FIN, () => {
    if (!arrastrando) return;
    arrastrando = false; sobre = null;
    cancelAnimationFrame(cuadroArrastre); cuadroArrastre = 0;
    mandar({ ...quien, orden: 'arrastre-fin' });
  }, { signal: eventos.signal });

  return {
    reiniciar() { ultimo = null; despertar(); },
    cerrar() {
      vivo = false; cancelAnimationFrame(cuadro); cuadro = 0;
      mutaciones.disconnect(); tamanos.disconnect(); eventos.abort(); clearInterval(repaso);
      mandar({ ...quien, orden: 'cerrar' });
    },
  };
}
