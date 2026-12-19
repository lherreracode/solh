import test from 'node:test';
import assert from 'node:assert/strict';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const SHELL = join(dirname(fileURLToPath(import.meta.url)), '../../profiles/kiosk/shell');
const { paginas } = await import(join(SHELL, 'dialogo-imprimir.js'));

test('las páginas se escriben como las entiende la impresora', () => {
  assert.equal(paginas(''), '');
  assert.equal(paginas(' 1-3, 5 '), '1-3,5');
  for (const mal of ['0', '3-1', '1,,2', 'todas', '-2', '1-']) assert.equal(paginas(mal), null, mal);
});
