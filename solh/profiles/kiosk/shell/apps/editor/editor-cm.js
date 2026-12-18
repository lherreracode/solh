// Configuración de CodeMirror para el editor de SOLH: tema (paleta de codelh), frases en español y lenguajes bajo demanda.
import * as CM from './vendor/cm.js';
export { CM };

const FRASES = {
  Find: 'Buscar', Replace: 'Reemplazar', next: 'siguiente', previous: 'anterior', all: 'todos', 'match case': 'mayúsculas',
  regexp: 'regex', 'by word': 'palabra', replace: 'reemplazar', 'replace all': 'reemplazar todo', close: 'cerrar',
  'Go to line': 'Ir a la línea', go: 'ir', 'current match': 'coincidencia actual', 'on line': 'en la línea',
  'Fold line': 'Plegar línea', 'Unfold line': 'Desplegar línea', 'folded code': 'código plegado', unfold: 'desplegar',
  'Folded lines': 'Líneas plegadas', 'Unfolded lines': 'Líneas desplegadas', to: 'a', 'Selection deleted': 'Selección eliminada',
  'Control character': 'Carácter de control', Completions: 'Sugerencias', Diagnostics: 'Problemas', 'No diagnostics': 'Sin problemas',
  'New name': 'Nuevo nombre', rename: 'renombrar', 'Reference list': 'Lista de referencias', '$ unchanged lines': '$ líneas sin cambios',
  'Revert this chunk': 'Revertir este bloque',
};

const C = { fondo: '#111923', canal: '#141d2a', texto: '#e3ecf7', suave: '#5d6f86', acento: '#6ba9ff', borde: '#2c3a4d', panel: '#192332' };

function estiloTooltips(texto, tema, sombra) {
  const fondo = `var(--tooltip-fondo-${tema})`;
  const borde = `var(--tooltip-borde-${tema})`;
  return {
    '.cm-tooltip': {
      backgroundColor: fondo, color: texto, border: `1px solid ${borde}`,
      borderRadius: 'var(--tooltip-radio)', boxShadow: `var(--tooltip-sombra-${sombra})`,
    },
    '.cm-tooltip.cm-tooltip-above > .cm-tooltip-arrow:before': { borderTopColor: borde },
    '.cm-tooltip.cm-tooltip-above > .cm-tooltip-arrow:after': { borderTopColor: fondo },
    '.cm-tooltip.cm-tooltip-below > .cm-tooltip-arrow:before': { borderBottomColor: borde },
    '.cm-tooltip.cm-tooltip-below > .cm-tooltip-arrow:after': { borderBottomColor: fondo },
    '.cm-lsp-documentation, .cm-lsp-signature-tooltip': { padding: '7px 11px', maxWidth: '560px', maxHeight: '320px', overflow: 'auto', fontFamily: 'inherit', fontSize: '12px', lineHeight: '1.5' },
    '.cm-lsp-documentation code, .cm-lsp-documentation pre': { fontFamily: '"DejaVu Sans Mono", monospace', fontSize: '12px' },
    '.cm-lsp-documentation pre': { whiteSpace: 'pre-wrap', margin: '4px 0' },
    '.cm-lsp-documentation p': { margin: '4px 0' },
  };
}

