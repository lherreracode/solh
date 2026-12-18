// Componentes reutilizables de la interfaz (etapa 16). Todos construyen HTML real con createElement/textContent:
// ningún dato del perfil se interpola como HTML, por lo que una importación maliciosa no puede ejecutar código.
import { h, svg, vaciar } from './dom.js';

const TRAZOS = Object.freeze({
  avion: 'M8 1 L10 7 L15 10 L10 11 L8 15 L6 11 L1 10 L6 7 Z',
  medalla: 'M5 1 h6 v3 a3 3 0 0 1 -6 0 Z M5 1 L2 0 v5 a6 6 0 0 0 3 5 M11 1 L14 0 v5 a6 6 0 0 1 -3 5 M6 12 h4 v3 H6 Z',
  candado: 'M4 7 V5 a4 4 0 0 1 8 0 v2 M3 7 h10 v8 H3 Z M7 10 h2 v3 H7 Z',
  estrella: 'M8 1 L10 6 L15 6 L11 9 L13 14 L8 11 L3 14 L5 9 L1 6 L6 6 Z',
  engranaje: 'M7 1 h2 l.4 2 1.6.7 1.7-1.1 1.4 1.4-1.1 1.7.7 1.6 2 .4v2l-2 .4-.7 1.6 1.1 1.7-1.4 1.4-1.7-1.1-1.6.7L9 15H7l-.4-2-1.6-.7-1.7 1.1-1.4-1.4 1.1-1.7-.7-1.6L1 9V7l2-.4.7-1.6L2.6 3.3 4 1.9l1.7 1.1L7.3 2.3 Z',
  flecha: 'M3 8 h9 M9 4 l4 4 -4 4',
  atras: 'M13 8 H4 M7 4 L3 8 l4 4',
  pausa: 'M4 2 h3 v12 H4 Z M9 2 h3 v12 H9 Z',
  sonido: 'M2 6 h3 l4-3 v10 l-4-3 H2 Z M11 5 a4 4 0 0 1 0 6',
  ojo: 'M1 8 a7 4 0 0 1 14 0 a7 4 0 0 1 -14 0 Z M6 8 a2 2 0 0 1 4 0 a2 2 0 0 1 -4 0 Z',
  reloj: 'M8 1 a7 7 0 1 1 0 14 A7 7 0 0 1 8 1 Z M8 4 v4 l3 2',
  diana: 'M8 1 a7 7 0 1 1 0 14 A7 7 0 0 1 8 1 Z M8 4 a4 4 0 1 1 0 8 a4 4 0 0 1 0 -8 Z M8 7 a1 1 0 1 1 0 2 a1 1 0 0 1 0 -2 Z',
  jefe: 'M1 12 l2-6 3 3 2-8 2 8 3-3 2 6 Z',
  tropa: 'M4 3 a2 2 0 1 1 4 0 a2 2 0 0 1 -4 0 Z M8 3 a2 2 0 1 1 4 0 a2 2 0 0 1 -4 0 Z M2 14 v-3 a6 6 0 0 1 12 0 v3 Z',
  rizo: 'M14 6 a6 6 0 1 0 -2 6 M12 2 v4 h-4',
  premio: 'M5 2 h6 l2 3 -5 9 -5-9 Z M5 2 l3 4 3-4 M3 5 h10',
  guardar: 'M2 2 h10 v12 H2 Z M5 2 v5 h6 V2 M5 13 v-4 h6 v4',
});

/** Icono SVG inline, sin red y con aria-hidden (el texto accesible lo aporta el componente que lo contiene). */
export const icono = (nombre, tamano = 16) => svg(TRAZOS[nombre] ?? TRAZOS.estrella, tamano);

/** Botón con variante visual y etiqueta accesible. */
export function boton({ etiqueta, texto = etiqueta, variante = '', icono: nombre = null, deshabilitado = false, titulo = null, aria = {}, id = null } = {}, alPulsar) {
  const b = h('button', {
    type: 'button', id, class: `lh-boton${variante ? ' lh-boton--' + variante : ''}`,
    texto, disabled: deshabilitado, title: titulo, aria,
  });
  if (nombre) b.prepend(icono(nombre));
  if (typeof alPulsar === 'function') b.addEventListener('click', alPulsar);
  return b;
}

