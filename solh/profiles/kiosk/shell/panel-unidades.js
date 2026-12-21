// Clic en una unidad del widget del sistema: se abre Archivos en ella, montándola antes si hace falta.
import { api } from './api.js';
import { h } from './dom.js';
import { unidadListable, errorDeUnidad } from './archivos-tipos.js';
import { crearDialogos } from './dialogos.js';

const enArchivos = ruta => document.dispatchEvent(new CustomEvent('solh:ubicar-archivos', { detail: ruta }));
const enCurso = new Set();

/** Los volúmenes de un disco («sda» → sda, sda1…; «nvme0n1» → nvme0n1, nvme0n1p1…). */
export function particionesDe(unidades, disco) {
  const suyas = new RegExp(`^/dev/${disco}(${/\d$/.test(disco) ? 'p' : ''}\\d+)?$`);
  return unidades.filter(u => suyas.test(u.path) && unidadListable(u));
}

/** Monta, si hace falta, el volumen principal del disco y devuelve dónde quedó. Entre varios se elige el más grande: el de los datos. */
async function montar(disco) {
  const listar = opciones => api('/api/archivos/unidades', opciones).then(r => r.blockdevices ?? []);
  const partes = particionesDe(await listar(), disco);
  const montada = partes.find(u => u.mountpoint);
  if (montada) return montada.mountpoint;
  const [elegida] = partes.filter(u => u.fstype !== 'crypto_LUKS').sort((a, b) => Number(b.size) - Number(a.size));
  if (!elegida) {
    throw new Error(partes.length ? 'La unidad está cifrada y todavía no se puede desbloquear desde aquí.'
      : 'No tiene ningún sistema de archivos que se pueda montar (puede estar sin formatear).');
  }
  let despues;
  try { despues = await listar({ metodo: 'POST', params: { accion: 'mount', ruta: elegida.path } }); }
  catch (e) { throw new Error(errorDeUnidad(e.message, 'mount')); }
  const punto = despues.find(u => u.path === elegida.path)?.mountpoint;
  if (!punto) throw new Error('No se pudo montar la unidad.');
  return punto;
}

/** `nodo` es la fila del widget: con `suelto` (disco sin montar) o con `disco` (volumen montado; sin él, el del sistema). */
export async function abrirUnidad(nodo) {
  const nombre = nodo.suelto?.nombre;
  if (!nombre) { enArchivos(nodo.disco?.montaje ?? '/'); return; }
  if (enCurso.has(nombre)) return; // un doble clic no monta dos veces
  enCurso.add(nombre);
  try {
    enArchivos(await montar(nombre));
  } catch (e) {
    await crearDialogos(document.body, () => nodo.boton).modal({ titulo: `No se pudo abrir ${nombre}`, icono: 'disk', pantalla: true,
      cuerpoNodo: h('p', { class: 'ed-modal-texto', texto: e.message }), botones: [{ texto: 'Cerrar', valor: null, principal: true }] });
  } finally {
    enCurso.delete(nombre);
  }
}
