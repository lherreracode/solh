// Arnés: carga el shell de desarrollo en el motor web del escritorio contra un solhd simulado, ejecuta pasos y junta errores.
// Uso: node arnes.mjs <url-con-token> <carpeta-capturas> <pasos.mjs>. Lo normal es llamarlo con probar.sh, que levanta el labwc sin pantalla donde
// corre la página y dice dónde está el motor (SOLH_PRUEBA_MOTOR).
//
// El motor es el `solh-visor` real de visor/ (CEF), manejado por el protocolo de depuración de Chromium (CDP) en 127.0.0.1.
// Se prueba el visor de verdad (puente, token, banderas de Chromium), no un ejemplo aparte. El CDP solo se abre con
// SOLH_VISOR_DEPURAR + SOLH_VISOR_PUERTO_CDP, que este arnés pone únicamente para el visor que lanza.
// Un archivo de pasos exporta por omisión async ({ evaluar, captura, esperar, errores, … }) => …; si lanza, la prueba falla. Puede exportar además:
//   sinDepurar = true     el visor arranca SIN SOLH_VISOR_DEPURAR (no hay CDP: el paso recibe `esperar`, `visor` y `escuchas`, no `evaluar`)
// Los pasos reciben además `motor`, `objetivos()`, `evaluarEn(objetivo, expr)`, `visor` ({ pid, arbol() }) y `escuchas()`.
import { spawn } from 'node:child_process';
import { mkdirSync, readFileSync, readdirSync, readlinkSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [url, capturas, pasosRuta] = process.argv.slice(2);
mkdirSync(capturas, { recursive: true });
const motor = process.env.SOLH_PRUEBA_MOTOR;
if (!motor) { console.error('Falta SOLH_PRUEBA_MOTOR (la ruta del motor): usar probar.sh.'); process.exit(2); }
const esperar = ms => new Promise(r => setTimeout(r, ms));
// Servicios que solhd --simular no levanta (el del Editor, y los de complementos en probar-complementos.sh): sus 503 no son errores del shell.
const SIN_SERVICIO = new RegExp(`/api/(lsp|git|editor${process.env.SOLH_PRUEBA_SIN_SERVICIO ? '|' + process.env.SOLH_PRUEBA_SIN_SERVICIO : ''})(/|\\?|$)`);

const { default: pasos, sinDepurar = false } = await import(pasosRuta);

const errores = [];
const registrar = m => {
  if (m.red) { if (!SIN_SERVICIO.test(m.red.url ?? '')) errores.push(`log: respondió ${m.red.estado} ${m.red.url}`); }
  else if (m.error && !(m.url && SIN_SERVICIO.test(m.url))) errores.push(m.error);
};
let listo; const cargada = new Promise(r => { listo = r; });
let terminado = false;
let evaluar, captura, detener, extras = {};

// --- El visor real, manejado por CDP ----------------------------------------------------------------------------------------
// Árbol de procesos del visor y sockets TCP en escucha, desde /proc (sin `ss`, que no siempre está).
const hijosDe = pid => {
  const lista = [];
  for (const d of readdirSync('/proc')) {
    if (!/^\d+$/.test(d)) continue;
    try { const ppid = Number(readFileSync(`/proc/${d}/stat`, 'utf8').replace(/^.*\) \S+ /, '').split(' ')[0]); if (ppid === pid) lista.push(Number(d)); } catch { /* terminó */ }
  }
  return lista;
};
const arbolDe = raiz => { const todos = [raiz]; for (let i = 0; i < todos.length; i++) todos.push(...hijosDe(todos[i])); return todos; };
const vivo = pid => { try { return !/^[ZX]/.test(readFileSync(`/proc/${pid}/stat`, 'utf8').replace(/^.*\) /, '')); } catch { return false; } };
const comando = pid => { try { return readFileSync(`/proc/${pid}/comm`, 'utf8').trim(); } catch { return '?'; } };
function escuchasDe(pids) {
  const puerto = h => parseInt(h.split(':')[1], 16);
  const resultado = [];
  for (const pid of pids) {
    const inodos = new Set();
    let fds = []; try { fds = readdirSync(`/proc/${pid}/fd`); } catch { continue; }
    for (const fd of fds) { try { const m = /^socket:\[(\d+)\]$/.exec(readlinkSync(`/proc/${pid}/fd/${fd}`)); if (m) inodos.add(m[1]); } catch { /* el fd se cerró */ } }
    if (!inodos.size) continue;
    for (const tabla of ['tcp', 'tcp6']) {
      let texto = ''; try { texto = readFileSync(`/proc/${pid}/net/${tabla}`, 'utf8'); } catch { continue; }
      for (const fila of texto.split('\n').slice(1)) {
        const c = fila.trim().split(/\s+/);
        if (c[3] === '0A' && inodos.has(c[9])) resultado.push({ pid, comando: comando(pid), local: c[1], puerto: puerto(c[1]), tabla });
      }
    }
  }
  return resultado;
}