/** Panel con cabecera opcional. */
export function panel(titulo, ...hijos) {
  const p = h('section', { class: 'lh-panel' });
  if (titulo) p.append(h('h3', { texto: titulo }));
  p.append(...hijos.flat().filter(Boolean));
  return p;
}

/** Tarjeta seleccionable: botón real, con estado accesible y texto de condición. */
export function tarjeta({ titulo, texto = '', imagen = null, seleccionada = false, bloqueada = false, insignia = null, aria = {} } = {}, alPulsar) {
  const n = h('button', {
    type: 'button', class: 'lh-tarjeta', dataset: { seleccionada, bloqueada },
    aria: { pressed: !!seleccionada, disabled: !!bloqueada, ...aria },
  });
  if (imagen) n.append(h('img', { src: imagen, alt: '', decoding: 'async' }));
  n.append(h('strong', { texto: titulo }));
  if (texto) n.append(h('span', { class: 'lh-texto-suave', texto }));
  if (insignia) n.append(insignia);
  if (typeof alPulsar === 'function') n.addEventListener('click', alPulsar);
  return n;
}

/** Indicador con icono y texto (el estado nunca depende solo del color). */
export function indicador(texto, { icono: nombre = null, tipo = '' } = {}) {
  const n = h('span', { class: 'lh-indicador', dataset: { tipo } });
  if (nombre) n.append(icono(nombre));
  n.append(document.createTextNode(texto));
  return n;
}

/** Barra de progreso accesible con valor numérico visible. */
export function barra({ etiqueta, valor = 0, max = 100, texto = null } = {}) {
  const pct = max > 0 ? Math.max(0, Math.min(100, Math.round(valor / max * 100))) : 0;
  return h('div', { class: 'lh-barra', role: 'progressbar', aria: { valuemin: 0, valuemax: max, valuenow: Math.min(max, Math.max(0, valor)), label: etiqueta } },
    h('div', { class: 'lh-fila', texto: etiqueta }, h('span', { class: 'lh-crecer' }), h('span', { texto: texto ?? `${pct} %` })),
    h('div', { class: 'lh-barra__pista' }, h('div', { class: 'lh-barra__relleno', estilo: { width: `${pct}%` } })));
}

/** Medalla: categoría, estado y nombre; se distingue por borde, icono y texto, no solo por color. */
export function medalla(id, nombre, categoria, obtenida = false) {
  return h('span', { class: 'lh-medalla', dataset: { categoria, obtenida }, title: nombre }, icono(obtenida ? 'medalla' : 'candado', 13), document.createTextNode(nombre));
}

/** Selector con etiqueta asociada. */
export function selector({ etiqueta, opciones = [], valor, id, onChange } = {}) {
  const s = h('select', { id });
  for (const op of opciones) {
    const o = h('option', { value: op.valor, texto: op.etiqueta });
    if (op.valor === valor) o.selected = true;
    s.append(o);
  }
  if (typeof onChange === 'function') s.addEventListener('change', () => onChange(s.value));
  return h('label', { class: 'lh-selector', for: id }, document.createTextNode(etiqueta), s);
}

/** Control de configuración: interruptor (checkbox), deslizador (range), texto o tecla. */
export function controlConfiguracion({ etiqueta, tipo = 'bool', valor, opciones = [], min = 0, max = 1, paso = 0.1, id, onChange } = {}) {
  let entrada;
  if (tipo === 'bool') {
    entrada = h('input', { type: 'checkbox', id, checked: !!valor });
    entrada.addEventListener('change', () => onChange(entrada.checked));
  } else if (tipo === 'range') {
    entrada = h('input', { type: 'range', id, min, max, step: paso, value: valor });
    const salida = h('output', { texto: `${Math.round(Number(valor) * 100)} %`, for: id });
    entrada.addEventListener('input', () => { salida.textContent = `${Math.round(Number(entrada.value) * 100)} %`; onChange(Number(entrada.value)); });
    return h('div', { class: 'lh-control' }, h('label', { for: id, texto: etiqueta }), h('div', { class: 'lh-fila' }, entrada, salida));
  } else if (tipo === 'select') {
    return selector({ etiqueta, opciones, valor, id, onChange });
  } else {
    entrada = h('input', { type: 'text', id, value: valor, maxlength: 24, autocomplete: 'off' });
    entrada.addEventListener('keydown', e => { e.preventDefault(); const tecla = e.key === ' ' ? ' ' : e.key; entrada.value = tecla; onChange(tecla); });
  }
  return h('label', { class: 'lh-control lh-fila', for: id }, entrada, document.createTextNode(etiqueta));
}

