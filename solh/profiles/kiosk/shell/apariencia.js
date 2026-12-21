import { almacen, h, ico } from './dom.js';
import { colecciones, fotosDe } from './fondos-en-linea.js';
import { mostrarGaleria } from './archivos-visor.js';
import { aplicarTemaIconos } from './iconos-tema.js';

const opciones = {
  tema: { oscuro: 'Oscuro', claro: 'Claro', lh: 'LH' },
  fondo: { montanas: 'Montañas', personal: 'Mi imagen',
    ...Object.fromEntries(Object.entries(colecciones).map(([id, c]) => [id, c.nombre])) },
  intervaloFondo: { m5: '5 min', s5: '5 s', s10: '10 s', s30: '30 s', m1: '1 min', m30: '30 min', m60: '60 min' },
  dock: { mediano: 'Mediano', pequeno: 'Pequeño', grande: 'Grande' },
  espacio: { comodo: 'Cómodo', compacto: 'Compacto' },
  iconos: { clasicos: 'Los de SOLH', macos: 'Estilo macOS (WhiteSur)', elementary: 'elementary OS' },
};

let imagenPersonal;
let urlPersonal;

const segundosPorIntervalo = { s5: 5, s10: 10, s30: 30, m1: 60, m5: 300, m30: 1800, m60: 3600 };
let rotacion;
let fotoActual;

function urlHttps(valor) {
  try {
    const url = new URL(valor);
    return url.protocol === 'https:' && !url.username && !url.password ? url.href : '';
  } catch { return ''; }
}

function aplicarFoto(foto) {
  const raiz = document.documentElement;
  const anterior = fotoActual;
  fotoActual = foto;
  if (foto) {
    raiz.style.setProperty('--fondo-remoto', `url(${JSON.stringify(urlHttps(foto.url))})`);
  } else {
    raiz.style.removeProperty('--fondo-remoto');
  }
  if (anterior && foto && anterior.url !== foto.url) {
    raiz.style.setProperty('--fondo-anterior', `url(${JSON.stringify(urlHttps(anterior.url))})`);
    // Alternar el nombre de la animación permite iniciarla de nuevo sin forzar el diseño.
    raiz.dataset.fundidoFondo = raiz.dataset.fundidoFondo === 'a' ? 'b' : 'a';
  } else {
    raiz.style.removeProperty('--fondo-anterior');
    delete raiz.dataset.fundidoFondo;
  }
  document.dispatchEvent(new Event('solh:fondo-en-linea'));
}

function rotarFondo() {
  rotacion?.abort();
  aplicarFoto(null);
  const estado = document.documentElement.dataset;
  const coleccion = colecciones[estado.fondo];
  if (!coleccion || !navigator.onLine) return;

  const sesion = rotacion = new AbortController();
  const { signal } = sesion;
  let fotos = [], indice = 0, espera;
  signal.addEventListener('abort', () => clearTimeout(espera), { once: true });
  async function avanzar() {
    let disponible = false;
    try {
      if (!fotos.length) fotos = await fotosDe(coleccion, AbortSignal.any([signal, AbortSignal.timeout(10000)]));
      const foto = fotos[indice];
      if (foto) {
        indice = (indice + 1) % fotos.length;
        const url = urlHttps(foto.url);
        const carga = new Image();
        const limite = setTimeout(() => { carga.removeAttribute('src'); }, 10000);
        const cancelar = () => carga.removeAttribute('src');
        signal.addEventListener('abort', cancelar, { once: true });
        try {
          if (signal.aborted) return;
          if (!url) throw new Error('La imagen no tiene un enlace HTTPS.');
          carga.src = url;
          await carga.decode();
          disponible = true;
          if (!signal.aborted) aplicarFoto(foto);
        } finally {
          clearTimeout(limite);
          signal.removeEventListener('abort', cancelar);
        }
      }
    } catch { /* Se reintenta desde el fondo local. */ }
    if (signal.aborted) return;
    if (!disponible) aplicarFoto(null);
    espera = setTimeout(avanzar, disponible ? segundosPorIntervalo[estado.intervaloFondo] * 1000 : 15000);
  }
  avanzar();
}