export const tema = CM.EditorView.theme({
  '&': { color: C.texto, backgroundColor: C.fondo, height: '100%', fontSize: 'var(--ed-fuente, 13px)' },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': { fontFamily: '"DejaVu Sans Mono", ui-monospace, monospace', lineHeight: '1.55', overflow: 'auto' },
  '.cm-content': { caretColor: C.acento, padding: '8px 0' },
  '.cm-cursor, .cm-dropCursor': { borderLeftColor: C.acento, borderLeftWidth: '2px' },
  '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection': { backgroundColor: 'rgba(107,169,255,.28)' },
  '.cm-activeLine': { backgroundColor: 'rgba(107,169,255,.07)' },
  '.cm-gutters': { backgroundColor: C.canal, color: C.suave, border: 'none', borderRight: `1px solid ${C.borde}` },
  '.cm-activeLineGutter': { backgroundColor: 'rgba(107,169,255,.12)', color: C.texto },
  '.cm-foldPlaceholder': { backgroundColor: C.panel, border: `1px solid ${C.borde}`, color: C.suave },
  '.cm-matchingBracket, &.cm-focused .cm-matchingBracket': { backgroundColor: 'rgba(107,169,255,.25)', outline: '1px solid rgba(107,169,255,.5)' },
  '.cm-searchMatch': { backgroundColor: 'rgba(251,191,36,.25)', outline: '1px solid rgba(251,191,36,.5)' },
  '.cm-searchMatch.cm-searchMatch-selected': { backgroundColor: 'rgba(251,191,36,.5)' },
  '.cm-selectionMatch': { backgroundColor: 'rgba(107,169,255,.18)' },
  '.cm-panels': { backgroundColor: C.panel, color: C.texto, borderColor: C.borde },
  '.cm-panels.cm-panels-top': { borderBottom: `1px solid ${C.borde}` },
  '.cm-panel.cm-search': { padding: '6px 8px 6px 8px', fontSize: '12px' },
  '.cm-panel.cm-search input, .cm-panel.cm-search button': { fontSize: '12px' },
  '.cm-textfield': { backgroundColor: C.fondo, color: C.texto, border: `1px solid ${C.borde}`, borderRadius: '5px', padding: '3px 7px' },
  '.cm-textfield:focus': { outline: 'none', borderColor: C.acento },
  '.cm-button': { backgroundImage: 'none', backgroundColor: '#1c2838', color: C.texto, border: `1px solid ${C.borde}`, borderRadius: '5px', padding: '3px 9px' },
  '.cm-button:hover': { backgroundColor: '#25344a' },
  ...estiloTooltips(C.texto, 'oscuro', 'oscura'),
  '.cm-tooltip-autocomplete > ul > li[aria-selected]': { backgroundColor: 'rgba(107,169,255,.25)', color: C.texto },
  '.cm-changedLine, .cm-insertedLine': { backgroundColor: 'rgba(74,222,128,.10)' },
  '.cm-deletedChunk': { backgroundColor: 'rgba(248,113,113,.10)', paddingLeft: '6px' },
  '.cm-deletedChunk .cm-deletedLine, .cm-deletedLine': { backgroundColor: 'rgba(248,113,113,.14)' },
  '.cm-changedText, .cm-insertedText': { backgroundColor: 'rgba(74,222,128,.28)' },
  '.cm-deletedText': { backgroundColor: 'rgba(248,113,113,.3)' },
  '.cm-changeGutter': { width: '3px', paddingLeft: '1px' },
  '&.cm-merge-b .cm-changedLineGutter, .cm-changedLineGutter': { background: '#3ccf86' },
  '.cm-deletedLineGutter': { background: '#f87171' },
  '.cm-diagnostic': { padding: '3px 8px', fontSize: '12px' },
  '.cm-diagnostic-error': { borderLeft: '3px solid #f87171' }, '.cm-diagnostic-warning': { borderLeft: '3px solid #fbbf24' }, '.cm-diagnostic-info': { borderLeft: '3px solid #6ba9ff' },
  '.cm-gutter-lint, .cm-lintRange': {},
  '.cm-lineNumbers .cm-gutterElement.cm-problema-error': { color: '#f87171', fontWeight: '700' },
  '.cm-lineNumbers .cm-gutterElement.cm-problema-aviso': { color: '#fbbf24', fontWeight: '700' },
  '.cm-chunkButtons button': { font: 'inherit', fontSize: '11px', padding: '1px 8px', marginRight: '4px', borderRadius: '4px', border: `1px solid ${C.borde}`, background: '#1c2838', color: C.texto, cursor: 'pointer' },
  '.cm-chunkButtons button.principal': { borderColor: C.acento },
}, { dark: true });

