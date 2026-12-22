import test from 'node:test';
import assert from 'node:assert/strict';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const SHELL = join(dirname(fileURLToPath(import.meta.url)), '../../profiles/kiosk/shell');
const { paginas, nombrePdf } = await import(join(SHELL, 'dialogo-imprimir.js'));

test('las páginas se escriben como las entiende la impresora', () => {
  assert.equal(paginas(''), '');
  assert.equal(paginas(' 1-3, 5 '), '1-3,5');
  for (const mal of ['0', '3-1', '1,,2', 'todas', '-2', '1-']) assert.equal(paginas(mal), null, mal);
});

test('el PDF se llama como la página, si se pide y se puede', () => {
  assert.equal(nombrePdf('Mi página'), 'Mi página.pdf');
  assert.equal(nombrePdf('Mi página', false), 'pagina.pdf');
  assert.equal(nombrePdf(''), 'pagina.pdf');
  assert.equal(nombrePdf(null), 'pagina.pdf');
  assert.equal(nombrePdf('a/b\\c:d*e?f"g<h>i|j'), 'a b c d e f g h i j.pdf');
  assert.equal(nombrePdf('  ..oculto  '), 'oculto.pdf');
  assert.equal(nombrePdf('x'.repeat(200)).length, 80 + '.pdf'.length);
});