async function guardarOLeerImagen(imagen) {
  const base = await new Promise((resolver, rechazar) => {
    const abrir = indexedDB.open('solh-apariencia', 1);
    abrir.onupgradeneeded = () => abrir.result.createObjectStore('fondos');
    abrir.onsuccess = () => resolver(abrir.result);
    abrir.onerror = () => rechazar(abrir.error);
  });
  try {
    return await new Promise((resolver, rechazar) => {
      const transaccion = base.transaction('fondos', imagen ? 'readwrite' : 'readonly');
      const fondos = transaccion.objectStore('fondos');
      const pedido = imagen ? fondos.put(imagen, 'personal') : fondos.get('personal');
      transaccion.oncomplete = () => resolver(pedido.result);
      transaccion.onabort = () => rechazar(transaccion.error);
    });
  } finally { base.close(); }
}

function cargarImagenPersonal(imagen) {
  if (urlPersonal) URL.revokeObjectURL(urlPersonal);
  imagenPersonal = imagen;
  urlPersonal = URL.createObjectURL(imagen.archivo);
  document.documentElement.style.setProperty('--fondo-personal', `url("${urlPersonal}")`);
}

const transparenciaPredeterminada = 30;

function aplicarTransparencia(valor) {
  const porcentaje = /^\d{1,3}$/.test(String(valor)) && Number(valor) <= 100
    ? Number(valor) : transparenciaPredeterminada;
  const raiz = document.documentElement;
  raiz.dataset.transparencias = String(porcentaje);
  raiz.style.setProperty('--transparencia-escritorio', `${porcentaje}%`);
  return porcentaje;
}

function fijarTransparencia(valor) {
  almacen.guardar('transparencias', String(aplicarTransparencia(valor)));
  document.dispatchEvent(new Event('solh:apariencia'));
}

export function iniciarApariencia() {
  const transparenciaGuardada = almacen.leer('transparencias', '');
  aplicarTransparencia(transparenciaGuardada === 'no' ? 0 : transparenciaGuardada);
  for (const [clave, valores] of Object.entries(opciones)) {
    const defecto = Object.keys(valores)[0];
    const valor = almacen.leer(clave, defecto);
    document.documentElement.dataset[clave] = clave === 'fondo' && valor === 'personal'
      ? defecto : Object.hasOwn(valores, valor) ? valor : defecto;
  }
  aplicarTemaIconos(document.documentElement.dataset.iconos);
  rotarFondo();
  window.addEventListener('online', rotarFondo);
  window.addEventListener('offline', rotarFondo);
  guardarOLeerImagen().then(imagen => {
    if (!imagen || imagenPersonal) return;
    cargarImagenPersonal(imagen);
    if (almacen.leer('fondo', '') === 'personal') document.documentElement.dataset.fondo = 'personal';
    document.dispatchEvent(new Event('solh:apariencia'));
  }).catch(() => { /* Montañas queda disponible aunque falle el almacenamiento. */ });
}

export function fijarApariencia(clave, valor) {
  if (!Object.hasOwn(opciones[clave], valor)) return;
  document.documentElement.dataset[clave] = valor;
  almacen.guardar(clave, valor);
  if (clave === 'iconos') aplicarTemaIconos(valor);
  if (clave === 'fondo' || (clave === 'intervaloFondo' && colecciones[document.documentElement.dataset.fondo])) rotarFondo();
  document.dispatchEvent(new Event('solh:apariencia'));
}