const t = CM.tags;
export const resaltado = CM.syntaxHighlighting(CM.HighlightStyle.define([
  { tag: [t.keyword, t.controlKeyword, t.operatorKeyword, t.definitionKeyword, t.moduleKeyword], color: '#a07bff' },
  { tag: [t.string, t.special(t.string), t.regexp], color: '#3ccf86' },
  { tag: [t.number, t.bool, t.null, t.atom], color: '#f7a93a' },
  { tag: [t.comment, t.lineComment, t.blockComment], color: '#6b7c93', fontStyle: 'italic' },
  { tag: [t.function(t.variableName), t.function(t.propertyName), t.propertyName], color: '#6ba9ff' },
  { tag: [t.definition(t.variableName), t.variableName], color: '#e3ecf7' },
  { tag: [t.className, t.typeName, t.namespace], color: '#5bb0f7' },
  { tag: [t.tagName], color: '#f2745a' },
  { tag: [t.attributeName], color: '#f7b034' },
  { tag: [t.operator, t.punctuation, t.separator, t.bracket], color: '#8fa3bd' },
  { tag: [t.meta, t.processingInstruction], color: '#8fa3bd' },
  { tag: [t.heading], color: '#6ba9ff', fontWeight: '700' },
  { tag: [t.strong], fontWeight: '700' },
  { tag: [t.emphasis], fontStyle: 'italic' },
  { tag: [t.link, t.url], color: '#6ba9ff', textDecoration: 'underline' },
  { tag: [t.labelName], color: '#fbbf24' },
  { tag: [t.invalid], color: '#f87171' },
]));

// Tema claro: mismos tonos de resaltado, más oscuros para que se lean sobre fondo blanco.
const L = { fondo: '#ffffff', canal: '#f4f6f9', texto: '#1f2a37', suave: '#8592a3', acento: '#2563eb', borde: '#d8dee6', panel: '#f1f4f8' };
export const temaClaro = CM.EditorView.theme({
  '&': { color: L.texto, backgroundColor: L.fondo, height: '100%', fontSize: 'var(--ed-fuente, 13px)' },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': { fontFamily: '"DejaVu Sans Mono", ui-monospace, monospace', lineHeight: '1.55', overflow: 'auto' },
  '.cm-content': { caretColor: L.acento, padding: '8px 0' },
  '.cm-cursor, .cm-dropCursor': { borderLeftColor: L.acento, borderLeftWidth: '2px' },
  '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection': { backgroundColor: 'rgba(37,99,235,.20)' },
  '.cm-activeLine': { backgroundColor: 'rgba(37,99,235,.05)' },
  '.cm-gutters': { backgroundColor: L.canal, color: L.suave, border: 'none', borderRight: `1px solid ${L.borde}` },
  '.cm-activeLineGutter': { backgroundColor: 'rgba(37,99,235,.10)', color: L.texto },
  '.cm-foldPlaceholder': { backgroundColor: L.panel, border: `1px solid ${L.borde}`, color: L.suave },
  '.cm-matchingBracket, &.cm-focused .cm-matchingBracket': { backgroundColor: 'rgba(37,99,235,.15)', outline: '1px solid rgba(37,99,235,.4)' },
  '.cm-searchMatch': { backgroundColor: 'rgba(234,179,8,.25)', outline: '1px solid rgba(202,138,4,.5)' },
  '.cm-searchMatch.cm-searchMatch-selected': { backgroundColor: 'rgba(234,179,8,.5)' },
  '.cm-selectionMatch': { backgroundColor: 'rgba(37,99,235,.12)' },
  '.cm-panels': { backgroundColor: L.panel, color: L.texto, borderColor: L.borde },
  '.cm-panels.cm-panels-top': { borderBottom: `1px solid ${L.borde}` },
  '.cm-textfield': { backgroundColor: L.fondo, color: L.texto, border: `1px solid ${L.borde}`, borderRadius: '5px', padding: '3px 7px' },
  '.cm-button': { backgroundImage: 'none', backgroundColor: '#eef2f7', color: L.texto, border: `1px solid ${L.borde}`, borderRadius: '5px', padding: '3px 9px' },
  ...estiloTooltips(L.texto, 'claro', 'clara'),
  '.cm-tooltip-autocomplete > ul > li[aria-selected]': { backgroundColor: 'rgba(37,99,235,.15)', color: L.texto },
  '.cm-changedLine, .cm-insertedLine': { backgroundColor: 'rgba(22,163,74,.08)' },
  '.cm-deletedChunk': { backgroundColor: 'rgba(220,38,38,.07)', paddingLeft: '6px' },
  '.cm-changedText, .cm-insertedText': { backgroundColor: 'rgba(22,163,74,.22)' },
  '.cm-deletedText': { backgroundColor: 'rgba(220,38,38,.22)' },
  '.cm-lineNumbers .cm-gutterElement.cm-problema-error': { color: '#dc2626', fontWeight: '700' },
  '.cm-lineNumbers .cm-gutterElement.cm-problema-aviso': { color: '#b45309', fontWeight: '700' },
  '.cm-chunkButtons button': { font: 'inherit', fontSize: '11px', padding: '1px 8px', marginRight: '4px', borderRadius: '4px', border: `1px solid ${L.borde}`, background: '#eef2f7', color: L.texto, cursor: 'pointer' },
}, { dark: false });
export const resaltadoClaro = CM.syntaxHighlighting(CM.HighlightStyle.define([
  { tag: [t.keyword, t.controlKeyword, t.operatorKeyword, t.definitionKeyword, t.moduleKeyword], color: '#7c3aed' },
  { tag: [t.string, t.special(t.string), t.regexp], color: '#15803d' },
  { tag: [t.number, t.bool, t.null, t.atom], color: '#c2410c' },
  { tag: [t.comment, t.lineComment, t.blockComment], color: '#6b7280', fontStyle: 'italic' },
  { tag: [t.function(t.variableName), t.function(t.propertyName), t.propertyName], color: '#1d4ed8' },
  { tag: [t.className, t.typeName, t.namespace], color: '#0369a1' },
  { tag: [t.tagName], color: '#c2410c' },
  { tag: [t.attributeName], color: '#a16207' },
  { tag: [t.operator, t.punctuation, t.separator, t.bracket], color: '#4b5563' },
  { tag: [t.heading], color: '#1d4ed8', fontWeight: '700' },
  { tag: [t.strong], fontWeight: '700' }, { tag: [t.emphasis], fontStyle: 'italic' },
  { tag: [t.link, t.url], color: '#1d4ed8', textDecoration: 'underline' },
  { tag: [t.invalid], color: '#dc2626' },
]));
/** Un solo compartimento para el tema, compartido por los estados de todas las pestañas. */
export const compTema = new CM.Compartment();
let claro = false;
export const temaDe = c => (c ? [temaClaro, resaltadoClaro] : [tema, resaltado]);
export function usarTemaClaro(c) { claro = !!c; return compTema.reconfigure(temaDe(claro)); }
export const temaEsClaro = () => claro;

