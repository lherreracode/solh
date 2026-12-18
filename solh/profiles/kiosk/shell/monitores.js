// Varios monitores: el shell es una sola página que abarca todo el escritorio (la ventana del visor, que se agranda al rectángulo de todos los monitores).
// Aquí se lee dónde está cada monitor (solhd: /api/ajustes/monitores) y se reparte el trabajo: el fondo se dibuja en cada uno, ajustado a su tamaño; el panel, el dock,
// los menús, los avisos y los diálogos quedan solo en la pantalla principal (CSS en monitores.css); las ventanas usan todo el escritorio.
// Con un solo monitor no hace nada. Si lo que informa el servidor no coincide con el tamaño real de la página (p. ej. el kiosco no abarca todo), se ignora y se
// trabaja como con un solo monitor: es preferible a dibujar menús donde no se ven.
import { api } from './api.js';

const R = document.documentElement;
let lista = [];       // monitores [{ nombre, x, y, ancho, alto, primario }]
let firma = '';
let escuchas = [];

const principal = () => lista.find(m => m.primario) ?? lista[0] ?? null;

/** Los monitores activos (vacío con un solo monitor). */
export const monitores = () => (R.hasAttribute('data-multimonitor') ? lista.slice() : []);

/** El monitor que contiene el centro de un rectángulo (el principal si ninguno lo contiene). */
export function monitorDe(rect) {
  const cx = rect.x + rect.w / 2, cy = rect.y + rect.h / 2;
  return monitores().find(m => cx >= m.x && cx < m.x + m.ancho && cy >= m.y && cy < m.y + m.alto) ?? principal();
}

/** Área de trabajo de un monitor: el monitor entero, menos el panel (y el dock, si es el principal). */
export function areaDe(m) {
  const css = getComputedStyle(R);
  const panel = parseFloat(css.getPropertyValue('--panel-alto'));
  const dock = parseFloat(css.getPropertyValue('--dock-alto'));
  const esPrincipal = m === principal();
  const superior = esPrincipal ? (Number.isFinite(panel) ? panel : 34) : 0;
  const inferior = esPrincipal ? (Number.isFinite(dock) ? dock : 84) : 0;
  return { x: m.x, y: m.y + superior, w: m.ancho, h: m.alto - superior - inferior };
}

/** Área de trabajo de la principal: donde abren las ventanas nuevas. Con un solo monitor, null (manda el CSS de siempre). */
export function areaPrincipal() {
  return R.hasAttribute('data-multimonitor') ? areaDe(principal()) : null;
}

function aplicar(l) {
  const p = l.find(m => m.primario) ?? l[0];
  R.style.setProperty('--mx', p.x + 'px'); R.style.setProperty('--my', p.y + 'px'); R.style.setProperty('--mw', p.ancho + 'px'); R.style.setProperty('--mh', p.alto + 'px');
  R.style.setProperty('--ext-der', Math.max(0, innerWidth - (p.x + p.ancho)) + 'px');
  R.style.setProperty('--ext-ab', Math.max(0, innerHeight - (p.y + p.alto)) + 'px');
  R.setAttribute('data-multimonitor', String(l.length));
  const escritorio = document.querySelector('.escritorio');
  escritorio?.querySelectorAll('.fondo-monitor').forEach(n => n.remove());
  for (const m of l) {
    const f = document.createElement('div');
    f.className = 'fondo-monitor';
    f.style.cssText = `left:${m.x}px;top:${m.y}px;width:${m.ancho}px;height:${m.alto}px`;
    escritorio?.prepend(f);
  }
}

function quitar() {
  for (const k of ['--mx', '--my', '--mw', '--mh', '--ext-der', '--ext-ab']) R.style.removeProperty(k);
  R.removeAttribute('data-multimonitor');
  document.querySelectorAll('.fondo-monitor').forEach(n => n.remove());
}

/** ¿La lista cabe en la página? Los monitores deben estar dentro del tamaño real de la ventana (si no, el kiosco no abarca todo el escritorio). */
const cabe = l => l.every(m => m.x >= 0 && m.y >= 0 && m.x + m.ancho <= innerWidth + 2 && m.y + m.alto <= innerHeight + 2);

let enVuelo = null;
export function actualizarMonitores() {
  if (enVuelo) return enVuelo;
  enVuelo = (async () => {
    try {
      const r = await api('/api/ajustes/monitores').catch(() => null);
      const l = r?.disponible ? (r.monitores ?? []) : [];
      const nueva = l.length >= 2 && cabe(l) ? l : [];
      const f = JSON.stringify([nueva, innerWidth, innerHeight]);
      if (f === firma) return;
      firma = f;
      lista = nueva;
      if (nueva.length) aplicar(nueva); else quitar();
      escuchas.forEach(fn => { try { fn(nueva); } catch { /* una escucha rota no debe frenar a las demás */ } });
    } finally { enVuelo = null; }
  })();
  return enVuelo;
}

/** Avisa cuando cambia la disposición (se conectó o se quitó un monitor, o se cambió la principal). */
export const alCambiar = fn => { escuchas.push(fn); };

export async function iniciarMonitores() {
  await actualizarMonitores();
  let tRedimension = 0;
  addEventListener('resize', () => { clearTimeout(tRedimension); tRedimension = setTimeout(actualizarMonitores, 150); });
  // Respaldo: conectar o quitar un monitor también cambia el tamaño de la página (eso ya lo atiende `resize`), pero la principal solo se sabe preguntando. Con un solo monitor
  // basta cada 10 s; con varios, cada 3 s. No se pregunta mientras la página está oculta.
  const sondear = async () => {
    if (!document.hidden) await actualizarMonitores();
    setTimeout(sondear, lista.length ? 3000 : 10000);
  };
  setTimeout(sondear, 3000);
}
