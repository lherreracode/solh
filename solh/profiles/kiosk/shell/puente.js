// Puente entre el shell y el visor (solh-visor): el único archivo del shell que sabe qué motor web lo dibuja.
//
// Hacia el visor: `enviar(canal, mensaje)` manda el mensaje como JSON por uno de los canales que atiende el visor (`solh` para las vistas de aplicaciones,
// `navegador` para el Navegador SOLH, `archivos` para el selector de archivos, `imprimir` para el diálogo de impresión, `salir` y `clave` para sus avisos). Desde el visor: llegan eventos `solh:<nombre>` en `window` o `document` (ver `evento` en visor/src); `escuchar` los
// recibe con su `detail`. Con WebKitGTK el visor registra `window.webkit.messageHandlers.<canal>`; con CEF pone en `window` la función
// `__solhVisor(canal, datos)`, solo en el marco principal del shell (ver visor/src/motor.rs). Si están las dos, manda WebKit.
//
// Fuera del visor de SOLH (modo de desarrollo en otro navegador, pruebas) no hay puente: `disponible` da `false` y `enviar` no hace nada.

/** Canales que atiende el visor. */
export const CANALES = Object.freeze(['solh', 'navegador', 'archivos', 'imprimir', 'salir', 'clave']);

function manejador(canal) {
  if (!CANALES.includes(canal)) return undefined;
  const w = globalThis.window;
  const webkit = w?.webkit?.messageHandlers?.[canal];
  if (webkit) return webkit;
  const cef = w?.__solhVisor;
  // CEF: `datos` tiene que ser texto; el visor no puede lanzar la excepción por un error de cef 158, así que se valida acá.
  return typeof cef === 'function' ? { postMessage: datos => cef(canal, String(datos)) } : undefined;
}

/** ¿Hay un visor de SOLH que atienda este canal? */
export function disponible(canal = 'solh') {
  return Boolean(manejador(canal));
}

/** Manda `mensaje` (cualquier valor que se pueda pasar a JSON) al visor por `canal`. Devuelve si se pudo mandar. */
export function enviar(canal, mensaje) {
  const m = manejador(canal);
  if (!m) return false;
  try {
    m.postMessage(JSON.stringify(mensaje));
    return true;
  } catch {
    return false;
  }
}

/**
 * Llama a `fn(detail, evento)` con cada evento `solh:<nombre>` que manda el visor. `donde` es `window` (lo normal) o `document`.
 * `opciones` se pasa a `addEventListener` (por ejemplo `{ signal }` para dejar de escuchar).
 */
export function escuchar(nombre, fn, opciones = {}, donde = globalThis.window) {
  donde.addEventListener(`solh:${nombre}`, e => fn(e.detail, e), opciones);
}
