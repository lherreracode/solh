// Servidores de lenguaje (LSP) para el editor. El puente es `solhd`: aquí se arma el transporte por HTTP y se
// comparte un cliente por servidor y proyecto, para que varias pestañas del mismo lenguaje usen un solo servidor.
import { api } from '../../api.js';
import { CM, claveLenguaje } from './editor-cm.js';

/** Como `languageServerExtensions()`, pero con el servidor como única fuente de sugerencias mientras está activo:
 *  conoce las variables, las palabras clave y los miembros, y sumarle las fuentes locales repetía cada nombre. */
const extensionesLsp = () => [
  CM.serverCompletion({ override: true }), CM.hoverTooltips(), CM.signatureHelp(), CM.serverDiagnostics(),
  // F12, Mayús+F12, F2 y Mayús+Alt+F los maneja editor/codigo.js (salta a otros archivos y aplica en todo el proyecto).
];

/** Opciones de arranque por servidor: los de VS Code (HTML, CSS, JSON) solo formatean si se les pide, y TypeScript, al
 *  renombrar un símbolo importado, crea un alias (`a as b`) en vez de renombrarlo en todo el proyecto si no se le dice. */
const OPCIONES_INICIO = {
  ts: { preferences: { providePrefixAndSuffixTextForRename: false, allowRenameOfImportPath: false } },
  html: { provideFormatter: true }, css: { provideFormatter: true }, json: { provideFormatter: true },
};

const LENGUAJE_ID = { js: 'javascript', mjs: 'javascript', cjs: 'javascript', jsx: 'javascriptreact', ts: 'typescript', mts: 'typescript', tsx: 'typescriptreact',
  html: 'html', htm: 'html', css: 'css', scss: 'scss', less: 'less', json: 'json', jsonc: 'jsonc', php: 'php', py: 'python', rs: 'rust', go: 'go', c: 'c', h: 'c', cpp: 'cpp', hpp: 'cpp', cc: 'cpp' };

let catalogo = null;
export async function cargarCatalogo(forzar = false) {
  if (!catalogo || forzar) catalogo = await api('/api/lsp/catalogo', { params: { renovar: '1' } });
  return catalogo;
}
export const servidorDe = nombre => { const e = claveLenguaje(nombre); return (catalogo ?? []).find(s => s.extensiones.includes(e)) ?? null; };
export const aUri = ruta => 'file://' + ruta.split('/').map(encodeURIComponent).join('/');

