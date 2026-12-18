// Galería de imágenes de Archivos y Apariencia, montada en una ventana del shell.
import { api, urlVer } from './api.js';
import { h } from './dom.js';
import { extension, unir } from './archivos-tipos.js';
import { elegirRutas } from './dialogo-archivos.js';
import { puntoImagen, dibujarFlecha } from './imagen-flechas.js';

export const esImagenVisible = e => e.tipo === 'archivo' && !e.roto
  && /^(png|jpe?g|webp|gif|avif|bmp|ico)$/.test(extension(e.nombre));

export function mostrarImagen(carpeta, imagenes, indice) {
  const ruta = imagen => unir(carpeta, imagen.nombre);
  mostrarGaleria(imagenes, indice, imagen => urlVer(ruta(imagen)), ruta);
}

export function mostrarGaleria(imagenes, indice = 0, obtenerUrl = imagen => imagen.url, obtenerRuta) {
  if (!imagenes.length) return;
  document.dispatchEvent(new CustomEvent('solh:ver-imagenes', { detail: { imagenes, indice, obtenerUrl, obtenerRuta } }));
}

export function montar(contenedor) {
  const titulo = contenedor.closest('.app')?.querySelector('.ventana-titulo');
  let imagen, imagenes = [], indice = 0, obtenerUrl, obtenerRuta, sobrescrito = false;
  let flechas = [], giros = 0, girando = false, urlGirada = null, guardadas = '', borrador = null, puntero = null, editando = false, guardando = false, vivo = true;
  // After overwriting the open file, removing every arrow is also a change.
  const firma = () => JSON.stringify(flechas) + '|' + giros;
  const hayCambios = () => (flechas.length > 0 || sobrescrito || giros !== 0) && firma() !== guardadas;
  const problema = h('p', { role: 'status', hidden: true, texto: 'No se pudo cargar la imagen.' });
  const anotaciones = h('canvas', { class: 'fm-visor-anotaciones', 'aria-hidden': 'true' });
  const superficie = h('div', { class: 'fm-visor-superficie' }, anotaciones);
  const lienzo = h('div', { class: 'fm-visor-lienzo' }, superficie, problema);
  const escala = h('output', { texto: 'Ajustada' });
  const boton = (texto, onclick) => h('button', { type: 'button', class: 'boton-chico', texto, onclick });
  const zoom = h('input', { type: 'range', min: 10, max: 300, value: 100, disabled: true, 'aria-label': 'Zoom de imagen en porcentaje',
    oninput: () => {
      superficie.style.width = imagen.naturalWidth * Number(zoom.value) / 100 + 'px';
      superficie.style.height = imagen.naturalHeight * Number(zoom.value) / 100 + 'px';
      imagen.classList.add('ampliada');
      escala.textContent = zoom.value + ' %';
    } });
  function actualizarZoomAjustado() {
    if (imagen?.naturalWidth && imagen.naturalHeight && !imagen.classList.contains('ampliada')) {
      zoom.value = Math.round(100 * Math.min(lienzo.clientWidth / imagen.naturalWidth, lienzo.clientHeight / imagen.naturalHeight));
    }
  }
  const ajustar = boton('Ajustar', () => {
    if (!imagen) return;
    imagen.classList.remove('ampliada');
    superficie.style.removeProperty('width');
    superficie.style.removeProperty('height');
    escala.textContent = 'Ajustada';
    actualizarZoomAjustado();
  });
  const anterior = boton('‹ Anterior', () => mover(-1));
  const siguiente = boton('Siguiente ›', () => mover(1));
  const posicion = h('span', { class: 'fm-visor-posicion' });
  const estado = h('span', { class: 'fm-visor-estado', role: 'status' });
  const flecha = boton('Flecha', () => {
    editando = !editando;
    actualizarEdicion();
  });
  flecha.title = 'Activa Flecha y arrastra sobre la imagen desde el inicio hasta la punta.';
  /** Gira la imagen 90° (horario si `sentido` es 1): se redibuja en un lienzo y la imagen pasa a ser ese resultado, así lo que se guarda ya viene girado. */
  function rotar(sentido) {
    if (!imagen?.naturalWidth || imagen.hidden || guardando || girando || puntero !== null) return;
    const ancho = imagen.naturalWidth, alto = imagen.naturalHeight;
    const lienzoGiro = document.createElement('canvas');
    lienzoGiro.width = alto; lienzoGiro.height = ancho;
    const ctx = lienzoGiro.getContext('2d');
    ctx.translate(alto / 2, ancho / 2);
    ctx.rotate(sentido * Math.PI / 2);
    ctx.drawImage(imagen, -ancho / 2, -alto / 2);
    girando = true;
    try {
      lienzoGiro.toBlob(blob => {
        girando = false;
        if (!vivo || !imagen) return;
        if (!blob) return actualizarEdicion('No se pudo girar esta imagen.');
        // Las flechas giran con la imagen: (x, y) → (alto − y, x) en sentido horario, (y, ancho − x) en el otro.
        const girar = p => (sentido === 1 ? { x: alto - p.y, y: p.x } : { x: p.y, y: ancho - p.x });
        flechas = flechas.map(f => ({ ...f, desde: girar(f.desde), hasta: girar(f.hasta) }));
        giros = ((giros + sentido) % 4 + 4) % 4;
        if (urlGirada) URL.revokeObjectURL(urlGirada);
        urlGirada = URL.createObjectURL(blob);
        imagen.removeAttribute('crossorigin');
        imagen.src = urlGirada;
      }, 'image/png');
    } catch {
      // Una imagen de otro sitio sin CORS ensucia el lienzo: se ve, pero no se puede girar ni guardar.
      girando = false;
      actualizarEdicion('Esta imagen no se puede girar.');
    }
  }
  const rotarIzq = boton('↶', () => rotar(-1));
  const rotarDer = boton('Rotar ↷', () => rotar(1));
  rotarIzq.title = 'Rotar 90° a la izquierda'; rotarIzq.setAttribute('aria-label', 'Rotar 90° a la izquierda');
  rotarDer.title = 'Rotar 90° a la derecha'; rotarDer.setAttribute('aria-label', 'Rotar 90° a la derecha');
  const deshacer = boton('Deshacer', () => { cancelarTrazo(); flechas.pop(); pintarFlechas(); actualizarEdicion(); });
  const guardar = boton('Guardar', () => exportar(true));
  const guardarCopia = boton('Guardar como…', () => exportar(false));
  guardar.hidden = guardarCopia.hidden = true;
  const visor = h('div', { class: 'fm-visor-imagen', tabindex: '-1',
    onkeydown: e => {
      if (e.target === zoom || (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight')) return;
      e.preventDefault();
      e.stopPropagation();
      mover(e.key === 'ArrowLeft' ? -1 : 1);
    } },
    lienzo,
    h('footer', {},
      h('div', { class: 'fm-visor-controles', role: 'group', 'aria-label': 'Navegación' }, anterior, posicion, siguiente),
      h('div', { class: 'fm-visor-controles', role: 'group', 'aria-label': 'Zoom' }, ajustar, zoom, escala),
      h('div', { class: 'fm-visor-controles', role: 'group', 'aria-label': 'Rotación' }, rotarIzq, rotarDer),
      h('div', { class: 'fm-visor-controles', role: 'group', 'aria-label': 'Anotaciones' }, flecha, deshacer, guardar, guardarCopia), estado));

  function actualizarEdicion(mensaje = '') {
    const cambios = hayCambios();
    flecha.disabled = !imagen?.naturalWidth || imagen.hidden || guardando;
    rotarIzq.disabled = rotarDer.disabled = flecha.disabled || girando;
    flecha.setAttribute('aria-pressed', String(editando));
    anotaciones.classList.toggle('activa', editando && !guardando);
    deshacer.disabled = !flechas.length || guardando;
    guardar.hidden = !cambios || !rutaPng();
    guardarCopia.hidden = !cambios;
    guardar.disabled = guardarCopia.disabled = guardando;
    anterior.disabled = siguiente.disabled = cambios || guardando;
    estado.textContent = mensaje || (cambios ? 'Cambios sin guardar' : editando ? 'Arrastra sobre la imagen para dibujar una flecha.' : '');
  }
  function pintarFlechas() {
    const ctx = anotaciones.getContext('2d');
    ctx.clearRect(0, 0, anotaciones.width, anotaciones.height);
    const grosor = Math.max(3, Math.min(anotaciones.width, anotaciones.height) / 160);
    for (const trazo of [...flechas, ...(borrador ? [borrador] : [])]) dibujarFlecha(ctx, trazo, grosor);
  }
  function cancelarTrazo() {
    const anterior = puntero;
    puntero = null; borrador = null;
    if (anterior !== null && anotaciones.hasPointerCapture(anterior)) anotaciones.releasePointerCapture(anterior);
    pintarFlechas();
  }
  const punto = e => puntoImagen(e.clientX, e.clientY, anotaciones.getBoundingClientRect(), anotaciones.width, anotaciones.height);
  anotaciones.addEventListener('pointerdown', e => {
    if (!editando || guardando || e.button !== 0 || puntero !== null) return;
    const desde = punto(e);
    if (!desde) return;
    e.preventDefault();
    puntero = e.pointerId;
    borrador = { desde, hasta: desde };
    anotaciones.setPointerCapture(puntero);
  });
  anotaciones.addEventListener('pointermove', e => {
    if (puntero !== e.pointerId || !borrador) return;
    const hasta = punto(e);
    if (hasta) borrador.hasta = hasta;
    pintarFlechas();
  });
  anotaciones.addEventListener('pointerup', e => {
    if (puntero !== e.pointerId || !borrador) return;
    const hasta = punto(e);
    if (hasta) borrador.hasta = hasta;
    if (Math.hypot(borrador.hasta.x - borrador.desde.x, borrador.hasta.y - borrador.desde.y) >= 5) flechas.push(borrador);
    cancelarTrazo(); actualizarEdicion();
  });
  anotaciones.addEventListener('pointercancel', cancelarTrazo);
  anotaciones.addEventListener('lostpointercapture', cancelarTrazo);

  // The service only writes PNG, so only a local PNG can be overwritten.
  function rutaPng() {
    const ruta = imagenes[indice] && obtenerRuta?.(imagenes[indice]);
    return ruta && /\.png$/i.test(ruta) ? ruta : null;
  }

  async function elegirCopia() {
    const nombre = imagenes[indice].nombre.replace(/\.[^.]+$/, '') + '-editada.png';
    const rutas = await elegirRutas({ modo: 'guardar', titulo: 'Guardar imagen como', nombre,
      filtros: [{ descripcion: 'Imagen PNG', extensiones: ['.png'] }], crearCarpeta: true });
    if (!rutas?.length) return null;
    const ruta = /\.png$/i.test(rutas[0]) ? rutas[0] : rutas[0] + '.png';
    return ruta === rutas[0] ? { ruta, reemplazar: '1' } : { ruta };
  }

  async function exportar(sobrescribir) {
    if (guardando || !hayCambios()) return;
    cancelarTrazo();
    let mensaje = '';
    guardando = true; actualizarEdicion(sobrescribir ? 'Guardando…' : 'Elige dónde guardar la copia PNG.');
    try {
      const params = sobrescribir ? { ruta: rutaPng(), reemplazar: '1' } : await elegirCopia();
      if (!vivo || !params) return;
      const copia = document.createElement('canvas');
      copia.width = imagen.naturalWidth; copia.height = imagen.naturalHeight;
      const ctx = copia.getContext('2d');
      ctx.drawImage(imagen, 0, 0); ctx.drawImage(anotaciones, 0, 0);
      const png = await new Promise(resolve => copia.toBlob(resolve, 'image/png'));
      if (!vivo) return;
      if (!png) throw new Error('No se pudo generar la imagen PNG.');
      if (png.size > 16 * 1024 * 1024) throw new Error('La copia PNG supera el límite de 16 MB.');
      // api() transmite el Blob sin convertirlo; el servicio valida los bytes PNG.
      await api('/api/archivos/guardar-imagen', { metodo: 'POST', params, texto: png });
      if (!vivo) return;
      // Las flechas se conservan visibles; ya forman parte de la copia guardada.
      guardadas = firma();
      if (sobrescribir) sobrescrito = true;
      mensaje = sobrescribir ? `Guardada: ${params.ruta}` : `Copia guardada: ${params.ruta}`;
    } catch (e) {
      mensaje = e.message;
    } finally {
      guardando = false;
      if (vivo) actualizarEdicion(mensaje);
    }
  }

  function mover(paso) {
    if (guardando || hayCambios()) return;
    const destino = indice + paso;
    if (destino < 0 || destino >= imagenes.length) return;
    indice = destino;
    cargar();
  }

  function cargar() {
    const nombre = imagenes[indice].nombre;
    if (titulo) titulo.textContent = titulo.title = nombre;
    posicion.textContent = `${indice + 1} / ${imagenes.length}`;
    anterior.setAttribute('aria-disabled', String(indice === 0));
    siguiente.setAttribute('aria-disabled', String(indice === imagenes.length - 1));
    zoom.disabled = ajustar.disabled = true;
    zoom.value = 100;
    escala.textContent = 'Ajustada';
    problema.hidden = true;
    cancelarTrazo(); flechas = []; giros = 0; guardadas = ''; sobrescrito = false; editando = false;
    if (urlGirada) { URL.revokeObjectURL(urlGirada); urlGirada = null; }
    pintarFlechas();
    superficie.style.removeProperty('width'); superficie.style.removeProperty('height');
    const direccion = obtenerUrl(imagenes[indice]);
    let conCors = /^https:/i.test(direccion);
    flecha.hidden = false; rotarIzq.hidden = rotarDer.hidden = false;
    const nueva = h('img', { alt: nombre, draggable: 'false', hidden: true, ...(conCors ? { crossorigin: 'anonymous' } : {}),
      onload: () => {
        if (imagen !== nueva) return;
        nueva.hidden = false;
        zoom.disabled = ajustar.disabled = false;
        anotaciones.width = nueva.naturalWidth; anotaciones.height = nueva.naturalHeight;
        pintarFlechas(); actualizarEdicion();
        if (nueva.classList.contains('ampliada')) zoom.oninput();
        actualizarZoomAjustado();
      },
      onerror: () => {
        if (imagen !== nueva) return;
        // A host without CORS: show the image anyway, without arrows because the copy could not be saved.
        if (conCors) {
          conCors = false; flecha.hidden = true; rotarIzq.hidden = rotarDer.hidden = true; editando = false;
          nueva.removeAttribute('crossorigin'); nueva.src = direccion;
          return;
        }
        problema.hidden = false; actualizarEdicion();
      } });
    imagen?.remove();
    imagen = nueva;
    superficie.prepend(nueva);
    actualizarEdicion();
    lienzo.scrollTo(0, 0);
    nueva.src = direccion;
  }

  const tamano = new ResizeObserver(actualizarZoomAjustado);
  contenedor.replaceChildren(visor);
  tamano.observe(lienzo);
  return {
    dimensionar(nodo) {
      const { width, height } = nodo.getBoundingClientRect();
      nodo.style.width = Math.min(width, 760) + 'px';
      nodo.style.height = Math.min(height, 675) + 'px';
    },
    abrir(galeria) {
      if (!galeria?.imagenes?.length) return;
      if (guardando || hayCambios()) { estado.textContent = 'Guarda la copia o deshaz los cambios antes de abrir otra imagen.'; return; }
      ({ imagenes, obtenerUrl, obtenerRuta } = galeria);
      indice = galeria.indice;
      cargar();
    },
    mostrar() {
      if (!visor.contains(document.activeElement)) visor.focus();
    },
    cerrar() {
      tamano.disconnect();
      vivo = false;
      imagen = undefined;
      if (urlGirada) URL.revokeObjectURL(urlGirada);
    },
  };
}
