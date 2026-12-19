import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const funciones = fileURLToPath(new URL('../../profiles/kiosk/solh-agentes.sh', import.meta.url));

function correr(orden) {
  const casa = mkdtempSync(join(tmpdir(), 'solh-funciones-'));
  try {
    writeFileSync(join(casa, 'arch'), '#!/bin/sh\necho "sistema:$*"\n');
    chmodSync(join(casa, 'arch'), 0o755);
    return execFileSync('/bin/sh', ['-c', `. "$1"; cd "$2"; ${orden}`, 'sh', funciones, casa],
      { env: { HOME: casa, PATH: `${casa}:/usr/bin:/bin` }, encoding: 'utf8' });
  } finally { rmSync(casa, { recursive: true, force: true }); }
}

test('arch sin carpeta sigue siendo el comando del sistema', () => {
  assert.equal(correr('arch'), 'sistema:\n');
  assert.equal(correr('arch --version'), 'sistema:--version\n');
});

test('arch con carpeta y su ayuda siguen abriendo Archivos', () => {
  assert.match(correr('arch .'), /]779;solh-arch;/);
  assert.match(correr('arch --help'), /Usage: arch/);
  assert.match(correr('edit'), /]778;solh-edit;/);
});