/** Pestañas con roles ARIA y navegación por flechas. */
export function pestanas({ items = [], activa = items[0]?.id, onCambiar } = {}) {
  const n = h('div', { class: 'lh-pestanas', role: 'tablist', aria: { label: 'Secciones' } });
  const botones = items.map(item => {
    const b = h('button', { type: 'button', role: 'tab', id: `lh-pestana-${item.id}`, texto: item.nombre, aria: { selected: item.id === activa, controls: `lh-panel-${item.id}` }, tabIndex: item.id === activa ? 0 : -1 });
    b.addEventListener('click', () => seleccionar(item.id));
    b.addEventListener('keydown', e => {
      const i = items.findIndex(x => x.id === item.id);
      if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
      e.preventDefault();
      const destino = items[(i + (e.key === 'ArrowRight' ? 1 : items.length - 1)) % items.length];
      seleccionar(destino.id);
      n.querySelector(`#lh-pestana-${destino.id}`)?.focus();
    });
    return b;
  });
  function seleccionar(id) {
    for (const item of items) {
      const b = n.querySelector(`#lh-pestana-${item.id}`);
      if (!b) continue;
      b.setAttribute('aria-selected', String(item.id === id));
      b.tabIndex = item.id === id ? 0 : -1;
    }
    if (typeof onCambiar === 'function') onCambiar(id);
  }
  n.append(...botones);
  return n;
}

/** Migas/navegación de pantallas: botones reales con aria-current. */
export function navegacion(items = [], actual, onIr) {
  const n = h('nav', { class: 'lh-nav', aria: { label: 'Navegación de pantallas' } });
  for (const item of items) {
    const b = h('button', { type: 'button', texto: item.nombre ?? item.id, aria: { current: item.id === actual ? 'page' : null } });
    b.addEventListener('click', () => onIr(item.id));
    n.append(b);
  }
  return n;
}

/** Tooltip accesible: se muestra al enfocar o pasar el ratón y se anuncia con aria-describedby. */
export function tooltip(nodo, mensaje) {
  const id = 'lh-tip-' + Math.random().toString(36).slice(2, 9);
  const caja = h('span', { class: 'lh-tooltip__caja', id, role: 'tooltip', texto: mensaje });
  nodo.classList.add('lh-tooltip');
  nodo.setAttribute('aria-describedby', id);
  nodo.append(caja);
  const mostrar = () => { caja.style.display = 'block'; };
  const ocultar = () => { caja.style.display = 'none'; };
  ocultar();
  nodo.addEventListener('mouseenter', mostrar);
  nodo.addEventListener('mouseleave', ocultar);
  nodo.addEventListener('focusin', mostrar);
  nodo.addEventListener('focusout', ocultar);
  return nodo;
}

/** Gestor de avisos: región aria-live y notificaciones caducables con temporizadores controlados. */
export function notificaciones(contenedor) {
  const zona = h('div', { class: 'lh-avisos', role: 'status', aria: { live: 'polite', atomic: false } });
  contenedor.append(zona);
  const temporizadores = new Set();
  function avisar(mensaje, { tipo = 'info', duracion = 3600, icono: nombre = null } = {}) {
    const n = h('div', { class: 'lh-aviso', dataset: { tipo } });
    if (nombre) n.append(icono(nombre));
    n.append(document.createTextNode(mensaje));
    zona.append(n);
    if (duracion > 0) {
      const t = setTimeout(() => { n.remove(); temporizadores.delete(t); }, duracion);
      temporizadores.add(t);
    }
    return n;
  }
  function limpiar() {
    for (const t of temporizadores) clearTimeout(t);
    temporizadores.clear();
    vaciar(zona);
  }
  return { zona, avisar, limpiar };
}

