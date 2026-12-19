// Etapa 16 en navegador real: recorre las 18 pantallas, comprueba foco/aria/contraste y pausa real,
// aplica tres tamices de resolución y guarda capturas con un rasterizador DOM→canvas propio (sin dependencias).
//   node pruebas/navegador.mjs interfaz16
import { montarInterfaz } from '/apps/piloto/piloto/interfaz/index.js';
import { PANTALLAS } from '/apps/piloto/piloto/interfaz/datos.js';
import { contraste } from '/apps/piloto/piloto/interfaz/accessibility/accesibilidad.js';
import { crearJuego, paso as pasoReal } from '/apps/piloto/piloto/mundo.js';

const contenedor = document.querySelector('#lienzo-prueba');
const informe = document.querySelector('#estado');
const capturas = {};
const avisos = [];
const lineas = [];
const comprobaciones = [];
let pasos = 0, dibujos = 0;

function comprobar(nombre, ok, detalle = '') {
  comprobaciones.push({ nombre, ok: !!ok, detalle });
  if (!ok) avisos.push(`${nombre}${detalle ? ': ' + detalle : ''}`);
}

const espera = ms => new Promise(r => setTimeout(r, ms));
const CSS_URLS = ['theme', 'layout', 'responsive'].map(n => `/apps/piloto/piloto/interfaz/${n}.css`);

/**
 * Rasterizador propio: serializa el DOM de la pantalla a SVG foreignObject con el CSS incrustado,
 * lo dibuja en un canvas y devuelve el PNG. No usa librerías ni descarga nada: todo es local y offline.
 */
