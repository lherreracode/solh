// SOLH · shell: Alt+Tab, la vista general de ventanas.
//
// Junta las ventanas de SOLH (viven dentro del escritorio, las maneja main.js) y las nativas que maneja labwc (programas sueltos; las da solhd en
// /api/ventanas). labwc se queda con Alt+Tab y ejecuta `solh-visor --alt-tab`: el visor trae el escritorio al frente y dispara `solh:alt-tab` aquí.
//
// Al abrirse, todas las ventanas de SOLH se achican y se acomodan en una cuadrícula sobre la pantalla principal (son las ventanas de verdad, escaladas con
// `transform`: se ven en vivo). Las nativas quedan detrás del escritorio mientras tanto y aparecen como tarjetas con su icono y título. Cada Tab avanza
// (Mayús+Tab retrocede; también las flechas) y al soltar Alt todas vuelven a su tamaño y lugar de origen, con la elegida al frente. Un clic elige; Esc o un clic
// fuera de las ventanas cancela (todo vuelve como estaba, sin cambiar cuál está al frente).
//
// Soltar Alt: el shell la ve como `keyup`. Wayland no deja a un cliente preguntar si una tecla está apretada, así que con un toque muy rápido (Alt suelta antes de
// que el escritorio pase al frente) el selector espera el próximo Alt.
import { h, ico } from './dom.js';
import { api } from './api.js';

const ANIMACION_MS = 200;
const ESPACIO = 28;   // separación entre celdas y con el borde del área
const ROTULO = 30;    // alto reservado para el nombre debajo de cada miniatura

/** Icono y tono de una ventana nativa según su clase (el app_id de Wayland). */
function aspectoNativa(clase) {
  if (/^ar\.com\.solh\.Navegador/.test(clase)) return { icono: 'browser', tono: 'web' };
  return { icono: 'maximizar', tono: null };
}

/** Columnas y filas para `n` elementos en un área `w`×`h`: la cuadrícula que deja las miniaturas (de proporción ~16:10) más grandes. */
export function cuadricula(n, w, h) {
  let mejor = { columnas: 1, filas: Math.max(1, n), lado: 0 };
  for (let columnas = 1; columnas <= Math.max(1, n); columnas++) {
    const filas = Math.ceil(n / columnas);
    const celdaW = (w - ESPACIO * (columnas + 1)) / columnas;
    const celdaH = (h - ESPACIO * (filas + 1)) / filas - ROTULO;
    const lado = Math.min(celdaW, celdaH * 1.6);
    if (lado > mejor.lado) mejor = { columnas, filas, lado };
  }
  return mejor;
}

const sinMovimiento = () => window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;

/**
 * @param {{ internas: () => {id: string, titulo: string, nodo?: HTMLElement, icono?: string, tono?: string, estilo?: string}[], enfocar: (id: string) => void, area?: () => ({x: number, y: number, w: number, h: number} | null) }} opciones
 *   `internas`: las ventanas de SOLH abiertas, de la más reciente (la activa) a la más vieja, con su nodo. `enfocar`: pone una al frente. `area`: el área de la
 *   pantalla principal (con varios monitores la vista general va en ella, no repartida en todo el escritorio).
 */