/** Diálogo modal: atrapa el foco, cierra con Escape y devuelve el foco al elemento previo. */
export function dialogo(contenedor, { titulo, mensaje, acciones = [], icono: nombre = null } = {}) {
  const anterior = document.activeElement;
  const fondo = h('div', { class: 'lh-dialogo-fondo' });
  const caja = h('div', { class: 'lh-dialogo', role: 'dialog', aria: { modal: true, labelledby: 'lh-dialogo-titulo', describedby: 'lh-dialogo-mensaje' } });
  const tituloN = h('h2', { id: 'lh-dialogo-titulo', texto: titulo });
  const mensajeN = h('p', { id: 'lh-dialogo-mensaje', texto: mensaje });
  caja.append(tituloN, mensajeN);
  const fila = h('div', { class: 'lh-dialogo__acciones' });
  let cerrar = () => {};
  for (const a of acciones) {
    fila.append(boton({ etiqueta: a.etiqueta, variante: a.variante ?? '', icono: a.icono ?? null }, () => { const r = a.accion?.(); cerrar(); if (typeof r === 'function') r(); }));
  }
  caja.append(fila);
  fondo.append(caja);
  contenedor.append(fondo);
  function tecla(e) {
    if (e.key === 'Escape') { e.preventDefault(); cerrar(); return; }
    if (e.key !== 'Tab') return;
    const enfocables = [...caja.querySelectorAll('button:not([disabled]), select, input:not([disabled])')];
    if (!enfocables.length) return;
    const primero = enfocables[0], ultimo = enfocables.at(-1);
    if (e.shiftKey && document.activeElement === primero) { e.preventDefault(); ultimo.focus(); }
    else if (!e.shiftKey && document.activeElement === ultimo) { e.preventDefault(); primero.focus(); }
  }
  document.addEventListener('keydown', tecla, true);
  cerrar = () => {
    document.removeEventListener('keydown', tecla, true);
    fondo.remove();
    if (anterior?.isConnected) anterior.focus();
  };
  (caja.querySelector('button') ?? caja).focus?.();
  return { cerrar, caja };
}

/** Confirmación: diálogo con Cancelar (por omisión) y Aceptar; exige decisión explícita para borrar. */
export function confirmacion(contenedor, { titulo = 'Confirmar', mensaje = '', aceptar = 'Aceptar', cancelar = 'Cancelar', peligro = false } = {}) {
  return new Promise(resolver => {
    let resuelto = false;
    const d = dialogo(contenedor, {
      titulo, mensaje, acciones: [
        { etiqueta: cancelar, accion: () => { if (!resuelto) { resuelto = true; resolver(false); } } },
        { etiqueta: aceptar, variante: peligro ? 'peligro' : 'principal', accion: () => { if (!resuelto) { resuelto = true; resolver(true); } } },
      ],
    });
    // Si se cierra con Escape se considera cancelación.
    const original = d.cerrar;
    d.cerrar = () => { if (!resuelto) { resuelto = true; resolver(false); } original(); };
  });
}

/** Lienzo de previsualización: resolución lógica 240×320 (o la que se pida) y escala entera, sin deformar. */
export function vistaCanvas({ ancho = 240, alto = 320, escala = 2, clase = '' } = {}) {
  const marco = h('div', { class: `lh-vista ${clase}`.trim() });
  const c = h('canvas', { width: ancho * escala, height: alto * escala, aria: { hidden: true } });
  const ctx = c.getContext('2d');
  ctx.imageSmoothingEnabled = false;
  ctx.setTransform(escala, 0, 0, escala, 0, 0);
  marco.append(c);
  return { marco, lienzo: c, ctx, ancho, alto, escala };
}

export { h, svg, vaciar };
