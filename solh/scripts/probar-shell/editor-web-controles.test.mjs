import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const fuente = readFileSync(new URL('../../profiles/kiosk/shell/apps/editor/editor/vista_web.js', import.meta.url), 'utf8');

test('los controles de YouTube conservan las descargas sin otra flecha de regreso', () => {
  const grupo = fuente.match(/const grupoYoutube = h\([\s\S]*?dispositivosWeb\.prepend\(grupoYoutube\);/)[0];
  assert.doesNotMatch(grupo, /Volver a la página anterior|botonYoutube\('atras'/);
  assert.match(grupo, /bajarVideo, bajarAudio/);
  assert.match(fuente, /const bajarVideo = botonBajar\('video', 'video', 'Descargar vídeo'\)/);
  assert.match(fuente, /const bajarAudio = botonBajar\('audio', 'musica', 'Descargar MP3'\)/);
});
