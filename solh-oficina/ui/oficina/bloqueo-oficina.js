// Convivencia con otras suites: si LibreOffice, Word u otro programa tiene abierto el archivo, el servicio lo avisa al abrir (`bloqueo` en la respuesta) y se niega a
// guardar encima (HTTP 423) hasta que el usuario lo confirme. Lo comparten Documentos y Hojas. Sin DOM: se prueba con Node.

/** El aviso de la barra al abrir un archivo que otro programa tiene abierto. `b` es `{ programa, detalle }`. */
export const textoBloqueo = b => `Está abierto en ${b.programa}${b.detalle ? ` (${b.detalle})` : ''}: guarda una copia o cierra el otro programa antes de guardar encima.`;

/** ¿Es el error «archivo bloqueado» del servicio? */
export const esBloqueo = e => e?.estado === 423;

/** Botones del diálogo que pregunta qué hacer al guardar sobre un archivo bloqueado: la copia es lo recomendado y no pisa nada. */
export const BOTONES_BLOQUEO = [
  { texto: 'Cancelar', valor: null },
  { texto: 'Guardar de todos modos', valor: 'forzar' },
  { texto: 'Guardar copia…', valor: 'copia', principal: true },
];

/** Parámetros del guardado: con `forzar` el usuario ya confirmó que quiere guardar encima. */
export const paramsGuardar = (ruta, version, forzar) => (forzar ? { ruta, version, ignorar_bloqueo: '1' } : { ruta, version });
