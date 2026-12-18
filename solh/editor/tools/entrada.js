// Punto de entrada del bundle: solo lo que usa el editor de SOLH. Los lenguajes se cargan bajo demanda (un archivo por lenguaje).
export { EditorState, Compartment, StateEffect, StateField, RangeSetBuilder, RangeSet, Prec } from '@codemirror/state';
export {
  EditorView, keymap, lineNumbers, highlightActiveLine, highlightActiveLineGutter, drawSelection, dropCursor,
  rectangularSelection, crosshairCursor, highlightSpecialChars, placeholder, Decoration, ViewPlugin, GutterMarker, gutter, gutterLineClass, WidgetType,
} from '@codemirror/view';
export { defaultKeymap, history, historyKeymap, indentWithTab, undo, redo, selectAll } from '@codemirror/commands';
export { searchKeymap, highlightSelectionMatches, openSearchPanel, closeSearchPanel, search, gotoLine } from '@codemirror/search';
export { autocompletion, completionKeymap, closeBrackets, closeBracketsKeymap, completeAnyWord, snippetCompletion, startCompletion } from '@codemirror/autocomplete';
export { syntaxHighlighting, HighlightStyle, bracketMatching, foldGutter, foldKeymap, indentOnInput, indentUnit, StreamLanguage } from '@codemirror/language';
export { tags } from '@lezer/highlight';
export { lintGutter, setDiagnostics, lintKeymap, forEachDiagnostic, setDiagnosticsEffect, nextDiagnostic } from '@codemirror/lint';
export { unifiedMergeView, getChunks } from '@codemirror/merge';
export { LSPClient, LSPPlugin, languageServerExtensions, serverCompletion, hoverTooltips, signatureHelp, serverDiagnostics, formatKeymap, renameKeymap, jumpToDefinitionKeymap, findReferencesKeymap } from '@codemirror/lsp-client';
export { marked } from 'marked';

const js = (m, o) => import('@codemirror/lang-javascript').then(x => x.javascript(o));
/** Carga el lenguaje de una extensión (o nombre de archivo); devuelve null si no hay soporte. */
export const lenguaje = {
  js: () => js(0, { jsx: true }), mjs: () => js(0, { jsx: true }), cjs: () => js(0, { jsx: true }), jsx: () => js(0, { jsx: true }),
  ts: () => js(0, { typescript: true }), mts: () => js(0, { typescript: true }), tsx: () => js(0, { typescript: true, jsx: true }),
  json: () => import('@codemirror/lang-json').then(x => x.json()), jsonc: () => import('@codemirror/lang-json').then(x => x.json()),
  html: () => import('@codemirror/lang-html').then(x => x.html()), htm: () => import('@codemirror/lang-html').then(x => x.html()),
  vue: () => import('@codemirror/lang-html').then(x => x.html()),
  css: () => import('@codemirror/lang-css').then(x => x.css()),
  md: () => import('@codemirror/lang-markdown').then(x => x.markdown()), markdown: () => import('@codemirror/lang-markdown').then(x => x.markdown()),
  py: () => import('@codemirror/lang-python').then(x => x.python()),
  rs: () => import('@codemirror/lang-rust').then(x => x.rust()),
  go: () => import('@codemirror/lang-go').then(x => x.go()),
  php: () => import('@codemirror/lang-php').then(x => x.php()),
  sql: () => import('@codemirror/lang-sql').then(x => x.sql()),
  xml: () => import('@codemirror/lang-xml').then(x => x.xml()), svg: () => import('@codemirror/lang-xml').then(x => x.xml()),
  yaml: () => import('@codemirror/lang-yaml').then(x => x.yaml()), yml: () => import('@codemirror/lang-yaml').then(x => x.yaml()),
  c: () => import('@codemirror/lang-cpp').then(x => x.cpp()), h: () => import('@codemirror/lang-cpp').then(x => x.cpp()),
  cpp: () => import('@codemirror/lang-cpp').then(x => x.cpp()), hpp: () => import('@codemirror/lang-cpp').then(x => x.cpp()),
  cc: () => import('@codemirror/lang-cpp').then(x => x.cpp()),
  java: () => import('@codemirror/lang-java').then(x => x.java()),
  sh: () => Promise.all([import('@codemirror/legacy-modes/mode/shell'), import('@codemirror/language')]).then(([m, l]) => l.StreamLanguage.define(m.shell)),
  bash: () => Promise.all([import('@codemirror/legacy-modes/mode/shell'), import('@codemirror/language')]).then(([m, l]) => l.StreamLanguage.define(m.shell)),
  toml: () => Promise.all([import('@codemirror/legacy-modes/mode/toml'), import('@codemirror/language')]).then(([m, l]) => l.StreamLanguage.define(m.toml)),
  dockerfile: () => Promise.all([import('@codemirror/legacy-modes/mode/dockerfile'), import('@codemirror/language')]).then(([m, l]) => l.StreamLanguage.define(m.dockerFile)),
};