/** Nombre del lenguaje según la extensión (o nombres especiales como Dockerfile). */
export function claveLenguaje(nombre) {
  const n = nombre.toLowerCase();
  if (n === 'dockerfile') return 'dockerfile';
  const i = n.lastIndexOf('.');
  return i > 0 ? n.slice(i + 1) : '';
}
export const NOMBRES = { js: 'JavaScript', mjs: 'JavaScript', cjs: 'JavaScript', jsx: 'JSX', ts: 'TypeScript', mts: 'TypeScript', tsx: 'TSX', json: 'JSON', jsonc: 'JSON', html: 'HTML', htm: 'HTML', vue: 'Vue', css: 'CSS', md: 'Markdown', markdown: 'Markdown', py: 'Python', rs: 'Rust', go: 'Go', php: 'PHP', sql: 'SQL', xml: 'XML', svg: 'SVG', yaml: 'YAML', yml: 'YAML', c: 'C', h: 'C', cpp: 'C++', hpp: 'C++', cc: 'C++', java: 'Java', sh: 'Shell', bash: 'Shell', toml: 'TOML', dockerfile: 'Dockerfile' };
export const nombreLenguaje = nombre => NOMBRES[claveLenguaje(nombre)] ?? 'Texto';

export async function cargarLenguaje(nombre) {
  const f = CM.lenguaje[claveLenguaje(nombre)];
  if (!f) return null;
  try { return await f(); } catch { return null; }
}

