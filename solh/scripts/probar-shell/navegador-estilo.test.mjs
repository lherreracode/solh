import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const css = readFileSync(new URL('../../profiles/kiosk/shell/navegador.css', import.meta.url), 'utf8');

test('las sugerencias se superponen sin reservar espacio para la página', () => {
  const rule = css.match(/\.nv-sugerencias\s*\{([^}]+)\}/)?.[1] ?? '';
  assert.match(rule, /position:\s*absolute/);
  assert.match(rule, /margin:\s*0/);
  assert.match(css, /\.nv\s*\{[^}]*position:\s*relative/);
});

test('browser keeps visible keyboard focus and reduced-motion loading feedback', () => {
  assert.match(css, /\.nv-cabecera \.nv-tab:focus-visible\s*\{[^}]*outline:\s*2px solid var\(--acento\)/);
  assert.match(css, /\.nv-direccion\.campo:focus\s*\{[^}]*border-color:\s*var\(--acento\)/);
  assert.match(css, /@media\s*\(prefers-reduced-motion:\s*reduce\)\s*\{\s*\.nv-tab\.cargando \.nv-carga\s*\{\s*animation:\s*none/);
});

test('el botón de nueva pestaña queda junto a las solapas sin ocupar el espacio sobrante', () => {
  const tabs = css.match(/\.nv-cabecera > \.nv-tabs\s*\{([^}]+)\}/)?.[1] ?? '';
  assert.match(tabs, /flex:\s*0 1 auto/);
  const boton = css.match(/\.nv-nueva\s*\{([^}]+)\}/)?.[1] ?? '';
  assert.match(boton, /flex:\s*none/);
});

test('las solapas del navegador son rectangulares y marcan la selección debajo como el editor', () => {
  const tab = css.match(/\.nv-cabecera \.nv-tab\s*\{([^}]+)\}/)?.[1] ?? '';
  assert.match(tab, /border-radius:\s*0\s*;/);
  assert.match(tab, /border-right:\s*1px solid var\(--borde\)/);
  const activa = css.match(/\.nv-cabecera \.nv-tab\.activa\s*\{([^}]+)\}/)?.[1] ?? '';
  assert.match(activa, /box-shadow:\s*inset 0 -2px 0 var\(--acento\)/);
});

test('la ventana del navegador tiene las esquinas redondeadas como las demás (no anula el radio de .app)', () => {
  assert.doesNotMatch(css, /\.app\[data-app="navegador"\]\s*\{[^}]*border-radius/);
});

test('el botón de incógnito queda en el extremo derecho sin mover nueva pestaña', () => {
  const js = readFileSync(new URL('../../profiles/kiosk/shell/navegador.js', import.meta.url), 'utf8');
  assert.match(js, /const bPrivada = boton\('incognito', [^\n]*'nv-nueva nv-privada'\)/);
  assert.match(css, /\.nv-privada\s*\{[^}]*margin-left:\s*auto\s*;/);
});
