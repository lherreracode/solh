// Device simulator shared by the Editor (Vista web tabs) and the Browser: a device picker with a thumbnail of each frame, the device frame drawn around the page
// gap, the scale that makes the frame fit its area, and the rotate, photo and video buttons. The visor draws the page over the gap; the caller sends it `escala` so the page
// is zoomed like the frame.

import { h, ico, cambiarIco } from '../dom.js';
import { api } from '../api.js';
import { deviceGeometry } from './geometria.js';
import { deviceHardwareMarkup, deviceShape, statusBarMarkup } from './marco.js';

const categorias = { phone: 'Teléfonos', tablet: 'Tablets', desktop: 'Escritorio', watch: 'Relojes' };
/** Only phones and tablets turn sideways; a monitor or a watch keeps its orientation. */
const rotable = d => d?.category === 'phone' || d?.category === 'tablet';
let catalogoCompartido;
function cargarCatalogo() {
  catalogoCompartido ??= fetch(new URL('./catalogo.json', import.meta.url)).then(r => {
    if (!r.ok) throw new Error('No se pudo cargar el catálogo de dispositivos.');
    return r.json();
  }).catch(e => { catalogoCompartido = null; throw e; });
  return catalogoCompartido;
}
let siguienteLista = 1;

/**
 * `area`: the element the page gap lives in (the frame is centered there). `hueco`: the page gap, moved into the frame's screen while a device is shown.
 * `alElegir(id)`: the user picked a device in the picker (`''`: none). `alAjustar()`: the frame or its scale changed, so the gap must be measured again.
 * `alRotar()`: the user pressed «Rotar»; the caller flips its own orientation and calls `poner` again. `capturarPagina()`: optional, captures the whole page
 * (the photo button then offers it next to the current view). `avisar(texto, tipo)`: shows a status message (`tipo`: `'ok'` or `'error'`).
 * `claseBoton`: class for the rotate and photo buttons, to match the caller's toolbar.
 * Returns the controls to place in a toolbar (`control`, `ancho`, `rotar`, `foto`, `grabar`), `poner(id, rotado)` to show a device (or none) and the current `escala`.
 */