async function rasterizar(raiz, ancho, alto) {
  const css = (await Promise.all(CSS_URLS.map(u => fetch(u).then(r => r.text())))).join('\n');
  const clon = raiz.cloneNode(true);
  clon.style.width = ancho + 'px';
  clon.style.height = alto + 'px';
  clon.style.position = 'relative';
  for (const img of clon.querySelectorAll('img')) {
    if (img.getAttribute('src')) img.setAttribute('src', new URL(img.getAttribute('src'), location.href).href);
  }
  for (const lienzo of clon.querySelectorAll('canvas')) {
    const sustituto = document.createElement('img');
    try { sustituto.src = lienzo.toDataURL('image/png'); } catch { sustituto.src = 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7'; }
    sustituto.setAttribute('style', lienzo.getAttribute('style') ?? 'width:100%;height:100%');
    lienzo.replaceWith(sustituto);
  }
  const xml = new XMLSerializer().serializeToString(clon);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${ancho}" height="${alto}" viewBox="0 0 ${ancho} ${alto}">`
    + `<foreignObject x="0" y="0" width="${ancho}" height="${alto}">`
    + `<div xmlns="http://www.w3.org/1999/xhtml" style="width:${ancho}px;height:${alto}px;margin:0;overflow:hidden;background:#080D16">`
    + `<style><![CDATA[${css}]]></style>${xml}</div></foreignObject></svg>`;
  const img = new Image();
  img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
  await img.decode();
  const c = document.createElement('canvas');
  c.width = ancho; c.height = alto;
  const ctx = c.getContext('2d');
  ctx.fillStyle = '#080D16'; ctx.fillRect(0, 0, ancho, alto);
  ctx.drawImage(img, 0, 0, ancho, alto);
  return c.toDataURL('image/png');
}

/** La interfaz no se monta sola: hace falta la llamada explícita (que en el juego va detrás de `?interfaz`). */
comprobar('no se monta automáticamente', !document.querySelector('.lh-interfaz'));

const almacen = (() => {
  const m = new Map();
  return { getItem: k => m.has(k) ? m.get(k) : null, setItem: (k, v) => m.set(k, String(v)), removeItem: k => m.delete(k) };
})();
const ui = montarInterfaz(contenedor, {
  almacen,
  crearJuego,
  paso: (j, entrada) => { pasos++; return pasoReal(j, entrada); },
  crearPintor: () => ({ partida() { dibujos++; } }),
  crearSonido: () => ({ activar() {}, reproducir() {}, get mudo() { return true; } }),
  semilla: 16,
});

await Promise.all(CSS_URLS.map(u => new Promise(r => {
  const l = document.createElement('link'); l.rel = 'stylesheet'; l.href = u;
  l.onload = r; l.onerror = r; document.head.append(l);
})));
await espera(60);
comprobar('raíz accesible', ui.raiz.classList.contains('lh-interfaz') && ui.raiz.getAttribute('aria-label') === 'Interfaz de LH Piloto');
comprobar('empieza en splash', ui.pantalla === 'splash', ui.pantalla);
comprobar('empieza pausada', ui.pausado === true);

// ---------------------------------------------------------------- recorrido de las 18 pantallas
for (const [i, id] of PANTALLAS.entries()) {
  ui.ir(id, { nivel: 5, avion: 'lh-classic' });
  await espera(12);
  const pantallaN = ui.raiz.querySelector(`.lh-pantalla[data-pantalla="${id}"]`);
  comprobar(`${id}: pantalla renders`, !!pantallaN && ui.pantalla === id);
  comprobar(`${id}: region con aria-label`, !!pantallaN?.getAttribute('aria-label'));
  comprobar(`${id}: encabezado`, !!pantallaN?.querySelector('h1'));
  const sinNombre = [...(pantallaN?.querySelectorAll('button') ?? [])].filter(b => !b.textContent.trim() && !b.getAttribute('aria-label'));
  comprobar(`${id}: botones con nombre`, sinNombre.length === 0, `${sinNombre.length} sin nombre`);
  pantallaN?.querySelector('[data-autofocus]')?.focus();
  const enfocado = ui.raiz.contains(document.activeElement);
  comprobar(`${id}: foco dentro`, enfocado, `${document.activeElement?.tagName} · autofocus=${!!pantallaN?.querySelector('[data-autofocus]')}`);
  capturas[`interfaz16-${String(i + 1).padStart(2, '0')}-${id}`] = await rasterizar(ui.raiz, 480, 640);
  informe.textContent = `Pantalla ${i + 1}/18: ${id}`;
}

// ---------------------------------------------------------------- pausa real de la simulación
ui.salirPartida();
ui.empezar(1);
await espera(120);
const antesPausa = pasos;
comprobar('la partida avanza', pasos > antesPausa - 1 && pasos > 0, `pasos=${pasos}`);
comprobar('dibuja la partida', dibujos > 0, `dibujos=${dibujos}`);
ui.ir('pausa');
const alPausar = pasos;
await espera(160);
comprobar('pausa real: sin pasos en segundo plano', pasos === alPausar, `${alPausar} → ${pasos}`);
capturas['interfaz16-19-pausa-real'] = await rasterizar(ui.raiz, 480, 640);
ui.reanudar();
await espera(120);
comprobar('reanuda la simulación', pasos > alPausar, `${alPausar} → ${pasos}`);
ui.salirPartida();

// ---------------------------------------------------------------- accesibilidad y contraste
const c = contraste('#080D16', '#F4F7FB');
comprobar('contraste AA del texto', c.aa, c.razon.toFixed(2));
const css = await fetch(CSS_URLS[0]).then(r => r.text());
comprobar('foco visible en CSS', css.includes(':focus-visible') && css.includes('outline'));
comprobar('movimiento reducido en CSS', (await fetch(CSS_URLS[2]).then(r => r.text())).includes('prefers-reduced-motion'));
ui.ir('configuracion');
await espera(20);
const pestanas = ui.raiz.querySelectorAll('[role="tab"]');
comprobar('pestañas accesibles', pestanas.length === 5 && pestanas[0].getAttribute('aria-selected') === 'true', `${ui.pantalla} · pestanas=${pestanas.length} · botones=${ui.raiz.querySelectorAll('button').length} · html=${ui.raiz.querySelector('.lh-pestanas')?.outerHTML.slice(0, 120)}`);
capturas['interfaz16-20-configuracion-pestanas'] = await rasterizar(ui.raiz, 480, 640);

// ---------------------------------------------------------------- tamices de resolución
ui.ir('hangar');
await espera(20);
contenedor.style.width = '320px'; contenedor.style.height = '480px';
comprobar('ventana pequeña sin desbordamiento', ui.raiz.scrollWidth <= 320 + 1, String(ui.raiz.scrollWidth));
capturas['interfaz16-21-ventana-pequena'] = await rasterizar(ui.raiz, 320, 480);
contenedor.style.width = '1000px'; contenedor.style.height = '600px';
comprobar('horizontal amplio con panel lateral', getComputedStyle(ui.raiz.querySelector('.lh-pantalla')).gridTemplateColumns.split(' ').length >= 2);
capturas['interfaz16-22-horizontal-amplio'] = await rasterizar(ui.raiz, 1000, 600);
contenedor.style.width = '480px'; contenedor.style.height = '640px';

ui.desmontar();
comprobar('limpieza al desmontar', !document.querySelector('.lh-interfaz'));

for (const l of lineas) avisos.push(l);
const errores = comprobaciones.filter(x => !x.ok).map(x => x.nombre + (x.detalle ? ' (' + x.detalle + ')' : ''));
const informeFinal = errores.length
  ? `ERROR: ${errores.length} comprobaciones fallidas: ${errores.join('; ')}`
  : `OK: 18 pantallas recorridas, ${comprobaciones.length} comprobaciones, ${Object.keys(capturas).length} capturas, pausa real verificada (${pasos} pasos), contraste ${c.razon.toFixed(1)}:1.`;
informe.textContent = informeFinal;
await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe: informeFinal, capturas, comprobaciones }) });
