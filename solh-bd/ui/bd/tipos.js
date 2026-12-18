/** Clase de un tipo de columna SQL, para su icono (como en DBeaver). Los iconos son texto y CSS o trazos SVG: no dependen de fuentes de emoji. */
export function claseTipo(tipo) {
  const t = String(tipo ?? '').toLowerCase();
  if (/bool/.test(t)) return 'bool';
  if (/date|time/.test(t)) return 'fecha';
  if (/^(small|big|tiny|medium)?(int|serial)|^(numeric|decimal|real|double|float|money|number)/.test(t)) return 'num';
  if (/char|text|uuid|json|xml|enum|user-defined|clob/.test(t)) return 'texto';
  return 'otro';
}
export const SIGNO = { num: '123', texto: 'A-Z', otro: '?', fecha: '', bool: '✓' };
export const iconoTipo = (h, tipo) => { const c = claseTipo(tipo); return h('span', { class: 'bd-tipo ' + c, title: tipo ?? '', 'aria-hidden': 'true', texto: SIGNO[c] }); };
