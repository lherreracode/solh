import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const css = readFileSync(new URL('../../profiles/kiosk/shell/navegador.css', import.meta.url), 'utf8');

// Comprobación estructural; la geometría nativa se valida en el visor de SOLH.
test('el navegador no reserva franja inferior: la página llega al borde y el visor redondea las esquinas', () => {
  assert.doesNotMatch(css, /\.nv::after/);
  assert.match(css, /\.nv\s*\{[^}]*position:\s*relative/);
});
