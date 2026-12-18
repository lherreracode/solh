// Utilidades de DOM y formato. Sin dependencias.
const SVG = 'http://www.w3.org/2000/svg';
export const $ = (selector, raiz = document) => raiz.querySelector(selector);

/** Crea un elemento. `texto` fija textContent; `onXxx` añade un evento; los valores false/null se ignoran. */
export function h(etiqueta, atributos = {}, ...hijos) {
  const nodo = document.createElement(etiqueta);
  for (const [clave, valor] of Object.entries(atributos)) {
    if (valor === false || valor == null) continue;
    if (clave === 'texto') nodo.textContent = valor;
    else if (clave.startsWith('on')) nodo.addEventListener(clave.slice(2).toLowerCase(), valor);
    else nodo.setAttribute(clave, valor === true ? '' : valor);
  }
  nodo.append(...hijos.flat().filter(x => x != null && x !== false));
  return nodo;
}

export function ico(nombre, clase = '') {
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('class', ('ico ' + clase).trim());
  const uso = document.createElementNS(SVG, 'use');
  uso.setAttribute('href', '#i-' + nombre);
  svg.append(uso);
  return svg;
}

/** Evento que lanza Archivos al soltar su arrastre fuera de un gestor (terminal, Editor, agentes). Burbujea desde el elemento
 *  bajo el puntero; `detail`: `{ rutas, carpetas }` con rutas absolutas. El primero que lo atiende llama a `stopPropagation()`. */
export const SOLTAR_RUTAS = 'solh:soltar-rutas';
/** While a Files drag moves, it bubbles up from the element under the pointer; `detail`: `{ x, y, n }` (pointer and file count). Whoever shows its own feedback
 *  (a web view, which hides the shell's drag badge) calls `preventDefault()` and sets `detail.receptor` to itself; it gets `ARRASTRE_FIN` when the drag leaves it or ends. */
export const ARRASTRE_SOBRE = 'solh:arrastre-sobre';
export const ARRASTRE_FIN = 'solh:arrastre-fin';

// Caracteres de control: readline los toma como teclas aunque vayan entre comillas (Ctrl+U borra la línea con la comilla de apertura, Enter la
// ejecuta), así que soltar un archivo con un nombre armado podía ejecutar un comando. Cada uno va como `?`, el comodín de cualquier shell POSIX:
// la ruta sigue llevando al archivo y a la terminal no llega ninguna tecla.
const CONTROL = /[\x00-\x1f\x7f-\x9f]/;
/** Ruta lista para pegar en una shell: entre comillas simples si hace falta. */
export function citarRuta(r) {
  if (/^[\w@%+=:,./-]+$/.test(r)) return r;
  if (!r) return "''";
  return r.split(CONTROL).map(p => (p ? `'${p.replace(/'/g, `'\\''`)}'` : '')).join('?');
}

export function cambiarIco(svg, nombre) {
  svg.firstElementChild.setAttribute('href', '#i-' + nombre);
}

const numero = (n, decimales) => n.toLocaleString('es', { minimumFractionDigits: 0, maximumFractionDigits: decimales });

/** 1536 → "1,5 KB". Con `decimales` se fija el máximo de decimales. */
export function bytes(n, decimales) {
  if (n == null || !Number.isFinite(n)) return '—';
  const unidades = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];
  let i = 0;
  while (n >= 1024 && i < unidades.length - 1) { n /= 1024; i++; }
  const d = decimales ?? (i === 0 || n >= 100 ? 0 : n >= 10 ? 1 : 1);
  return numero(n, d) + ' ' + unidades[i];
}
export const tasa = n => (n == null ? '…' : bytes(n, 0) + '/s');
export const tasaRed = n => Number.isFinite(n) ? numero(n * 8 / 1_000_000, 3) + ' Mb/s' : '…';

export function hace(ms) {
  const s = Math.max(0, Math.round(ms / 1000));
  if (s < 60) return 'hace un momento';
  const m = Math.round(s / 60);
  if (m < 60) return `hace ${m} min`;
  const horas = Math.round(m / 60);
  if (horas < 24) return `hace ${horas} h`;
  const dias = Math.round(horas / 24);
  return dias < 60 ? `hace ${dias} ${dias === 1 ? 'día' : 'días'}` : `hace ${Math.round(dias / 30)} meses`;
}

export const almacen = {
  leer(clave, defecto) { try { const v = localStorage.getItem('solh.' + clave); return v === null ? defecto : v; } catch { return defecto; } },
  guardar(clave, valor) { try { localStorage.setItem('solh.' + clave, valor); } catch { /* sin almacenamiento */ } },
};

// Hora siempre en 24 h y con "hs" detrás: "14:05 hs" o, con segundos, "14:05:09 hs".
const fmtHora = new Intl.DateTimeFormat('es', { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' });
const fmtHoraSeg = new Intl.DateTimeFormat('es', { hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23' });
export const horaHs = (fecha, segundos = false) => (segundos ? fmtHoraSeg : fmtHora).format(fecha) + ' hs';
