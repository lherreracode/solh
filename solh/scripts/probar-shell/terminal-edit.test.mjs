import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const moduleUrl = new URL('../../profiles/kiosk/shell/terminal-edit.js', import.meta.url);
const { proyectoDesdeOsc } = await import(moduleUrl);
const encode = path => 'solh-edit;' + Buffer.from(path).toString('base64');

test('edit decodes an absolute project path without interpreting its contents', () => {
  for (const path of ['/tmp/project', '/tmp/mi proyecto/ñ', "/tmp/';$(echo nope)"]) {
    assert.equal(proyectoDesdeOsc(encode(path)), path);
  }
});

test('edit ignores malformed messages and non-local paths', () => {
  for (const message of ['', 'solh-instalacion-fin', 'solh-edit;%%%', encode('relative'),
    encode('//server/share'), encode('/tmp/\nproject'), encode('/tmp/\0project'),
    encode('/' + 'a'.repeat(5000)), 'solh-edit;/w==']) {
    assert.equal(proyectoDesdeOsc(message), null, message.slice(0, 60));
  }
});

test('only local terminals install the editor handler; installer notification remains separate', () => {
  const source = readFileSync(new URL('../../profiles/kiosk/shell/terminal.js', import.meta.url), 'utf8');
  assert.match(source, /if \(!contenedorDocker\)\s*\{[\s\S]*?registerOscHandler\(778,/);
  assert.match(source, /detail:\s*\{ ruta, proyecto: true \}/);
  assert.match(source, /registerOscHandler\(777,[\s\S]*?solh-instalacion-fin/);
});