// Cliente CDP mínimo sobre el WebSocket de Node.
async function conectar(wsUrl) {
  const ws = new WebSocket(wsUrl);
  await new Promise((ok, mal) => { ws.addEventListener('open', ok); ws.addEventListener('error', () => mal(new Error('no se pudo abrir ' + wsUrl))); });
  let i = 0; const espera = new Map(); const oyentes = new Map();
  ws.addEventListener('message', e => {
    const m = JSON.parse(e.data);
    if (m.id !== undefined) { const r = espera.get(m.id); espera.delete(m.id); r?.(m); } else for (const f of oyentes.get(m.method) ?? []) f(m.params);
  });
  ws.addEventListener('close', () => { for (const [, r] of espera) r({ error: { message: 'conexión CDP cerrada' } }); espera.clear(); });
  return {
    enviar: (method, params = {}) => new Promise(r => { const id = ++i; espera.set(id, r); ws.send(JSON.stringify({ id, method, params })); })
      .then(m => { if (m.error) throw new Error(m.error.message); return m.result; }),
    en: (method, f) => oyentes.set(method, [...(oyentes.get(method) ?? []), f]),
    cerrar: () => ws.close(),
  };
}

const puerto = Number(process.env.SOLH_PRUEBA_PUERTO_CDP || 9339);
const entorno = { ...process.env, SOLH_VISOR_URL: url };
delete entorno.SOLH_VISOR_DEPURAR; delete entorno.SOLH_VISOR_PUERTO_CDP;
if (process.env.SOLH_PRUEBA_VISOR_HOME) entorno.HOME = process.env.SOLH_PRUEBA_VISOR_HOME;
if (!sinDepurar) { entorno.SOLH_VISOR_DEPURAR = '1'; entorno.SOLH_VISOR_PUERTO_CDP = String(puerto); }
let salida = null, cerrando = false;
const visor = spawn(motor, [], { env: entorno, stdio: ['ignore', 'ignore', process.env.SOLH_PRUEBA_DEPURAR ? 'inherit' : 'ignore'] });
visor.on('exit', (codigo, senal) => {
  terminado = true; salida = { codigo, senal }; listo(false);
  // Si el visor muere en medio de un paso, lo que esté esperando una respuesta no vuelve: se informa y se sale (sin esto el arnés queda colgado y Node sale sin decir nada).
  if (!cerrando) setTimeout(() => { console.log(`FALLÓ: el visor terminó solo en medio de la prueba (código ${codigo}, señal ${senal})`); process.exit(1); }, 1500);
});
const base = `http://127.0.0.1:${puerto}`;
const origen = new URL(url).origin;
const objetivos = async () => (await (await fetch(base + '/json')).json()).filter(t => t.type === 'page');
const sesiones = new Map();
const sesion = async t => { if (!sesiones.has(t.id)) sesiones.set(t.id, conectar(t.webSocketDebuggerUrl).then(async c => { await c.enviar('Runtime.enable'); return c; }).catch(e => { sesiones.delete(t.id); throw e; })); return sesiones.get(t.id); };
// Primero como expresión (da su valor, espera promesas); si no es una expresión, como sentencias, sin valor.
const evaluarEn = async (objetivo, codigo) => {
  const c = await sesion(objetivo);
  const correr = async cuerpo => c.enviar('Runtime.evaluate', { expression: `(async () => {\n${cuerpo}\n})()`, awaitPromise: true, returnByValue: true });
  let r = await correr(`const v = await (\n${codigo}\n);\nreturn v === undefined ? null : v;`);
  if (r.exceptionDetails && /SyntaxError/.test(r.exceptionDetails.exception?.description ?? '')) r = await correr(`${codigo}\n;return null;`);
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value ?? undefined;
};
extras = { motor: 'cef', casaVisor: entorno.HOME, motorRuta: motor, visor: { pid: visor.pid, arbol: () => arbolDe(visor.pid) }, escuchas: (pids = arbolDe(visor.pid)) => escuchasDe(pids) };
if (!sinDepurar) {
  extras.objetivos = objetivos; extras.evaluarEn = evaluarEn;
  let shell = null;
  for (let t = 0; t < 30000 && !shell && !terminado; t += 250) {
    try { shell = (await objetivos()).find(o => o.url.startsWith(origen)) ?? null; } catch { /* el puerto aún no abre */ }
    if (!shell) await esperar(250);
  }
  if (shell) {
    const c = await sesion(shell);
    const texto = a => a.value !== undefined ? (typeof a.value === 'object' ? JSON.stringify(a.value) : String(a.value)) : (a.description ?? a.type);
    c.en('Runtime.exceptionThrown', p => registrar({ error: 'EXCEPCIÓN: ' + (p.exceptionDetails.exception?.description ?? p.exceptionDetails.text) }));
    c.en('Runtime.consoleAPICalled', p => { if (p.type === 'error') registrar({ error: 'console.error: ' + p.args.map(texto).join(' ') }); });
    await c.enviar('Network.enable');
    const urls = new Map();
    c.en('Network.requestWillBeSent', p => urls.set(p.requestId, p.request.url));
    c.en('Network.responseReceived', p => { if (p.response.status >= 400) registrar({ red: { estado: p.response.status, url: p.response.url } }); });
    c.en('Network.loadingFailed', p => { if (!p.canceled && p.errorText !== 'net::ERR_ABORTED') registrar({ error: 'log: no se pudo cargar ' + (urls.get(p.requestId) ?? '?'), url: urls.get(p.requestId) }); });
    evaluar = expr => evaluarEn(shell, expr);
    captura = async nombre => { const r = await c.enviar('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(capturas, nombre + '.png'), Buffer.from(r.data, 'base64')); };
    for (let t = 0; t < 30000 && !terminado; t += 250) { if (await evaluar('document.readyState === "complete"').catch(() => false)) { listo(true); break; } await esperar(250); }
  } else listo(false);
} else listo(true);
detener = async () => {
  cerrando = true;
  for (const c of sesiones.values()) { try { (await c).cerrar(); } catch { /* el objetivo ya no estaba */ } }
  if (terminado && salida?.senal !== 'SIGTERM') { extras.cierre = `el visor terminó solo antes de pedirle el cierre (código ${salida?.codigo}, señal ${salida?.senal})`; return; }
  const arbol = arbolDe(visor.pid);
  const t0 = Date.now();
  visor.kill('SIGTERM');
  await Promise.race([new Promise(r => visor.once('exit', r)), esperar(10000)]);
  if (!terminado) { visor.kill('SIGKILL'); extras.cierre = 'el visor no terminó con SIGTERM en 10 s'; }
  await esperar(1500);
  const quedan = arbol.filter(p => p !== visor.pid && vivo(p));
  if (quedan.length) { extras.cierre = `quedaron vivos tras SIGTERM: ${quedan.map(p => `${p}:${comando(p)}`).join(' ')}`; for (const p of quedan) try { process.kill(p, 'SIGKILL'); } catch { /* ya no está */ } }
  else if (!extras.cierre) console.log(`SIGTERM: el visor y sus ${arbol.length - 1} procesos hijos terminaron en ${Date.now() - t0 - 1500} ms`);
};

let fallo = null;
if (!await Promise.race([cargada, esperar(45000).then(() => false)])) fallo = new Error('la página no terminó de cargar');
else {
  await esperar(sinDepurar ? 0 : 3000);
  try { await pasos({ evaluar, captura, esperar, errores, ...extras }); } catch (e) { fallo = e; }
}
console.log(errores.length ? 'ERRORES:\n' + errores.join('\n') : 'Sin errores en la consola.');
if (fallo) console.log('FALLÓ UN PASO: ' + fallo.message);
await detener();
if (extras.cierre) { console.log('FALLÓ EL CIERRE: ' + extras.cierre); fallo ??= new Error(extras.cierre); }
process.exit(fallo || errores.length ? 1 : 0);
