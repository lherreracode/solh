import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const fuente = readFileSync(new URL('../../profiles/kiosk/shell/apps/editor/editor/vista_web.js', import.meta.url), 'utf8');

test('los controles de YouTube tienen volver y las dos descargas', () => {
  const grupo = fuente.match(/const grupoYoutube = h\([\s\S]*?dispositivosWeb\.prepend\(grupoYoutube\);/)[0];
  assert.match(grupo, /atrasWeb, bajarVideo, bajarAudio/);
  assert.match(fuente, /'aria-label': 'Volver a la página anterior'/);
  assert.match(fuente, /const bajarVideo = botonBajar\('video', 'video', 'Descargar vídeo'\)/);
  assert.match(fuente, /const bajarAudio = botonBajar\('audio', 'musica', 'Descargar MP3'\)/);
});
