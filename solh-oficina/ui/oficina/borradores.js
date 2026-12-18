// Borradores de Documentos y Hojas: lo que quedó sin guardar se recuerda en el navegador para recuperarlo tras un cierre. El formato lleva un número de esquema y se
// migra solo: un borrador escrito por una versión anterior se lee, se convierte y se vuelve a escribir en el formato actual al recuperarlo; uno de una versión **más
// nueva** o ilegible nunca se interpreta a medias. Sin DOM: se prueba con Node (scripts/verificar-borradores.mjs).
//
// Historial de esquemas:
//   0  Documentos, sin campo `esquema`:   { version, ops }
//   1  Hojas:                              { esquema: 1, lotes }            (y Documentos tras migrar el 0)
//   2  actual, con `tipo`:                 { esquema: 2, tipo: 'documento', version, ops }  |  { esquema: 2, tipo: 'hoja', lotes }

export const ESQUEMA = 2;
/** Tope de operaciones de un borrador: uno más grande es casi seguro corrupto o hostil y no se carga. */
export const MAX_OPERACIONES = 100000;

export const codificarDocumento = (version, ops) => JSON.stringify({ esquema: ESQUEMA, tipo: 'documento', version: String(version ?? ''), ops });
export const codificarHoja = lotes => JSON.stringify({ esquema: ESQUEMA, tipo: 'hoja', lotes });

/** Un paso por cada esquema: `PASOS[n]` convierte un borrador de esquema `n` en uno de esquema `n + 1`. `tipo` es lo que la aplicación que lee espera. */
const PASOS = [
  (d, _tipo) => ({ ...d, esquema: 1 }),                 // 0 → 1: Documentos ya guardaba { version, ops }; solo faltaba el número
  (d, tipo) => ({ ...d, esquema: 2, tipo }),            // 1 → 2: se anota de qué aplicación es
];

const esObjeto = x => x !== null && typeof x === 'object' && !Array.isArray(x);

function validar(d, tipo) {
  if (d.tipo !== tipo) return { motivo: 'otra-app', mensaje: 'Ese borrador es de otra aplicación.' };
  if (tipo === 'documento') {
    if (typeof d.version !== 'string' || !Array.isArray(d.ops) || !d.ops.every(esObjeto)) return { motivo: 'invalido', mensaje: 'El borrador no tiene el formato esperado.' };
    if (d.ops.length > MAX_OPERACIONES) return { motivo: 'invalido', mensaje: 'El borrador es demasiado grande.' };
  } else {
    if (!Array.isArray(d.lotes) || !d.lotes.every(l => Array.isArray(l) && l.every(esObjeto))) return { motivo: 'invalido', mensaje: 'El borrador no tiene el formato esperado.' };
    if (d.lotes.reduce((n, l) => n + l.length, 0) > MAX_OPERACIONES) return { motivo: 'invalido', mensaje: 'El borrador es demasiado grande.' };
  }
  return null;
}

/**
 * Lee un borrador guardado como texto. `tipo` es `'documento'` o `'hoja'`.
 * Devuelve `{ ok: true, datos, migrado }` (con `datos` ya en el esquema actual) o `{ ok: false, motivo, mensaje }`, con `motivo` entre:
 * `vacio` (no hay borrador), `ilegible` (no es JSON), `nuevo` (lo escribió una versión más nueva: no se toca), `invalido` y `otra-app`.
 */
export function leerBorrador(texto, tipo) {
  if (texto == null || texto === '') return { ok: false, motivo: 'vacio', mensaje: '' };
  let d;
  try { d = JSON.parse(texto); } catch { return { ok: false, motivo: 'ilegible', mensaje: 'El borrador está dañado.' }; }
  if (!esObjeto(d)) return { ok: false, motivo: 'invalido', mensaje: 'El borrador no tiene el formato esperado.' };
  const desde = d.esquema === undefined ? 0 : d.esquema;
  if (!Number.isInteger(desde) || desde < 0) return { ok: false, motivo: 'invalido', mensaje: 'El borrador no tiene el formato esperado.' };
  if (desde > ESQUEMA) return { ok: false, motivo: 'nuevo', mensaje: 'El borrador lo escribió una versión más nueva de SOLH y no se puede recuperar aquí.' };
  for (let e = desde; e < ESQUEMA; e++) d = PASOS[e](d, tipo);
  const problema = validar(d, tipo);
  if (problema) return { ok: false, ...problema };
  return { ok: true, datos: d, migrado: desde < ESQUEMA };
}