export function pintarApariencia(cuerpo, alCerrar) {
  const raiz = h('div', { class: 'aj-apariencia' });
  const estado = document.documentElement.dataset;
  const botones = [];
  const grupos = (clave, titulo, valores) => h('fieldset', {}, h('legend', { texto: titulo }),
    h('div', { class: 'aj-opciones-' + clave }, valores.map(valor => {
      const b = h('button', { type: 'button', class: 'aj-boton', onclick: () => fijarApariencia(clave, valor) },
        clave === 'fondo' ? h('span', { class: 'aj-miniatura', 'data-fondo': valor }) : null, opciones[clave][valor]);
      botones.push({ b, clave, valor });
      return b;
    })));
  const fondoIncluido = grupos('fondo', 'Fondo del escritorio', ['montanas']);
  const fondos = fondoIncluido.querySelector('.aj-opciones-fondo');
  const nombrePersonal = h('span');
  const fondoPersonal = h('button', { type: 'button', class: 'aj-boton aj-fondo-personal', hidden: true,
    onclick: () => fijarApariencia('fondo', 'personal') }, h('span', { class: 'aj-miniatura' }), nombrePersonal);
  botones.push({ b: fondoPersonal, clave: 'fondo', valor: 'personal' });
  const archivo = h('input', { type: 'file', accept: 'image/*', hidden: true });
  const agregar = h('button', { type: 'button', class: 'aj-boton aj-agregar-fondo', texto: 'Elegir imagen…', onclick: () => archivo.click() });
  const mensaje = h('p', { class: 'aj-msg', role: 'status', hidden: true });
  fondos.append(fondoPersonal);
  fondoIncluido.append(agregar, archivo, mensaje);
  archivo.addEventListener('change', async () => {
    const elegido = archivo.files[0];
    archivo.value = '';
    if (!elegido) return;
    agregar.disabled = true;
    mensaje.hidden = true;
    const vista = URL.createObjectURL(elegido);
    try {
      const prueba = new Image();
      prueba.src = vista;
      await prueba.decode();
      const imagen = { nombre: elegido.name, archivo: elegido };
      await guardarOLeerImagen(imagen);
      cargarImagenPersonal(imagen);
      fijarApariencia('fondo', 'personal');
    } catch {
      mensaje.textContent = 'No se pudo abrir o guardar la imagen elegida.';
      mensaje.hidden = false;
    } finally {
      URL.revokeObjectURL(vista);
      agregar.disabled = false;
    }
  });
  const miniaturas = new AbortController();
  const enLinea = h('fieldset', { class: 'aj-fondos-remotos' }, h('legend', { texto: 'Fondos rotativos en línea' }));
  const tarjetas = h('div', { class: 'aj-opciones-fondo' });
  const estadoGaleria = h('small', { class: 'aj-estado-fondo', role: 'status' });
  let consultaGaleria;
  async function verColeccion(coleccion) {
    consultaGaleria?.abort();
    const consulta = consultaGaleria = new AbortController();
    const signal = AbortSignal.any([miniaturas.signal, consulta.signal]);
    if (!navigator.onLine) {
      estadoGaleria.textContent = 'Sin conexión. No se pueden ver los fondos en línea.';
      return;
    }
    estadoGaleria.textContent = `Cargando imágenes de ${coleccion.nombre}…`;
    try {
      const fotos = await fotosDe(coleccion, AbortSignal.any([signal, AbortSignal.timeout(10000)]));
      if (signal.aborted) return;
      const imagenes = fotos.flatMap((foto, i) => {
        const url = urlHttps(foto.url);
        return url ? [{ url, nombre: `${coleccion.nombre} · ${i + 1}${foto.credito && foto.credito !== coleccion.nombre ? ' — ' + foto.credito : ''}` }] : [];
      });
      estadoGaleria.textContent = imagenes.length ? '' : `No hay imágenes disponibles en ${coleccion.nombre}.`;
      if (imagenes.length) mostrarGaleria(imagenes);
    } catch {
      if (!signal.aborted) estadoGaleria.textContent = `No se pudieron cargar las imágenes de ${coleccion.nombre}.`;
    }
  }
  for (const [id, coleccion] of Object.entries(colecciones)) {
    const miniatura = h('img', { class: 'aj-miniatura aj-miniatura-remota', alt: '', hidden: true });
    const hueco = h('span', { class: 'aj-miniatura aj-miniatura-hueco', 'aria-hidden': 'true' }, ico('imagen'));
    const previsualizar = () => {
      if (!navigator.onLine) return;
      fotosDe(coleccion, AbortSignal.any([miniaturas.signal, AbortSignal.timeout(10000)])).then(([primera]) => {
        const url = urlHttps(primera?.miniatura);
        if (url && !miniaturas.signal.aborted) miniatura.src = url;
      }).catch(() => {});
    };
    miniatura.addEventListener('load', () => { miniatura.hidden = false; hueco.hidden = true; });
    miniatura.addEventListener('error', () => { miniatura.hidden = true; hueco.hidden = false; });
    window.addEventListener('online', previsualizar, { signal: miniaturas.signal });
    window.addEventListener('offline', () => {
      miniatura.removeAttribute('src'); miniatura.hidden = true; hueco.hidden = false;
    }, { signal: miniaturas.signal });
    previsualizar();
    const b = h('button', { type: 'button', class: 'aj-boton', onclick: () => fijarApariencia('fondo', id) },
      hueco, miniatura, h('span', { texto: coleccion.nombre }));
    botones.push({ b, clave: 'fondo', valor: id });
    const etiqueta = `Ver imágenes de ${coleccion.nombre}`;
    const ver = h('button', { type: 'button', class: 'aj-boton aj-ver-coleccion', title: etiqueta,
      'aria-label': etiqueta, 'aria-haspopup': 'dialog', onclick: () => verColeccion(coleccion) }, ico('ojo'));
    tarjetas.append(h('div', { class: 'aj-coleccion-fondo' }, b, ver));
  }
  const credito = h('a', { target: '_blank', rel: 'noopener noreferrer', hidden: true });
  const estadoRemoto = h('small', { class: 'aj-estado-fondo', role: 'status', hidden: true });
  enLinea.append(tarjetas, estadoGaleria);
  const selectores = [];
  const selector = (clave, nombre, valores) => {
    const sel = h('select', { class: 'aj-select', onchange: () => fijarApariencia(clave, sel.value) },
      valores.map(valor => h('option', { value: valor, texto: opciones[clave][valor] })));
    selectores.push({ sel, clave });
    return h('label', { class: 'aj-preferencia' }, nombre, sel);
  };
  const transparencia = h('input', { type: 'range', min: '0', max: '100', step: '1',
    'aria-label': 'Transparencia del escritorio', oninput: () => fijarTransparencia(transparencia.value) });
  const porcentajeTransparencia = h('span', { class: 'aj-porcentaje-transparencia', 'aria-hidden': 'true' });
  const intervalo = h('fieldset', { class: 'aj-intervalo-fondo' },
    h('legend', { texto: 'Cambiar imagen cada' }),
    h('div', { class: 'aj-intervalos' }, Object.keys(segundosPorIntervalo).map(valor => {
      const radio = h('input', { type: 'radio', name: 'intervalo-fondo', value: valor,
        onchange: () => fijarApariencia('intervaloFondo', valor) });
      return h('label', {}, radio, h('span', { texto: opciones.intervaloFondo[valor] }));
    })));
  enLinea.append(intervalo, estadoRemoto, credito);
  raiz.append(grupos('tema', 'Tema', ['claro', 'oscuro', 'lh']),
    h('p', { class: 'aj-sub', texto: 'LH: apariencia oscura; las páginas web reciben la preferencia de modo claro.' }),
    fondoIncluido, enLinea,
    selector('dock', 'Tamaño del dock', ['pequeno', 'mediano', 'grande']),
    selector('espacio', 'Espaciado de los controles', ['comodo', 'compacto']),
    selector('iconos', 'Íconos de archivos y aplicaciones', ['clasicos', 'macos', 'elementary']),
    h('label', { class: 'aj-preferencia' }, 'Transparencia',
      h('span', { class: 'aj-medidor-transparencia' }, transparencia, porcentajeTransparencia)),
    h('button', { type: 'button', class: 'aj-boton', texto: 'Restaurar apariencia', onclick: () => {
      for (const [clave, valores] of Object.entries(opciones)) fijarApariencia(clave, Object.keys(valores)[0]);
      fijarTransparencia(transparenciaPredeterminada);
    } }));
  function actualizarFondoRemoto() {
    const elegido = Object.hasOwn(colecciones, estado.fondo);
    intervalo.hidden = !elegido;
    for (const radio of intervalo.querySelectorAll('input')) radio.checked = radio.value === estado.intervaloFondo;
    estadoRemoto.hidden = !elegido || Boolean(fotoActual);
    estadoRemoto.textContent = navigator.onLine ? 'Esperando una imagen. Mientras tanto se muestra Montañas.'
      : 'Sin conexión. Se muestra Montañas.';
    const ficha = urlHttps(fotoActual?.ficha);
    credito.hidden = !elegido || !ficha;
    if (ficha) {
      credito.href = ficha;
      credito.textContent = fotoActual.credito;
    }
  }
  function actualizar() {
    actualizarFondoRemoto();
    fondoPersonal.hidden = !imagenPersonal;
    nombrePersonal.textContent = imagenPersonal?.nombre ?? '';
    fondoPersonal.title = nombrePersonal.textContent;
    for (const { b, clave, valor } of botones) b.setAttribute('aria-pressed', String(estado[clave] === valor));
    for (const { sel, clave } of selectores) sel.value = estado[clave];
    transparencia.value = estado.transparencias ?? transparenciaPredeterminada;
    const porcentaje = `${transparencia.value} %`;
    transparencia.setAttribute('aria-valuetext', porcentaje);
    porcentajeTransparencia.textContent = porcentaje;
  }
  actualizar();
  document.addEventListener('solh:apariencia', actualizar);
  document.addEventListener('solh:fondo-en-linea', actualizarFondoRemoto, { signal: miniaturas.signal });
  alCerrar(() => {
    miniaturas.abort();
    document.removeEventListener('solh:apariencia', actualizar);
  });
  cuerpo.append(h('h2', { texto: 'Apariencia' }), raiz);
}