/** HTML de la documentación que manda el servidor: sin scripts, sin atributos de eventos y sin enlaces que no sean web. */
export function sanear(html) {
  const doc = new DOMParser().parseFromString(html, 'text/html');
  doc.querySelectorAll('script, style, iframe, object, embed, link, meta, form, base').forEach(n => n.remove());
  doc.querySelectorAll('*').forEach(n => {
    for (const a of [...n.attributes]) {
      const v = a.value.trim().toLowerCase();
      if (a.name.startsWith('on') || a.name === 'style' || ((a.name === 'href' || a.name === 'src') && !/^(https?:|mailto:|#)/.test(v))) n.removeAttribute(a.name);
    }
    if (n.tagName === 'A') n.removeAttribute('target');
  });
  return doc.body.innerHTML;
}

const oyentes = new Set();
export const alCambiar = f => { oyentes.add(f); return () => oyentes.delete(f); };
const avisar = (clave, estado, mensaje) => oyentes.forEach(f => f(clave, estado, mensaje));

/** Transporte para @codemirror/lsp-client: envía por POST (en orden) y recibe esperando mensajes. */
function transporte(sesion, alMorir) {
  const manejadores = new Set();
  let vivo = true;
  let cola = Promise.resolve();
  const fin = motivo => { if (!vivo) return; vivo = false; alMorir(motivo); };
  (async () => {
    while (vivo) {
      try {
        const r = await api('/api/lsp/recibir', { params: { sesion, espera: '20' } });
        for (const m of r.mensajes) manejadores.forEach(h => { try { h(m); } catch { /* un manejador roto no debe cortar el flujo */ } });
        if (!r.vivo) { fin('El servidor de lenguaje se detuvo.' + (r.motivo ? ' ' + r.motivo : '')); return; }
      } catch (e) {
        if (e.estado === 404 || e.estado === 410) { fin('El servidor de lenguaje terminó.'); return; }
        await new Promise(r => setTimeout(r, 1500)); // problema pasajero con solhd: se reintenta
      }
    }
  })();
  return {
    send(mensaje) {
      if (!vivo) throw new Error('El servidor de lenguaje no está conectado.');
      // Una sola cola: LSP exige que didOpen llegue antes que didChange, y las peticiones HTTP no garantizan el orden.
      cola = cola.then(() => api('/api/lsp/enviar', { metodo: 'POST', params: { sesion }, texto: mensaje })).catch(e => { if (e.estado === 404 || e.estado === 410) fin('El servidor de lenguaje terminó.'); });
    },
    subscribe(h) { manejadores.add(h); },
    unsubscribe(h) { manejadores.delete(h); },
    cerrar() { if (vivo) { vivo = false; api('/api/lsp/cerrar', { metodo: 'POST', params: { sesion } }).catch(() => {}); } },
  };
}

const clientes = new Map(); // "servidor|raiz" → Promise<{ cliente, transporte, srv }>
export const claveDe = (srv, raiz) => `${srv.id}|${raiz}`;

function obtenerCliente(srv, raiz) {
  const clave = claveDe(srv, raiz);
  if (clientes.has(clave)) return clientes.get(clave);
  const p = (async () => {
    const { sesion } = await api('/api/lsp/iniciar', { metodo: 'POST', params: { servidor: srv.id, raiz } });
    // Si el servidor muere mientras arranca, se falla en el acto con el motivo, sin esperar al plazo del cliente.
    let rechazarMuerte;
    const muerte = new Promise((_, rechazar) => { rechazarMuerte = rechazar; });
    muerte.catch(() => {});
    const t = transporte(sesion, motivo => { clientes.delete(clave); avisar(clave, 'detenido', motivo); rechazarMuerte(new Error(motivo)); });
    const cliente = new CM.LSPClient({ rootUri: aUri(raiz), initializationOptions: OPCIONES_INICIO[srv.id], extensions: extensionesLsp(), timeout: 20000, sanitizeHTML: sanear }).connect(t);
    try { await Promise.race([cliente.initializing, muerte]); } catch (e) { t.cerrar(); throw e; }
    return { cliente, transporte: t, srv };
  })();
  clientes.set(clave, p);
  p.catch(() => clientes.delete(clave));
  return p;
}

/** Deja el servidor de un archivo listo. Devuelve el estado y, si está activo, la extensión de CodeMirror. */
export async function preparar(nombre, ruta, raiz) {
  try { await cargarCatalogo(); } catch (e) { return { estado: 'error', mensaje: e.message }; }
  const srv = servidorDe(nombre);
  if (!srv) return { estado: 'sin-soporte' };
  if (!srv.disponible) return { estado: 'no-instalado', srv };
  try {
    const { cliente } = await obtenerCliente(srv, raiz);
    const lenguajeId = LENGUAJE_ID[claveLenguaje(nombre)];
    return { estado: 'listo', srv, clave: claveDe(srv, raiz), extension: cliente.plugin(aUri(ruta), lenguajeId) };
  } catch (e) { return { estado: 'error', srv, clave: claveDe(srv, raiz), mensaje: e.message }; }
}

export async function reiniciar(srv, raiz) {
  const clave = claveDe(srv, raiz);
  const previo = clientes.get(clave);
  clientes.delete(clave);
  if (previo) { try { (await previo).transporte.cerrar(); } catch { /* ya estaba caído */ } }
}
export function cerrarTodos() {
  for (const p of clientes.values()) p.then(c => c.transporte.cerrar()).catch(() => {});
  clientes.clear();
  oyentes.clear();
  catalogo = null;
}