export function crearSimulador({ area, hueco, alElegir, alAjustar, alRotar = () => {}, capturarPagina = null, avisar = () => {}, claseBoton = '' }) {
  let catalogo = null, cargando = false, marcoActual = null, escala = 1, elegido = '', conMiniaturas = false, fotografiando = false;
  let grabando = false, cambiandoGrabacion = false;
  const marco = h('div', { class: 'disp-marco', hidden: true });
  const carcasa = h('div', { class: 'phone-shell' });
  const pantalla = h('div', { class: 'phone-screen' });
  const hardware = h('template');
  marco.append(carcasa);
  area.append(marco);

  // Picker: a button that opens a list of devices, each with a small drawing of its frame (a <select> cannot show pictures).
  const idLista = `disp-lista-${siguienteLista++}`;
  const nombre = h('span', { class: 'disp-nombre', texto: 'Dispositivos…' });
  const selector = h('button', {
    type: 'button', class: 'aj-select disp-selector', 'aria-label': 'Dispositivo', 'aria-haspopup': 'listbox', 'aria-expanded': 'false',
    'aria-controls': idLista, popovertarget: idLista, disabled: true,
  }, nombre);
  const lista = h('div', { class: 'disp-lista', id: idLista, role: 'listbox', 'aria-label': 'Dispositivos', popover: 'auto', tabindex: '-1' });
  const control = h('div', { class: 'disp-control' }, ico('celular'), selector);
  const ancho = h('span', { class: 'disp-ancho', hidden: true });
  const rotar = h('button', {
    type: 'button', class: `disp-boton ${claseBoton}`.trim(), 'aria-label': 'Rotar el dispositivo', title: 'Rotar el dispositivo', 'aria-pressed': 'false', hidden: true,
    onclick: () => alRotar(),
  }, ico('rotar'));

  const opciones = () => [...lista.querySelectorAll('[role="option"]')];
  function opcion(id, texto, detalle, miniatura) {
    return h('div', { class: 'disp-opcion', role: 'option', 'data-id': id, tabindex: '-1', 'aria-selected': 'false', onclick: () => elegir(id) },
      miniatura, h('span', { class: 'disp-opcion-texto' }, h('span', { class: 'disp-opcion-nombre', texto }), detalle ? h('span', { class: 'disp-opcion-medida', texto: detalle }) : null));
  }
  /** Small frame drawing: the same CSS shell as the big frame, scaled down to fit a 40 × 48 box (see `ajustarMiniaturas`). */
  function miniatura(d) {
    const geometria = deviceGeometry(catalogo, d);
    const forma = deviceShape(d);
    const caja = h('span', { class: 'device-mini', 'aria-hidden': 'true' });
    const vista = h('span', { class: `device-preview phone-shell shape-${forma}${geometria.classes}`, style: geometria.style });
    // The markup comes from the device profiles bundled with the shell.
    hardware.innerHTML = deviceHardwareMarkup(forma, geometria.apple, geometria.profile);
    vista.append(hardware.content, h('span', { class: 'phone-screen', style: `width:${geometria.screenWidth}px;height:${geometria.screenHeight}px` }));
    if (forma === 'home-button') vista.append(h('span', { class: 'home-button' }));
    caja.append(vista);
    return caja;
  }
  function ajustarMiniaturas() {
    if (conMiniaturas) return;
    conMiniaturas = true;
    for (const vista of lista.querySelectorAll('.device-preview')) {
      const w = vista.offsetWidth, alto = vista.offsetHeight;
      if (w && alto) vista.style.setProperty('--preview-scale', Math.min(32 / (w + 16), 44 / (alto + 32)));
    }
  }

  async function preparar() {
    if (catalogo || cargando) return;
    cargando = true;
    try {
      catalogo = await cargarCatalogo();
      const ordenar = new Intl.Collator('es', { numeric: true });
      lista.append(opcion('', 'Ninguno (escritorio)', '', h('span', { class: 'device-mini disp-sin', 'aria-hidden': 'true' }, ico('monitor'))));
      for (const [categoria, label] of Object.entries(categorias)) {
        const perfiles = catalogo.presets.filter(d => d.category === categoria)
          .sort((a, b) => ordenar.compare(a.brand, b.brand) || ordenar.compare(a.name, b.name));
        if (!perfiles.length) continue;
        const titulo = h('div', { class: 'disp-grupo-titulo', id: `${idLista}-${categoria}`, texto: label });
        lista.append(h('div', { class: 'disp-grupo', role: 'group', 'aria-labelledby': titulo.id }, titulo,
          perfiles.map(d => opcion(d.id, d.name, `${d.width} × ${d.height}`, miniatura(d)))));
      }
      selector.disabled = false;
      marcarElegido();
    } catch {
      nombre.textContent = 'Catálogo no disponible';
    } finally {
      cargando = false;
    }
  }

  function marcarElegido() {
    for (const o of opciones()) o.setAttribute('aria-selected', String(o.dataset.id === elegido));
    nombre.textContent = (elegido && catalogo?.presets.find(d => d.id === elegido)?.name) || 'Dispositivos…';
  }
  function elegir(id) {
    lista.hidePopover();
    selector.focus();
    if (id !== elegido) alElegir(id);
  }
  lista.addEventListener('toggle', e => {
    const abierta = e.newState === 'open';
    selector.setAttribute('aria-expanded', String(abierta));
    if (!abierta) return;
    const r = selector.getBoundingClientRect();
    lista.style.left = `${Math.max(8, Math.min(r.left, innerWidth - lista.offsetWidth - 8))}px`;
    lista.style.top = `${r.bottom + 4}px`;
    lista.style.maxHeight = `${Math.max(160, innerHeight - r.bottom - 12)}px`;
    ajustarMiniaturas();
    const actual = opciones().find(o => o.dataset.id === elegido) ?? opciones()[0];
    actual?.focus();
    actual?.scrollIntoView({ block: 'center' });
  });
  let tecleado = '', relojTecleo = 0;
  lista.addEventListener('keydown', e => {
    const todas = opciones();
    const i = todas.indexOf(document.activeElement);
    const ir = n => { e.preventDefault(); todas[Math.max(0, Math.min(todas.length - 1, n))]?.focus(); };
    if (e.key === 'ArrowDown') ir(i + 1);
    else if (e.key === 'ArrowUp') ir(i - 1);
    else if (e.key === 'Home') ir(0);
    else if (e.key === 'End') ir(todas.length - 1);
    else if (e.key === 'PageDown') ir(i + 10);
    else if (e.key === 'PageUp') ir(i - 10);
    else if ((e.key === 'Enter' || e.key === ' ') && i >= 0) { e.preventDefault(); elegir(todas[i].dataset.id); }
    else if (e.key === 'Tab') { e.preventDefault(); lista.hidePopover(); selector.focus(); }
    else if (e.key.length === 1 && !e.ctrlKey && !e.altKey && !e.metaKey) {
      // Typing jumps to the next device whose name starts with what was typed.
      clearTimeout(relojTecleo);
      tecleado += e.key.toLowerCase();
      relojTecleo = setTimeout(() => { tecleado = ''; }, 700);
      const orden = [...todas.slice(i + (tecleado.length === 1 ? 1 : 0)), ...todas];
      orden.find(o => o.querySelector('.disp-opcion-nombre').textContent.toLowerCase().startsWith(tecleado))?.focus();
    }
  });

  // Photo: «Vista actual» saves what is on screen (the frame with its page, or the bare page without a device) through solhd, like the desktop's screenshots;
  // «Página completa» is the caller's full-page capture.
  const menuFoto = h('div', { class: 'menu disp-menu-foto', role: 'menu', 'aria-label': 'Capturar', popover: 'auto' },
    h('button', { type: 'button', role: 'menuitem', onclick: () => { menuFoto.hidePopover(); fotografiar(); } },
      h('span', { texto: 'Vista actual' }), h('small', { texto: 'Con el marco del dispositivo' })),
    capturarPagina ? h('button', { type: 'button', role: 'menuitem', onclick: () => { menuFoto.hidePopover(); capturarPagina(); } },
      h('span', { texto: 'Página completa' }), h('small', { texto: 'Imagen larga de todo el contenido' })) : null);
  const foto = h('button', {
    type: 'button', class: `disp-boton ${claseBoton}`.trim(), 'aria-label': 'Sacar una foto', title: 'Sacar una foto (PNG)', 'aria-haspopup': 'menu',
    onclick: () => {
      if (!capturarPagina) { fotografiar(); return; }
      menuFoto.togglePopover();
    },
  }, ico('captura'));
  menuFoto.addEventListener('toggle', e => {
    foto.setAttribute('aria-expanded', String(e.newState === 'open'));
    if (e.newState !== 'open') return;
    const r = foto.getBoundingClientRect();
    menuFoto.style.left = `${Math.max(8, Math.min(r.right - menuFoto.offsetWidth, innerWidth - menuFoto.offsetWidth - 8))}px`;
    menuFoto.style.top = `${r.bottom + 4}px`;
    menuFoto.querySelector('button')?.focus();
  });
  // Both popovers live in <body>: they show in the top layer anyway, and inside a toolbar its button styles would reach their options.
  document.body.append(lista, menuFoto);

  /** What the photo and the video take, in desktop pixels: the frame with its page, or the bare page when no device is shown. */
  function zonaEnPantalla() {
    const r = (marco.hidden ? hueco : carcasa).getBoundingClientRect();
    const px = n => Math.round(n * devicePixelRatio);
    return { x: px(Math.max(0, r.left)), y: px(Math.max(0, r.top)), ancho: px(r.width), alto: px(r.height) };
  }

  // Video: solhd records the same zone as the photo with wf-recorder and saves an MP4 in «Vídeos/Grabaciones de pantalla». The zone is fixed when recording starts.
  const grabar = h('button', {
    type: 'button', class: `disp-boton ${claseBoton}`.trim(), 'aria-label': 'Grabar vídeo', title: 'Grabar vídeo (MP4)', onclick: () => alternarGrabacion(),
  }, ico('grabar'));
  function ponerGrabando(si) {
    grabando = si;
    grabar.classList.toggle('disp-grabando', si);
    cambiarIco(grabar.firstElementChild, si ? 'stop' : 'grabar');
    const texto = si ? 'Detener la grabación' : 'Grabar vídeo (MP4)';
    grabar.title = texto;
    grabar.setAttribute('aria-label', si ? texto : 'Grabar vídeo');
  }
  async function alternarGrabacion() {
    if (cambiandoGrabacion) return;
    cambiandoGrabacion = true;
    grabar.disabled = true;
    const deteniendo = grabando;
    try {
      if (deteniendo) {
        avisar('Guardando el vídeo…');
        const r = await api('/api/grabacion/detener', { metodo: 'POST' });
        ponerGrabando(false);
        avisar(`Vídeo guardado: ${String(r?.ruta ?? '').replace(/^\/home\/[^/]+/, '~')}`, 'ok');
      } else {
        await api('/api/grabacion/iniciar', { metodo: 'POST', texto: JSON.stringify(zonaEnPantalla()) });
        ponerGrabando(true);
        avisar('Grabando… pulsá el botón otra vez para terminar.');
      }
    } catch (e) {
      // 409: solhd already was (or no longer was) recording, for example after reloading the shell; the button follows what solhd says.
      if (e.estado === 409) ponerGrabando(!deteniendo);
      avisar(`${deteniendo ? 'No se pudo guardar el vídeo' : 'No se pudo empezar a grabar'}: ${e.message}`, 'error');
    } finally {
      grabar.disabled = false;
      cambiandoGrabacion = false;
    }
  }

  async function fotografiar() {
    if (fotografiando) return;
    fotografiando = true;
    foto.disabled = true;
    try {
      // Let the menu close and the page come back over the gap before capturing.
      await new Promise(r => setTimeout(r, 300));
      const resultado = await api('/api/capturas', { metodo: 'POST', params: { modo: 'ventana' }, texto: JSON.stringify(zonaEnPantalla()) });
      if (resultado?.ruta) avisar(`Foto guardada: ${String(resultado.ruta).replace(/^\/home\/[^/]+/, '~')}`, 'ok');
    } catch (e) {
      avisar(`No se pudo sacar la foto: ${e.message}`, 'error');
    } finally {
      foto.disabled = false;
      fotografiando = false;
    }
  }

  function ajustarMarco() {
    if (marco.hidden || !carcasa.offsetWidth || !area.clientHeight) return;
    const pie = parseFloat(getComputedStyle(carcasa).marginBottom) || 0;
    const nueva = Math.min(1, Math.max(0, area.clientWidth - 48) / carcasa.offsetWidth,
      Math.max(0, area.clientHeight - 52) / (carcasa.offsetHeight + pie));
    if (!nueva) return;
    escala = nueva;
    marco.style.setProperty('--disp-marco-escala', escala);
    alAjustar();
  }
  const ajuste = new ResizeObserver(ajustarMarco);

  function dibujarMarco(dispositivo, rotado) {
    const clave = `${dispositivo.id}:${rotado}`;
    if (marcoActual === clave) return;
    marcoActual = clave;
    const geometria = deviceGeometry(catalogo, dispositivo, rotado);
    const forma = deviceShape(dispositivo);
    const { screenWidth, screenHeight, apple, profile, top, bottom } = geometria;
    const barras = dispositivo.systemBars !== false && dispositivo.category !== 'desktop' && dispositivo.category !== 'watch';
    const superior = barras ? top ?? 32 : 0;
    const inferior = barras ? bottom ?? (dispositivo.mobile && !apple ? 24 : 0) : 0;
    carcasa.className = `phone-shell shape-${forma}${rotado ? ' is-rotated' : ''}${geometria.classes}`;
    carcasa.style.cssText = geometria.style;
    pantalla.style.width = `${screenWidth}px`;
    pantalla.style.height = `${screenHeight}px`;
    hueco.style.inset = `${superior}px 0 ${inferior}px`;
    // The markup comes from the device profiles bundled with the shell.
    hardware.innerHTML = deviceHardwareMarkup(forma, apple, profile);
    carcasa.replaceChildren(hardware.content, pantalla);
    hardware.innerHTML = superior ? statusBarMarkup(Boolean(apple)) : '';
    pantalla.replaceChildren(hardware.content, hueco);
    if (inferior) pantalla.append(h('div', { class: 'gesture-bar', 'aria-hidden': 'true' }));
    if (forma === 'home-button') carcasa.append(h('div', { class: 'home-button', 'aria-hidden': 'true' }));
    ancho.textContent = `${screenWidth} × ${screenHeight} px`;
  }

  /** Shows device `id` around the gap, turned sideways with `rotado`, or the plain gap with `''` (also while the catalog is not loaded). Returns whether a
   *  device is shown. */
  function poner(id, rotado = false) {
    preparar();
    const dispositivo = id && catalogo?.presets.find(d => d.id === id);
    elegido = dispositivo ? dispositivo.id : '';
    marcarElegido();
    ajuste.disconnect();
    marco.hidden = !dispositivo;
    ancho.hidden = !dispositivo;
    const girado = Boolean(rotado) && rotable(dispositivo);
    rotar.hidden = !rotable(dispositivo);
    rotar.setAttribute('aria-pressed', String(girado));
    if (dispositivo) {
      dibujarMarco(dispositivo, girado);
      ajuste.observe(area);
      ajustarMarco();
    } else {
      if (hueco.parentElement !== area) area.prepend(hueco);
      hueco.style.removeProperty('inset');
      marcoActual = null;
      escala = 1;
    }
    return Boolean(dispositivo);
  }

  return {
    control,
    ancho,
    rotar,
    foto,
    grabar,
    poner,
    get escala() { return escala; },
    cerrar() {
      ajuste.disconnect();
      lista.remove();
      menuFoto.remove();
      // Closing the window ends its recording too, so it does not keep running unseen.
      if (grabando) api('/api/grabacion/detener', { metodo: 'POST' }).catch(() => {});
    },
  };
}
