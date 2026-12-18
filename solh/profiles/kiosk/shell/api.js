// Acceso al servicio local (solhd). El token de sesión llega en el fragmento de la URL y se guarda en memoria.
export class ErrorApi extends Error {
  constructor(estado, mensaje) { super(mensaje); this.estado = estado; }
}

let token = '';
try {
  token = location.hash.slice(1) || sessionStorage.getItem('solh.token') || '';
  if (location.hash) history.replaceState(null, '', location.pathname + location.search);
  if (token) sessionStorage.setItem('solh.token', token);
} catch { /* sin sessionStorage: el token queda solo en memoria */ }

/** `estado` 0 = sin servicio (no hay token o no responde). */
/** URL de un archivo para <img>, <audio> o <video> (que no pueden enviar cabeceras): el token va como parámetro. */
export function urlVer(ruta) {
  const u = new URL('/api/archivos/ver', location.origin);
  u.searchParams.set('ruta', ruta);
  u.searchParams.set('t', token);
  return u.href;
}

/** URL de una imagen de un documento DOCX (`parte` = `word/media/…`), para <img>: el token va como parámetro. */
export function urlImagen(ruta, parte) {
  const u = new URL('/api/oficina/imagen', location.origin);
  u.searchParams.set('ruta', ruta);
  u.searchParams.set('parte', parte);
  u.searchParams.set('t', token);
  return u.href;
}

export async function api(ruta, { metodo = 'GET', params, texto, json, signal } = {}) {
  if (!token) throw new ErrorApi(0, 'Sin conexión con el servicio del sistema (solhd): falta el token de sesión.');
  const url = new URL(ruta, location.origin);
  for (const [k, v] of Object.entries(params ?? {})) url.searchParams.set(k, v);
  let respuesta;
  try {
    const opciones = { method: metodo, headers: { 'X-Solh-Token': token }, cache: 'no-store', signal };
    if (texto !== undefined) { opciones.body = texto; opciones.headers['Content-Type'] = 'text/plain; charset=utf-8'; }
    if (json !== undefined) { opciones.body = JSON.stringify(json); opciones.headers['Content-Type'] = 'application/json'; }
    respuesta = await fetch(url, opciones);
  } catch {
    throw new ErrorApi(0, 'Sin conexión con el servicio del sistema (solhd).');
  }
  let cuerpo = null;
  try { cuerpo = await respuesta.json(); } catch { /* sin cuerpo JSON */ }
  if (!respuesta.ok) throw new ErrorApi(respuesta.status, cuerpo?.error || `Error ${respuesta.status}`);
  return cuerpo;
}

/** Como `api`, pero devuelve la `Response` sin leerla (cuerpos binarios, como los cuadros del navegador). `senal`: un `AbortSignal` para cancelar la espera. */
export async function binario(ruta, params, { senal } = {}) {
  if (!token) throw new ErrorApi(0, 'Sin conexión con el servicio del sistema (solhd): falta el token de sesión.');
  const url = new URL(ruta, location.origin);
  for (const [k, v] of Object.entries(params ?? {})) url.searchParams.set(k, v);
  let respuesta;
  try { respuesta = await fetch(url, { headers: { 'X-Solh-Token': token }, cache: 'no-store', signal: senal }); }
  catch (e) { if (e?.name === 'AbortError') throw e; throw new ErrorApi(0, 'Sin conexión con el servicio del sistema (solhd).'); }
  if (!respuesta.ok) {
    let mensaje = `Error ${respuesta.status}`;
    try { mensaje = (await respuesta.json())?.error || mensaje; } catch { /* sin cuerpo JSON */ }
    throw new ErrorApi(respuesta.status, mensaje);
  }
  return respuesta;
}
