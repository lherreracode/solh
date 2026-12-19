// Pruebas en un navegador real (Chromium sin ventana): rendimiento del dibujo y capturas de referencia. Sin dependencias: un servidor HTTP mínimo de Node
// sirve el juego (ui/ en /apps/piloto/), el shell de SOLH (para /dom.js) y las páginas de pruebas/navegador/; la página manda los resultados por POST.
//   node pruebas/navegador.mjs rendimiento     tiempos de dibujo por escena → docs/rendimiento.json
//   node pruebas/navegador.mjs capturas        capturas de referencia → docs/capturas/*.png
//   node pruebas/navegador.mjs servir [puerto]  solo sirve (para abrir a mano la armería: /pruebas/armeria.html); Ctrl+C para terminar
import http from 'node:http';
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { spawn } from 'node:child_process';
import { join, dirname, extname, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';

const AQUI = dirname(fileURLToPath(import.meta.url));
const RAIZ = join(AQUI, '..');
const SHELL = join(RAIZ, '..', 'solh', 'profiles', 'kiosk', 'shell');
const modo = process.argv[2] ?? 'rendimiento';
// Sin consulta explícita, las pruebas que juegan con el lienzo original usan `?clasico` (desde la 2.0 lo demás viene activado).
const consulta = process.argv[3] ? '?' + process.argv[3] : (['integracion', 'rendimiento', 'fluidez'].includes(modo) ? '?clasico' : '');
const TIPOS = { '.js': 'text/javascript', '.mjs': 'text/javascript', '.html': 'text/html', '.png': 'image/png', '.css': 'text/css', '.json': 'application/json' };
let terminar;
const hecho = new Promise(r => { terminar = r; });

function ruta(url) {
  const p = normalize(decodeURIComponent(url.split('?')[0]));
  if (p.startsWith('/apps/piloto/')) return join(RAIZ, 'ui', p.slice('/apps/piloto/'.length));
  if (p.startsWith('/pruebas/')) return join(AQUI, 'navegador', p.slice('/pruebas/'.length));
  if (p.startsWith('/recursos/')) return join(RAIZ, 'recursos', p.slice('/recursos/'.length));
  if (p.startsWith('/docs/')) return join(RAIZ, p.slice(1));
  if (p.startsWith('/herramientas/')) return join(RAIZ, 'herramientas', p.slice('/herramientas/'.length));
  return join(SHELL, p);
}

const servidor = http.createServer(async (req, res) => {
  if (req.method === 'POST') {
    let cuerpo = '';
    for await (const trozo of req) cuerpo += trozo;
    const datos = JSON.parse(cuerpo);
    // Archivos generados por las herramientas (sprites procesados, informes): solo dentro de ui/piloto/sprites/ y docs/.
    for (const [rel, contenido] of Object.entries(datos.archivos ?? {})) {
      const destino = normalize(join(RAIZ, rel));
      if (!(destino.startsWith(join(RAIZ, 'ui', 'piloto', 'sprites') + '/') || destino.startsWith(join(RAIZ, 'docs') + '/'))) { console.error('ruta no permitida', rel); continue; }
      await mkdir(dirname(destino), { recursive: true });
      await writeFile(destino, contenido.startsWith('data:') ? Buffer.from(contenido.split(',')[1], 'base64') : contenido);
    }
    if (datos.capturas) {
      await mkdir(join(RAIZ, 'docs', 'capturas'), { recursive: true });
      for (const [nombre, url] of Object.entries(datos.capturas)) await writeFile(join(RAIZ, 'docs', 'capturas', nombre + '.png'), Buffer.from(url.split(',')[1], 'base64'));
    }
    res.end('ok');
    terminar(datos);
    return;
  }
  const archivo = ruta(req.url);
  try {
    const datos = await readFile(archivo);
    res.writeHead(200, { 'Content-Type': TIPOS[extname(archivo)] ?? 'application/octet-stream' });
    res.end(datos);
  } catch { console.error('404', req.url); res.writeHead(404); res.end(); }
});
await new Promise(r => servidor.listen(modo === 'servir' ? Number(process.argv[3] ?? 8787) : 0, '127.0.0.1', r));
const { port } = servidor.address();
if (modo === 'servir') {
  console.log(`Armería de desarrollo: http://127.0.0.1:${port}/pruebas/armeria.html  (Ctrl+C para terminar)`);
  await new Promise(() => {});
}
const perfil = join(tmpdir(), `piloto-chromium-${process.pid}`);
const pagina = modo.startsWith('herramienta:') ? `/herramientas/${modo.slice(12)}.html` : `/pruebas/${modo}.html`;
const chromium = spawn('chromium', ['--headless=new', '--no-first-run', '--disable-gpu', `--user-data-dir=${perfil}`, '--window-size=1000,1000', '--enable-precise-memory-info', `http://127.0.0.1:${port}${pagina}${consulta}`], { stdio: 'ignore' });
const limite = setTimeout(() => terminar({ error: 'tiempo agotado' }), 240000);
const resultado = await hecho;
clearTimeout(limite);
chromium.kill();
servidor.close();
if (resultado.error) { console.error(resultado.error); process.exit(1); }
if (modo === 'rendimiento') {
  await writeFile(join(RAIZ, 'docs', `rendimiento-escala${resultado.escala}.json`), JSON.stringify(resultado, null, 2) + '\n');
  for (const e of resultado.escenas) console.log(`${e.nombre.padEnd(28)} dibujo ms: prom ${e.prom} p50 ${e.p50} p95 ${e.p95} p99 ${e.p99} máx ${e.max} | entidades ${e.entidades} balas ${e.balas}\n   capas (ms/cuadro): ${JSON.stringify(e.capas)}`);
  console.log('simulación µs/paso:', resultado.simulacion);
} else if (modo.startsWith('integracion')) {
  for (const l of resultado.integracion) console.log(l);
  if (resultado.fallos.length) process.exitCode = 1;
} else if (modo === 'fluidez') {
  await writeFile(join(RAIZ, 'docs', `fluidez-escala${resultado.escala}.json`), JSON.stringify(resultado, null, 2) + '\n');
  for (const e of resultado.escenas) console.log(`${e.nombre.padEnd(28)} trabajo ms prom ${e.trabajo.prom} p95 ${e.trabajo.p95} p99 ${e.trabajo.p99} máx ${e.trabajo.max} | intervalo prom ${e.intervalo.prom} p99 ${e.intervalo.p99} | cuadros >25 ms: ${e.perdidos}/${e.cuadros}${e.cambioNivel ? ' | cuadro del cambio de nivel ' + e.cambioNivel + ' ms' : ''}${e.picos?.length ? '\n   picos: ' + e.picos.join(' ') : ''}`);
} else if (resultado.informe) { console.log(resultado.informe); if (resultado.informe.startsWith('ERROR')) process.exitCode = 1; }
else console.log('capturas:', Object.keys(resultado.capturas ?? {}).join(', '));
