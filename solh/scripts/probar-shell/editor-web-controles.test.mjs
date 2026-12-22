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

test('las solapas de YouTube, Teams, Outlook y WhatsApp ocupan toda la ventana', () => {
  const css = readFileSync(new URL('../../profiles/kiosk/shell/apps/editor/editor.css', import.meta.url), 'utf8');
  assert.match(fuente, /classList\.toggle\('ed-solo-sitio', .*esSitioEntero/);
  const barra = readFileSync(new URL('../../profiles/kiosk/shell/apps/editor/editor/actividad.js', import.meta.url), 'utf8');
  assert.match(barra, /esSitioEntero = url => \[esYoutube, esTeams, esOutlook, esWhatsapp\]/);
  assert.match(css, /\.ed\.ed-solo-sitio > :is\(\.ed-lateral, \.ed-sep, \.ed-panel-agente\)[^{]*\.ed-panel-term\) \{ display: none; \}/);
});
