// Tipos de archivo del gestor: categorías por extensión, etiquetas, iconos y orden de la lista.
import { h, ico, horaHs } from './dom.js';

export const EXTENSIONES = {
  imagen: 'png jpg jpeg gif webp svg bmp ico tif tiff avif heic',
  musica: 'mp3 flac ogg oga wav m4a opus aac wma',
  video: 'mp4 mkv webm avi mov m4v wmv mpg mpeg',
  codigo: 'js mjs ts tsx jsx json html htm css scss rs py go php c h cpp hpp java kt sql xml yaml yml toml lua rb cs swift vue',
  script: 'sh bash zsh fish',
  comprimido: 'zip tar gz tgz bz2 xz 7z rar zst deb rpm iso',
  documento: 'doc docx odt rtf',
  hoja: 'csv xls xlsx ods',
  presentacion: 'ppt pptx odp',
  pdf: 'pdf',
  texto: 'txt md log ini conf cfg',
};
export const CATEGORIA_POR_EXT = new Map(Object.entries(EXTENSIONES).flatMap(([cat, lista]) => lista.split(' ').map(e => [e, cat])));
// Extensiones que ofrecen «Descomprimir aquí». RAR y 7z se muestran, pero el descompresor integrado
// avisa con un mensaje claro de que solo abre ZIP y TAR.
export const DESCOMPRIMIBLE = /\.(zip|rar|7z|tar|tgz|tbz2|txz|tar\.(gz|bz2|xz))$/i;
export const ETIQUETA = { carpeta: 'Carpeta', imagen: 'Imagen', musica: 'Audio', video: 'Video', codigo: 'Código', script: 'Script', comprimido: 'Comprimido', documento: 'Documento', hoja: 'Hoja de cálculo', presentacion: 'Presentación', pdf: 'PDF', texto: 'Texto' };
export const ICONO_CATEGORIA = { carpeta: 'carpeta', imagen: 'imagen', musica: 'musica', video: 'video', codigo: 'codigo', script: 'terminal', comprimido: 'comprimido', documento: 'documentos', hoja: 'hojas', presentacion: 'presentacion', pdf: 'pdf', texto: 'texto', archivo: 'archivo' };
// Conexiones FTP/SFTP abiertas en esta sesión (perfil y contraseña solo en memoria), compartidas por todos los paneles.
export const ICONO_LUGAR = { casa: 'home', escritorio: 'escritorio', documentos: 'lugar-documentos', descargas: 'descargas', musica: 'lugar-musica', imagenes: 'lugar-imagen', videos: 'lugar-video', papelera: 'papelera', anfitrion: 'disk', raiz: 'disk', proyectos: 'lugar-proyectos' };

export const extension = n => (n.includes('.') && !n.endsWith('.') && n.lastIndexOf('.') > 0 ? n.slice(n.lastIndexOf('.') + 1).toLowerCase() : '');
export function categoria(e) {
  if (e.tipo === 'carpeta') return 'carpeta';
  return CATEGORIA_POR_EXT.get(extension(e.nombre)) ?? 'archivo';
}
export function etiquetaTipo(e) {
  if (e.roto) return 'Enlace roto';
  if (e.tipo === 'otro') return 'Especial';
  const c = categoria(e);
  if (ETIQUETA[c]) return ETIQUETA[c];
  const x = extension(e.nombre);
  return x ? `Archivo ${x.toUpperCase()}` : 'Archivo';
}
export const unir = (ruta, nombre) => (ruta === '/' ? '/' + nombre : ruta + '/' + nombre);
export const collator = new Intl.Collator('es', { numeric: true, sensitivity: 'base' });
export const soloFecha = new Intl.DateTimeFormat('es', { dateStyle: 'short' });
export const fechaCorta = { format: d => `${soloFecha.format(d)}, ${horaHs(d)}` };

export function ordenar(lista, { campo, asc }) {
  const signo = asc ? 1 : -1;
  const cmp = {
    nombre: (a, b) => collator.compare(a.nombre, b.nombre),
    tamano: (a, b) => a.tamano - b.tamano,
    modificado: (a, b) => a.modificado - b.modificado,
    tipo: (a, b) => collator.compare(etiquetaTipo(a), etiquetaTipo(b)),
  }[campo];
  // Las carpetas siempre van primero, sea cual sea el orden.
  return [...lista].sort((a, b) => (a.tipo === 'carpeta') !== (b.tipo === 'carpeta') ? (a.tipo === 'carpeta' ? -1 : 1) : (cmp(a, b) * signo || collator.compare(a.nombre, b.nombre)));
}

// Drives: volumes that belong to another layer (LVM, RAID, ZFS, swap) can never be mounted on their own.
const SIN_MONTAJE = ['swap', 'LVM2_member', 'linux_raid_member', 'zfs_member'];
export const unidadListable = u => !!u.fstype && u.type !== 'loop' && !SIN_MONTAJE.includes(u.fstype);

export function errorDeUnidad(texto, accion) {
  const verbo = accion === 'mount' ? 'montar' : 'desmontar';
  if (/DeviceBusy|target is busy/i.test(texto)) return 'La unidad está en uso. Cierra los archivos, terminales o programas que la usan y vuelve a intentarlo.';
  if (/NotAuthorized/i.test(texto)) return `No tienes permiso para ${verbo} esta unidad.`;
  if (/unknown filesystem|wrong fs type|bad superblock|dirty|unclean|hibernat/i.test(texto)) {
    return 'No se pudo montar: el sistema de archivos está dañado, no se cerró bien o no es compatible. Si viene de Windows, apágalo por completo (sin hibernar) o revisa la unidad.';
  }
  if (/looking up object|No such (file|device)/i.test(texto)) return 'La unidad ya no está conectada.';
  return `No se pudo ${verbo} la unidad: ${texto}`;
}

/** Mount points that were present before and are gone now. */
export const montajesPerdidos = (antes, despues) => antes.map(u => u.mountpoint)
  .filter(punto => punto && punto !== '/' && !despues.some(u => u.mountpoint === punto));

export const firmaUnidades = lista => JSON.stringify(lista.map(u => [u.path, u.label, u.fstype, u.mountpoint]));

/** Runs tasks one at a time, in the order given; a failed task does not stop the next one. */
export function crearCola() {
  let ultima = Promise.resolve();
  return tarea => {
    const resultado = ultima.then(tarea);
    ultima = resultado.catch(() => {});
    return resultado;
  };
}

/** Names being uploaded or waiting, so a later batch treats them as already on the server. */
export function crearPendientes() {
  const tandas = new Set();
  return {
    anotar(conexion, destino, elementos) {
      const tanda = { conexion, destino, elementos };
      tandas.add(tanda);
      return () => tandas.delete(tanda);
    },
    en: (conexion, destino) => new Map([...tandas].filter(t => t.conexion === conexion && t.destino === destino)
      .flatMap(t => t.elementos.map(e => [e.nombre, e.carpeta]))),
  };
}