export function iniciarAlternador({ internas, enfocar, area = () => null }) {
  let abierto = false;
  let lista = [];
  let indice = 0;
  let pedido = 0; // descarta respuestas de una apertura anterior
  let movido = false; // el usuario ya eligió con Tab o las flechas: la llegada de las nativas no le cambia la selección
  let inicio = { atras: false, desdeFuera: false };
  /** Estilos en línea que tenían las ventanas antes de achicarlas, para devolverlos tal cual. */
  const originales = new Map();
  /** Ventanas que están volviendo a su lugar (animación en curso) y los estilos que se les devuelven al terminar. */
  const volviendo = new Map();

  const capa = h('div', { class: 'alternador-vista', hidden: true, role: 'listbox', 'aria-label': 'Ventanas abiertas',
    onpointerdown: e => { if (e.target === capa) { e.preventDefault(); cerrar(); } } });
  document.body.append(capa);
  // Oscurece el escritorio detrás de las ventanas (va dentro de la zona de ventanas, debajo de todas).
  const fondo = h('div', { class: 'alternador-fondo', 'aria-hidden': 'true' });

  function zonaVentanas() { return document.getElementById('apps'); }
  function areaVista() {
    const a = area();
    if (a) return a;
    const r = zonaVentanas()?.getBoundingClientRect();
    return r ? { x: r.x, y: r.y, w: r.width, h: r.height } : { x: 0, y: 0, w: innerWidth, h: innerHeight };
  }

  /** Achica y acomoda las ventanas, y dibuja encima los rectángulos que se eligen. */
  function pintar() {
    if (!lista.length) { capa.hidden = true; return; }
    const a = areaVista();
    const { columnas, filas } = cuadricula(lista.length, a.w, a.h);
    const celdaW = (a.w - ESPACIO * (columnas + 1)) / columnas;
    const celdaH = (a.h - ESPACIO * (filas + 1)) / filas;
    const transicion = sinMovimiento() ? 'none' : `transform ${ANIMACION_MS}ms ease-out`;
    const zona = zonaVentanas();
    if (zona && fondo.parentNode !== zona) zona.prepend(fondo);
    capa.hidden = false;
    capa.replaceChildren(...lista.map((v, i) => {
      const fila = Math.floor(i / columnas);
      // La última fila, si está incompleta, va centrada.
      const enFila = fila === filas - 1 ? lista.length - fila * columnas : columnas;
      const sobra = (columnas - enFila) * (celdaW + ESPACIO) / 2;
      const cx = a.x + ESPACIO + sobra + (i % columnas) * (celdaW + ESPACIO) + celdaW / 2;
      const cy = a.y + ESPACIO + fila * (celdaH + ESPACIO) + (celdaH - ROTULO) / 2;
      let caja;
      if (v.nodo) {
        if (!originales.has(v.nodo)) {
          const s = v.nodo.style;
          originales.set(v.nodo, volviendo.get(v.nodo) ?? { transform: s.transform, transformOrigin: s.transformOrigin, transition: s.transition });
          volviendo.delete(v.nodo);
        }
        // Medida sin la transformación actual: el tamaño y lugar de origen.
        const previa = v.nodo.style.transform;
        v.nodo.style.transition = 'none'; v.nodo.style.transform = '';
        const r = v.nodo.getBoundingClientRect();
        v.nodo.style.transform = previa;
        void v.nodo.offsetWidth; // aplica el estado actual antes de animar hacia el nuevo
        const escala = Math.min(1, celdaW / r.width, (celdaH - ROTULO) / r.height);
        caja = { x: cx - r.width * escala / 2, y: cy - r.height * escala / 2, w: r.width * escala, h: r.height * escala };
        Object.assign(v.nodo.style, { transition: transicion, transformOrigin: '0 0', transform: `translate(${caja.x - r.x}px, ${caja.y - r.y}px) scale(${escala})` });
      } else {
        // Ventana nativa: tarjeta del tamaño de una miniatura.
        const w = Math.min(celdaW, (celdaH - ROTULO) * 1.6, 420), alto = w / 1.6;
        caja = { x: cx - w / 2, y: cy - alto / 2, w, h: alto };
      }
      return h('button', {
        type: 'button', class: 'alternador-ventana' + (v.nodo ? '' : ' nativa'), role: 'option', 'aria-selected': String(i === indice), tabindex: '-1',
        title: v.titulo, style: `left:${caja.x}px;top:${caja.y}px;width:${caja.w}px;height:${caja.h}px`,
        onpointerdown: e => e.preventDefault(),
        onclick: () => { indice = i; confirmar(); },
      }, v.nodo ? null : h('span', { class: 'menu-icono', 'data-tono': v.tono ?? null, style: v.estilo ?? null }, ico(v.icono ?? 'maximizar')),
      h('span', { class: 'alternador-rotulo' },
        v.nodo ? h('span', { class: 'menu-icono', 'data-tono': v.tono ?? null, style: v.estilo ?? null }, ico(v.icono ?? 'maximizar')) : null,
        h('span', { class: 'alternador-nombre', texto: v.titulo })));
    }));
  }

  /** Marca la elegida sin volver a acomodar nada. */
  function marcar() {
    [...capa.children].forEach((b, i) => b.setAttribute('aria-selected', String(i === indice)));
  }

  /** Devuelve todas las ventanas a su tamaño y lugar de origen. */
  function restaurar() {
    const animar = !sinMovimiento();
    for (const [nodo, o] of originales) {
      nodo.style.transition = animar ? `transform ${ANIMACION_MS}ms ease-out` : 'none';
      nodo.style.transform = o.transform;
      volviendo.set(nodo, o);
      const fin = () => {
        if (volviendo.get(nodo) !== o) return; // se volvió a achicar antes de terminar
        volviendo.delete(nodo);
        nodo.style.transition = o.transition; nodo.style.transformOrigin = o.transformOrigin;
      };
      if (animar) setTimeout(fin, ANIMACION_MS + 30); else fin();
    }
    originales.clear();
    fondo.remove();
  }

  // Dónde empieza la selección. Desde el escritorio: la ventana siguiente a la activa (la de antes, como en cualquier Alt+Tab), o la última con Mayús.
  // Desde una ventana nativa (el foco lo tenía el navegador): la primera, que es la de arriba del escritorio.
  function indiceInicial() {
    if (!lista.length) return 0;
    if (inicio.desdeFuera) return 0;
    return inicio.atras ? lista.length - 1 : Math.min(1, lista.length - 1);
  }

  function mover(paso) {
    movido = true;
    if (!lista.length) return;
    indice = (indice + paso + lista.length) % lista.length;
    marcar();
  }

  function cerrar() {
    abierto = false;
    pedido++;
    capa.hidden = true;
    capa.replaceChildren();
    lista = [];
    restaurar();
  }

  function confirmar() {
    if (!abierto) return;
    const elegida = lista[indice];
    cerrar();
    if (!elegida) return;
    if (elegida.nativa) {
      api('/api/ventanas/activar', { metodo: 'POST', params: { id: String(elegida.id) } }).catch(e => console.error('No se pudo activar la ventana:', e));
    } else {
      enfocar(elegida.id);
    }
  }

  async function abrir(desde) {
    abierto = true;
    movido = false;
    inicio = desde;
    const n = ++pedido;
    lista = internas().map(v => ({ ...v, nativa: false }));
    indice = indiceInicial();
    pintar();
    let nativas = [];
    try { nativas = (await api('/api/ventanas')).ventanas ?? []; } catch { /* sin solhd: solo las de SOLH */ }
    if (!abierto || n !== pedido || !nativas.length) return;
    lista.push(...nativas.map(v => ({ id: v.id, titulo: v.titulo || 'Ventana', nativa: true, ...aspectoNativa(v.clase ?? '') })));
    if (!movido) indice = indiceInicial();
    pintar();
  }

  window.addEventListener('solh:alt-tab', e => {
    const d = e.detail ?? {};
    if (!abierto) abrir({ atras: Boolean(d.atras), desdeFuera: Boolean(d.desdeFuera) });
    else mover(d.atras ? -1 : 1);
  });

  // Con la vista abierta el teclado es suyo: no llega a las ventanas de abajo.
  document.addEventListener('keydown', e => {
    if (!abierto) return;
    const acciones = {
      Tab: () => mover(e.shiftKey ? -1 : 1), ArrowRight: () => mover(1), ArrowDown: () => mover(1), ArrowLeft: () => mover(-1), ArrowUp: () => mover(-1),
      Enter: confirmar, ' ': confirmar, Escape: cerrar,
    };
    const accion = acciones[e.key];
    if (accion || e.key !== 'Alt') { e.preventDefault(); e.stopPropagation(); }
    accion?.();
  }, true);
  document.addEventListener('keyup', e => {
    if (!abierto) return;
    e.preventDefault(); e.stopPropagation();
    if (e.key === 'Alt' || e.key === 'Meta' || e.key === 'AltGraph') confirmar();
  }, true);
  // Que otra ventana tome el foco cancela.
  window.addEventListener('blur', () => { if (abierto) cerrar(); });
  // Si cambia el tamaño de la pantalla con la vista abierta, se reacomoda.
  window.addEventListener('resize', () => { if (abierto) pintar(); });
}
