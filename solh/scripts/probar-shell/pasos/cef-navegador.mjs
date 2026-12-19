// CEF: lo que el visor hace con el Navegador SOLH y con las órdenes de fuera, de punta a punta por el shell: pestañas como vistas encima del hueco (abrir, cambiar,
// historial atrás/adelante, cerrar), una descarga, la orden externa por el socket (`xdg-open` / comun/src/navegador.rs), Alt+Tab (`solh-visor --alt-tab`) y
// el cambio de tema (`data-tema`) que llega a las páginas. Un servidor local hace de sitio y de descarga: no sale a Internet.
import { createServer } from 'node:http';
import { createConnection } from 'node:net';
import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';


export default async function ({ evaluar, evaluarEn, objetivos, esperar, casaVisor, motorRuta }) {
  const hasta = async (expr, ms = 10000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  const hastaF = async (f, que, ms = 15000) => { for (let t = 0; t < ms; t += 200) { const v = await f(); if (v) return v; await esperar(200); } throw new Error('no se cumplió: ' + que); };
  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNw6TjzHwAFRAKYH64YhwAAAABJRU5ErkJggg==', 'base64');
  // ICO admite PNG como contenido: cabecera, una entrada de directorio y sus píxeles.
  const cabeceraIco = Buffer.alloc(22);
  cabeceraIco.writeUInt16LE(1, 2); cabeceraIco.writeUInt16LE(1, 4);
  cabeceraIco[6] = 1; cabeceraIco[7] = 1;
  cabeceraIco.writeUInt16LE(1, 10); cabeceraIco.writeUInt16LE(32, 12);
  cabeceraIco.writeUInt32LE(png.length, 14); cabeceraIco.writeUInt32LE(22, 18);
  const ico = Buffer.concat([cabeceraIco, png]);
  const sitio = createServer((q, r) => {
    if (q.url === '/icono.png' || q.url === '/icono.ico') { r.writeHead(200, { 'Content-Type': q.url.endsWith('.ico') ? 'image/x-icon' : 'image/png' }); r.end(q.url.endsWith('.ico') ? ico : png); }
    else if (q.url === '/favicon.ico') { r.writeHead(404); r.end(); }
    else if (q.url.startsWith('/f.bin')) { r.writeHead(200, { 'Content-Type': 'application/octet-stream', 'Content-Disposition': 'attachment; filename="prueba.bin"' }); r.end(Buffer.alloc(300000, 65)); }
    else { r.writeHead(200, { 'Content-Type': 'text/html' }); r.end(`<title>pagina ${q.url}</title>${q.url === '/uno' ? '<link rel="icon" href="/icono.ico">' : q.url === '/dos' ? '<link rel="icon" href="/icono.png">' : ''}<h1>${q.url}</h1>`); }
  });
  await new Promise(r => sitio.listen(0, '127.0.0.1', r));
  const base = `http://127.0.0.1:${sitio.address().port}`;
  const pagina = async fragmento => (await objetivos()).find(t => t.url.includes(fragmento));
  const visibles = async () => { const r = []; for (const t of (await objetivos()).filter(t => t.url.startsWith(base))) r.push([t.url.slice(base.length), await evaluarEn(t, 'document.visibilityState')]); return r; };
  const direccion = () => evaluar(`document.querySelector('#app-navegador .nv-direccion').value`);
  const boton = nombre => `[...document.querySelectorAll('#app-navegador .nv-barra button')].find(b => (b.title || b.getAttribute('aria-label')).startsWith('${nombre}'))`;
  try {
    await hasta(`!!document.querySelector('#dock [data-id="navegador"]')`);
    await evaluar(`document.querySelector('#dock [data-id="navegador"]').click()`);
    await hasta(`!!document.querySelector('#app-navegador .nv-hueco')`);

    // Dos pestañas: la segunda queda activa y visible, la primera oculta; al elegir la primera se invierte.
    await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-url', { detail: { url: '${base}/uno' } }))`);
    await hastaF(() => pagina('/uno'), 'pestaña /uno');
    await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-url', { detail: { url: '${base}/dos' } }))`);
    await hastaF(() => pagina('/dos'), 'pestaña /dos');
    await hasta(`document.querySelectorAll('#app-navegador .nv-tab img.nv-favicon').length === 2 && [...document.querySelectorAll('#app-navegador .nv-tab img.nv-favicon')].every(i => i.complete && i.naturalWidth > 0 && i.src.startsWith('data:image/png;base64,'))`);
    console.log('favicons ICO y PNG: decodificados por CEF y visibles en ambas pestañas');
    await esperar(800);
    let v = JSON.stringify((await visibles()).sort());
    if (v !== '[["/dos","visible"],["/uno","hidden"]]') throw new Error('visibilidad de las pestañas tras abrir: ' + v);
    await evaluar(`document.querySelectorAll('#app-navegador .ed-tab')[0].click()`);
    await esperar(1200);
    v = JSON.stringify((await visibles()).sort());
    if (v !== '[["/dos","hidden"],["/uno","visible"]]') throw new Error('visibilidad de las pestañas tras cambiar: ' + v);
    console.log('pestañas: la activa se ve y las otras quedan ocultas, al cambiar se invierte');

    // Historial: ir a otra dirección en la pestaña activa, atrás y adelante.
    await evaluar(`(() => { const c = document.querySelector('#app-navegador .nv-direccion'); c.focus(); c.value = '${base}/tres'; c.dispatchEvent(new Event('input')); c.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); })()`);
    await hasta(`!${boton('Atrás')}.disabled`);
    await hasta(`!!document.querySelector('#app-navegador .nv-tab.activa span.nv-favicon svg') && !document.querySelector('#app-navegador .nv-tab.activa img.nv-favicon')`);
    await evaluar(`document.activeElement.blur()`); // con el foco en la barra el shell no la reescribe
    await hastaF(async () => (await direccion()).endsWith('/tres'), 'dirección /tres');
    await evaluar(`${boton('Atrás')}.click()`);
    await hastaF(async () => (await direccion()).endsWith('/uno'), 'atrás vuelve a /uno');
    if (!(await evaluar(`!${boton('Adelante')}.disabled`))) throw new Error('adelante debería estar disponible tras volver');
    await evaluar(`${boton('Adelante')}.click()`);
    await hastaF(async () => (await direccion()).endsWith('/tres'), 'adelante vuelve a /tres');
    console.log('historial: atrás y adelante');

    // Clic y Enter confirman la URL completa, aunque la lista solo muestre su ruta.
    for (const conTeclado of [false, true]) {
      const ruta = `/sugerida-${conTeclado ? 'teclado' : 'clic'}`;
      const url = base + ruta + '?dato=a%2Bb#seccion';
      await evaluar(`(() => {
        const c = document.querySelector('#app-navegador .nv-direccion');
        c.focus();
        c.value = ${JSON.stringify(ruta)};
        c.dispatchEvent(new Event('input'));
        window.dispatchEvent(new CustomEvent('solh:navegador', { detail: { tipo: 'historial', entradas: [${JSON.stringify(url)}] } }));
        const opcion = document.querySelector('#app-navegador .nv-sugerencias [role="option"]');
        if (${conTeclado}) {
          for (const key of ['ArrowDown', 'Enter']) c.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
        } else {
          opcion.click();
        }
      })()`);
      await hastaF(() => pagina(url), 'se cargó la URL sugerida completa');
      await hastaF(async () => (await direccion()) === url, 'la barra muestra la URL sugerida completa');
      await hasta(`document.querySelector('#app-navegador .nv-sugerencias').hidden`);
    }

    // Descarga: el aviso llega al shell con el nombre y la carpeta, y el archivo queda en ~/Descargas.
    await evaluar(`(window.__descargas = [], addEventListener('solh:navegador', e => { if (e.detail.tipo === 'descarga') __descargas.push(e.detail); }), 1)`);
    await evaluar(`(() => { const c = document.querySelector('#app-navegador .nv-direccion'); c.focus(); c.value = '${base}/f.bin'; c.dispatchEvent(new Event('input')); c.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); c.blur(); })()`);
    await hasta(`__descargas.some(d => d.estado === 'terminada')`);
    const fin = (await evaluar('__descargas')).find(d => d.estado === 'terminada');
    const archivo = join(casaVisor, 'Descargas', 'prueba.bin');
    if (fin.nombre !== 'prueba.bin' || fin.carpeta !== join(casaVisor, 'Descargas') || !existsSync(archivo) || statSync(archivo).size !== 300000) throw new Error('descarga: ' + JSON.stringify(fin));
    const empezo = (await evaluar('__descargas')).find(d => d.estado === 'en curso');
    if (empezo.nombre !== 'prueba.bin') throw new Error('el aviso del comienzo de la descarga no trae el nombre: ' + JSON.stringify(empezo));
    console.log('descarga: avisos con nombre y carpeta, archivo de 300000 bytes en ~/Descargas');

    // Orden externa por el socket (comun/src/navegador.rs): una pestaña nueva; lo inválido se ignora sin tumbar nada.
    const socket = join(process.env.XDG_RUNTIME_DIR, `solh-navegador-${process.env.WAYLAND_DISPLAY}.sock`);
    const mandar = texto => new Promise((ok, mal) => { const c = createConnection(socket, () => c.end(texto)); c.on('close', ok); c.on('error', mal); });
    await mandar(`abrir ${base}/externa\n`);
    await hastaF(() => pagina('/externa'), 'pestaña de la orden externa');
    await hasta(`document.querySelector('#app-navegador .nv-direccion').value.endsWith('/externa')`);
    const antes = (await objetivos()).length;
    for (const m of ['abrir file:///etc/passwd\n', 'abrir javascript:alert(1)\n', 'abrir http://u:p@example.com/\n', 'rm -rf\n']) await mandar(m);
    await esperar(1500);
    if ((await objetivos()).length !== antes) throw new Error('una orden inválida por el socket abrió una página');
    console.log('socket: abrir <url> abre una pestaña; file:, javascript:, usuario:clave y basura se ignoran');

    // Alt+Tab desde fuera (labwc ejecuta `solh-visor --alt-tab [atras]`): el shell recibe `solh:alt-tab` y los procesos de CEF no se tocan.
    await evaluar(`(window.__alt = [], addEventListener('solh:alt-tab', e => __alt.push(e.detail)), 1)`);
    const hijos = () => spawnSync('sh', ['-c', 'pgrep -f -- "--type=" | wc -l']).stdout.toString().trim();
    const hijosAntes = hijos();
    for (const a of [[], ['atras']]) { const r = spawnSync(motorRuta, ['--alt-tab', ...a], { env: process.env }); if (r.status !== 0) throw new Error(`--alt-tab ${a}: código ${r.status} ${r.stderr}`); }
    await hasta(`__alt.length === 2`);
    const alt = await evaluar('__alt');
    if (alt[0].atras !== false || alt[1].atras !== true) throw new Error('alt-tab: ' + JSON.stringify(alt));
    if (hijos() !== hijosAntes) throw new Error(`--alt-tab tocó procesos de CEF (${hijosAntes} → ${hijos()})`);
    console.log('alt-tab: adelante y atrás llegan al shell sin tocar los subprocesos');

    // Tema: `data-tema` del shell llega a las páginas (prefers-color-scheme).
    const oscuro = () => evaluarEn(pagina_externa, `matchMedia('(prefers-color-scheme: dark)').matches`);
    const pagina_externa = await pagina('/externa');
    await evaluar(`(document.documentElement.dataset.tema = 'oscuro', 1)`);
    await hastaF(oscuro, 'tema oscuro en la página');
    await evaluar(`(document.documentElement.dataset.tema = 'claro', 1)`);
    await hastaF(async () => !(await oscuro()), 'tema claro en la página');
    console.log('tema: data-tema cambia prefers-color-scheme en las pestañas');

    // Cerrar: cada pestaña se va con su vista; la última cierra la ventana.
    while (await evaluar(`document.querySelectorAll('#app-navegador .ed-tab').length`) > 0 && await evaluar(`!!document.querySelector('#app-navegador')`)) {
      await evaluar(`document.querySelector('#app-navegador .ed-tab-x')?.click() ?? document.querySelector('#app-navegador .ventana-cerrar').click()`);
      await esperar(400);
    }
    await hastaF(async () => (await objetivos()).every(t => !t.url.startsWith(base)), 'las vistas de las pestañas se cierran');
    console.log('cerrar: sin vistas de pestañas vivas');
  } finally {
    sitio.closeAllConnections?.(); sitio.close();
  }
}
