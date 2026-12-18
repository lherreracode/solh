// Pedidos entre partes del shell: otra parte (Archivos, el panel, una notificación…) pide algo con un evento `solh:*` y aquí se decide
// qué aplicación lo atiende y qué método de ella se llama. `main.js` no conoce ninguna aplicación concreta: solo llama a `iniciarPedidos`.
//
// Hay dos fuentes:
//   - PEDIDOS: los de las aplicaciones integradas, y la política de los eventos que atienden complementos (qué hacer si no hay ninguno).
//   - Los manifiestos de los complementos: cada uno declara en `"atiende"` sus eventos y métodos (solhd los valida y los da en /api/apps).
//     Así Editor, Discos, Documentos u Hojas atienden sus pedidos sin que el shell sepa que existen.
//
// Cada entrada de PEDIDOS:
//   app          id de la aplicación integrada, o función (detalle) → id; sin id se buscan complementos que lo atiendan.
//   sinInstalar  id a abrir si ningún complemento instalado lo atiende (la Tienda, para que lo instale). Sin esto, no se hace nada.
//   si           (detalle) → si aplica `sinInstalar` (p. ej. solo para archivos de oficina).
//   hacer        (api, detalle) → lo que se le pide a la aplicación integrada ya abierta. Opcional: sin él, solo se abre.
//
// Cada manejador de un manifiesto: { metodo, argumento?, si?, extensiones? } (ver `leer_atiende` en solhd/src/complementos.rs).

const idDe = d => (typeof d === 'string' ? d : typeof d?.id === 'string' ? d.id : '');

export const PEDIDOS = {
  // Abrir una aplicación por su id (la Tienda, los iconos del escritorio). Con `seccion`, Ajustes se abre directo en ella.
  'solh:abrir': { app: idDe, hacer: (a, d) => d?.seccion && a?.abrirSeccion?.(d.seccion) },
  'solh:abrir-app': { app: idDe },
  'solh:abrir-web': { app: idDe },
  'solh:ubicar-archivos': { app: 'archivos', hacer: (a, d) => a?.ubicar(d) },
  'solh:reproducir': { app: 'reproductor', hacer: (a, d) => a?.reproducir(d) },
  // Ver un PDF en la ventana del Visor de PDF. `detail`: `{ ruta }`.
  'solh:ver-pdf': { app: 'pdf', hacer: (a, d) => a?.abrir(d?.ruta) },
  'solh:ver-imagenes': { app: 'imagen', hacer: (a, d) => a?.abrir(d) },
  // Abrir una dirección en el Navegador (enlaces de otras aplicaciones; el visor lo lanza con los enlaces externos y los pedidos de xdg-open). `detail`: `{ url }`.
  'solh:abrir-url': { app: 'navegador', hacer: (a, d) => a?.abrirUrl(d?.url) },
  'solh:abrir-terminal': { app: 'terminal', hacer: (a, d) => {
    if (d?.herramienta) return a?.abrir({ usarHerramienta: d.herramienta, dir: d.carpeta, titulo: d.herramienta === 'openspec' ? 'OpenSpec' : 'Gentle AI' });
    if (d?.dir) return a?.abrir({ dir: d.dir });
    return a?.abrirContenedor(d?.contenedor ?? '');
  } },
  // Los atienden complementos; si no hay ninguno instalado, se lleva al usuario a la Tienda.
  'solh:abrir-editor': { sinInstalar: 'tienda' },
  'solh:abrir-oficina': { sinInstalar: 'tienda', si: d => /\.(xlsx|xls|ods|docx|odt|doc)$/i.test(d?.ruta ?? '') },
};

/** ¿El manejador `h` de un manifiesto sirve para el detalle `d`? */
export function coincide(h, d) {
  if (h.argumento) {
    const v = d?.[h.argumento];
    if (v === undefined || v === null || v === '') return false;
  }
  if (h.si) {
    const no = h.si.startsWith('!');
    if (Boolean(d?.[no ? h.si.slice(1) : h.si]) === no) return false;
  }
  if (h.extensiones) {
    const ext = /\.([^./]+)$/.exec(typeof d?.ruta === 'string' ? d.ruta : '')?.[1]?.toLowerCase();
    if (!ext || !h.extensiones.includes(ext)) return false;
  }
  return true;
}

/** El primer complemento (y su manejador) que atiende `evento` con ese detalle, o null. */
export function quienAtiende(complementos, evento, d) {
  for (const c of complementos) {
    const h = (c.atiende?.[evento] ?? []).find(x => coincide(x, d));
    if (h) return { app: c, h };
  }
  return null;
}

/** Llama al método declarado. Solo métodos propios de la API que devolvió `montar` (nada heredado, como `constructor`). */
function llamar(api, h, d) {
  const f = api && Object.hasOwn(api, h.metodo) ? api[h.metodo] : null;
  if (typeof f !== 'function') throw new Error(`la aplicación no tiene el método «${h.metodo}»`);
  return f.call(api, h.argumento ? d[h.argumento] : d);
}

/**
 * Conecta cada pedido con su manejador. Devuelve `escuchar()`, que hay que llamar cuando cambian los complementos instalados
 * (puede haber eventos nuevos).
 * @param {object} shell  lo que hace falta de `main.js`: buscar(id) → app, activa() → id, lanzar(app), montar(app) → { api }, boton(id),
 *                        conCarga, complementos() → [{ id, atiende }].
 */
export function iniciarPedidos(shell) {
  const escuchados = new Set();
  async function atender(evento, d) {
    const p = PEDIDOS[evento] ?? {};
    let app = null, hacer = p.hacer;
    const id = typeof p.app === 'function' ? p.app(d) : p.app;
    if (id) app = shell.buscar(id);
    else {
      const quien = quienAtiende(shell.complementos(), evento, d);
      if (quien) { app = shell.buscar(quien.app.id); hacer = (api, det) => llamar(api, quien.h, det); }
    }
    const sustituta = !app;
    if (sustituta && !id && p.sinInstalar && (!p.si || p.si(d))) app = shell.buscar(p.sinInstalar);
    if (!app) return;
    if (shell.activa() !== app.id) await shell.conCarga(shell.boton(app.id), () => shell.lanzar(app));
    if (sustituta || !hacer || app.abrir) return; // la Tienda en su lugar, solo abrir, o una ventana nativa
    const entrada = await shell.montar(app);
    await hacer(entrada?.api, d);
  }
  function escuchar() {
    const eventos = new Set(Object.keys(PEDIDOS));
    for (const c of shell.complementos()) for (const e of Object.keys(c.atiende ?? {})) eventos.add(e);
    for (const evento of eventos) {
      if (escuchados.has(evento)) continue;
      escuchados.add(evento);
      document.addEventListener(evento, e => atender(evento, e.detail).catch(error => console.error(`No se pudo atender ${evento}:`, error)));
    }
    // Para que el resto del shell sepa qué pedidos tienen quién los atienda (p. ej. «Formatear…» en Archivos).
    document.documentElement.dataset.pedidos = [...new Set(shell.complementos().flatMap(c => Object.keys(c.atiende ?? {})))].join(' ');
  }
  escuchar();
  return { escuchar };
}
