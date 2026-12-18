// Lo que comparten las pantallas que trabajan con YouTube dentro de una vista web (hoy, el Editor): qué direcciones son de YouTube, cuáles son de un
// vídeo y cómo se pide a `solhd` descargarlo. El servidor vuelve a validar la dirección: aquí solo se decide qué botones se ofrecen.
import { api } from './api.js';

/** youtube.com y sus variantes por país (youtube.com.ar…), con o sin subdominio. */
export const esYoutube = url => { try { return /(^|\.)youtube\.com(\.[a-z]{2})?$/i.test(new URL(url).hostname); } catch { return false; } };

/** Una página de vídeo de YouTube (no la portada ni una búsqueda): la única que se puede descargar. */
export const esVideoYoutube = u => typeof u === 'string'
  && (/^https:\/\/((www|m|music)\.)?youtube\.com\/(watch\?|shorts\/)/.test(u) || /^https:\/\/youtu\.be\/[\w-]{11}/.test(u));

/** Pide una operación de archivos (`/api/archivos/operacion`) y espera a que termine, con el mismo servicio que Archivos. `alAvance(bytes)` se llama
 *  mientras tanto; con `signal` abortada deja de esperar y devuelve `{}`. */
export async function esperarTrabajo(datos, { signal, alAvance } = {}) {
  const { id } = await api('/api/archivos/operacion', { metodo: 'POST', texto: JSON.stringify(datos) });
  while (!signal?.aborted) {
    const r = await api('/api/archivos/estado', { params: { id } });
    if (r.terminado) {
      if (r.error) throw new Error(r.error);
      return r.resultado ?? {};
    }
    alAvance?.(r.bytes);
    await new Promise(resolver => setTimeout(resolver, 400));
  }
  return {};
}