// Números de línea en rojo (error) o ámbar (advertencia) según los diagnósticos del servidor de lenguaje.
class MarcaProblema extends CM.GutterMarker { constructor(c) { super(); this.elementClass = c; } }
const MARCA_ERROR = new MarcaProblema('cm-problema-error'), MARCA_AVISO = new MarcaProblema('cm-problema-aviso');
/** Cuenta errores y advertencias del documento. */
export function contarProblemas(state) {
  let errores = 0, avisos = 0;
  CM.forEachDiagnostic(state, d => { if (d.severity === 'error') errores++; else if (d.severity === 'warning') avisos++; });
  return { errores, avisos };
}
const lineasConProblemas = CM.StateField.define({
  create: () => CM.RangeSet.empty,
  update(marcas, tr) {
    if (!tr.docChanged && !tr.effects.some(e => e.is(CM.setDiagnosticsEffect))) return marcas.map(tr.changes);
    const lineas = new Map();
    CM.forEachDiagnostic(tr.state, (d, from) => {
      if (d.severity !== 'error' && d.severity !== 'warning') return;
      const l = tr.state.doc.lineAt(Math.min(from, tr.state.doc.length)).from;
      if (lineas.get(l) !== 'error') lineas.set(l, d.severity);
    });
    return CM.RangeSet.of([...lineas].sort((a, b) => a[0] - b[0]).map(([l, s]) => (s === 'error' ? MARCA_ERROR : MARCA_AVISO).range(l)));
  },
  provide: f => CM.gutterLineClass.from(f),
});
/** ¿La actualización trajo diagnósticos nuevos? (para repintar el contador de la barra de estado) */
export const trajoDiagnosticos = u => u.transactions.some(tr => tr.effects.some(e => e.is(CM.setDiagnosticsEffect)));

/** Extensiones comunes de un documento. `gancho` recibe los eventos del editor; `guardar` es la acción de Ctrl+S. */
export function extensiones({ soloLectura, lenguaje, palabras, compDiff, compLsp, gancho, guardar, cerrar, acciones = {} }) {
  return [
    CM.lineNumbers(), CM.highlightActiveLineGutter(), CM.highlightSpecialChars(), CM.history(), CM.foldGutter(),
    CM.drawSelection(), CM.dropCursor(), CM.EditorState.allowMultipleSelections.of(true), CM.indentOnInput(),
    CM.bracketMatching(), CM.closeBrackets(), CM.autocompletion({ icons: true, maxRenderedOptions: 60 }), CM.rectangularSelection(), CM.crosshairCursor(),
    CM.highlightActiveLine(), CM.highlightSelectionMatches(), CM.search({ top: true }), CM.lintGutter(),
    CM.indentUnit.of('  '), CM.EditorState.phrases.of(FRASES),
    // Sugerencias con las palabras del documento en los lenguajes que no traen las suyas (repetirían las del lenguaje).
    ...(palabras ? [CM.EditorState.languageData.of(() => [{ autocomplete: CM.completeAnyWord }])] : []), CM.EditorState.readOnly.of(!!soloLectura),
    CM.EditorView.editable.of(!soloLectura), 
    lenguaje ?? [], compDiff.of([]), compLsp.of([]), compTema.of(temaDe(claro)), lineasConProblemas,
    CM.Prec.highest(CM.keymap.of([
      { key: 'Mod-s', run: () => { guardar(); return true; }, preventDefault: true },
      { key: 'Mod-w', run: () => { cerrar(); return true; }, preventDefault: true },
      // Acciones del servidor de lenguaje (las nuestras saben abrir otros archivos en su pestaña)
      { key: 'F12', run: () => { acciones.definicion?.(); return true; }, preventDefault: true },
      { key: 'Shift-F12', run: () => { acciones.referencias?.(); return true; }, preventDefault: true },
      { key: 'F2', run: () => { acciones.renombrar?.(); return true; }, preventDefault: true },
      { key: 'Shift-Alt-f', run: () => { acciones.formatear?.(); return true; }, preventDefault: true },
      { key: 'Mod-Shift-m', run: v => { CM.nextDiagnostic(v); return true; }, preventDefault: true },
      // Ctrl+I (CodeMirror lo usa para «seleccionar el bloque padre») y Ctrl+J abren los paneles del Editor.
      { key: 'Mod-j', run: () => { acciones.terminal?.(); return true; }, preventDefault: true },
      { key: 'Mod-i', run: () => { acciones.agente?.(); return true; }, preventDefault: true },
    ])),
    CM.keymap.of([...CM.closeBracketsKeymap, ...CM.defaultKeymap, ...CM.searchKeymap, ...CM.historyKeymap, ...CM.foldKeymap, ...CM.completionKeymap, ...CM.lintKeymap, CM.indentWithTab]),
    CM.EditorView.updateListener.of(gancho),
  ];
}
