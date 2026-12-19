import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const css = readFileSync(new URL('../ui/bd.css', import.meta.url), 'utf8');

// Comprobación estructural: el renderizado real requiere el shell de SOLH.
test('la barra de pestañas de BD no crece con el alto de la ventana', () => {
  const regla = css.match(/\.bd-tabs\s*\{([^}]+)\}/)?.[1] ?? '';
  assert.match(regla, /flex:\s*0 0 auto\s*;/);
  assert.match(regla, /height:\s*34px\s*;/);
});

test('sin consultas ni tablas abiertas, la barra de pestañas no ocupa espacio', () => {
  const regla = css.match(/\.bd-tabs:empty\s*\{([^}]+)\}/)?.[1] ?? '';
  assert.match(regla, /display:\s*none\s*;/);
});
