import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const { carpetaDesdeOsc, proyectoDesdeOsc } = await import('../../profiles/kiosk/shell/terminal-edit.js');
const encode = (prefix, path) => prefix + ';' + Buffer.from(path).toString('base64');

test('arch accepts local folders and stays separate from edit', () => {
  for (const path of ['/tmp/project', '/tmp/mi proyecto/ñ', "/tmp/';$(echo nope)"]) {
    assert.equal(carpetaDesdeOsc(encode('solh-arch', path)), path);
    assert.equal(carpetaDesdeOsc(encode('solh-edit', path)), null);
    assert.equal(proyectoDesdeOsc(encode('solh-arch', path)), null);
    assert.equal(proyectoDesdeOsc(encode('solh-edit', path)), path);
  }
});

test('arch rejects malformed or unsafe folder messages', () => {
  for (const message of ['', 'solh-arch;%%%', encode('solh-arch', 'relative'),
    encode('solh-arch', '//server/share'), encode('solh-arch', '/tmp/\nfolder'),
    encode('solh-arch', '/tmp/\0folder'), encode('solh-arch', '/' + 'x'.repeat(5000)), 'solh-arch;/w==']) {
    assert.equal(carpetaDesdeOsc(message), null);
  }
});

test('arch uses the existing Files location route only in local terminals', () => {
  const source = readFileSync(new URL('../../profiles/kiosk/shell/terminal.js', import.meta.url), 'utf8');
  assert.match(source, /if \(!contenedorDocker\)\s*\{[\s\S]*?registerOscHandler\(779,[\s\S]*?carpetaDesdeOsc\(dato\)[\s\S]*?new CustomEvent\('solh:ubicar-archivos', \{ detail: ruta \}\)/);
});
