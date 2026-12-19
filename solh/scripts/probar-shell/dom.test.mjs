// Pruebas de profiles/kiosk/shell/dom.js: node --test scripts/probar-shell/
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const SHELL = fileURLToPath(new URL('../../profiles/kiosk/shell/', import.meta.url));
const { citarRuta, tasa, tasaRed } = await import(join(SHELL, 'dom.js'));

// Lo que la shell entiende de la ruta citada, sin readline de por medio.
const interpretada = (citada, dir = '/') => execFileSync('bash', ['-c', `cd "$1" && printf '%s' ${citada}`, '_', dir], { encoding: 'utf8' });

test('una ruta simple queda sin comillas', () => {
  assert.equal(citarRuta('/home/ana/Proyectos/app.js'), '/home/ana/Proyectos/app.js');
});

test('una ruta vacía sigue siendo un argumento', () => {
  assert.equal(citarRuta(''), "''");
});

test('espacios, comillas y signos de la shell llegan tal cual', () => {
  for (const ruta of ["/tmp/con espacio", "/tmp/l'apostrofe", '/tmp/$(whoami)', '/tmp/a;b', '/tmp/`x`', '/tmp/*', '/tmp/ñandú', '/tmp/"doble"']) {
    assert.equal(interpretada(citarRuta(ruta)), ruta, ruta);
  }
});

test('un nombre con teclas de control no manda ninguna a la terminal', () => {
  // Readline interpreta Ctrl+U (borra la línea, también la comilla de apertura) y Enter aunque vayan entre comillas: soltar este archivo ejecutaba `echo HOLA`.
  const nombres = ['x\x15echo HOLA\r', 'a\nb', 'c\x1b[31m', 'd\x7f', 'e\x03', 'f\u009b1m'];
  for (const n of nombres) {
    const citada = citarRuta('/tmp/' + n);
    assert.doesNotMatch(citada, /[\x00-\x1f\x7f-\x9f]/, JSON.stringify(n));
  }
});

test('la ruta con caracteres de control sigue llevando al archivo', () => {
  const dir = mkdtempSync(join(tmpdir(), 'solh-citar-'));
  try {
    for (const n of ['x\x15echo HOLA\r', 'a\nb', 'c\x1b[31m']) {
      writeFileSync(join(dir, n), '');
      assert.equal(interpretada(citarRuta(join(dir, n)), dir), join(dir, n), JSON.stringify(n));
      rmSync(join(dir, n));
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('la velocidad de red convierte bytes por segundo a megabits por segundo', () => {
  assert.equal(tasaRed(4_000_000), '32 Mb/s');
  assert.equal(tasaRed(127_000), '1,016 Mb/s');
  assert.equal(tasaRed(0), '0 Mb/s');
  assert.equal(tasaRed(null), '…');
});

test('la tasa genérica sigue mostrando bytes por segundo', () => {
  assert.equal(tasa(4 * 1024 * 1024), '4 MB/s');
});
