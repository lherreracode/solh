import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const browser = readFileSync(new URL('../../profiles/kiosk/shell/navegador.js', import.meta.url), 'utf8');
const notifications = readFileSync(new URL('../../profiles/kiosk/shell/notificaciones.js', import.meta.url), 'utf8');

function notify(download) {
  const calls = [];
  const start = browser.indexOf('  function notificarDescarga(d) {');
  const end = browser.indexOf('\n  function ubicar(d)', start);
  const send = new Function('api', browser.slice(start, end) + '\nreturn notificarDescarga;')(
    (...args) => { calls.push(args); return Promise.resolve(); });
  send(download);
  return calls;
}

test('completed browser downloads open their exact folder from the notification', async () => {
  const folder = '/home/test/Descargas con espacios & ñ';
  const calls = notify({ estado: 'terminada', nombre: 'backup.sql', carpeta: folder });
  assert.equal(calls.length, 1);
  const [url, request] = calls[0];
  assert.equal(url, '/api/notificaciones/notificar');
  assert.equal(request.metodo, 'POST');
  assert.equal(request.json.carpeta_descarga, folder);
  assert.equal(request.json.titulo, 'Descarga completada');
  assert.equal(request.json.cuerpo, 'backup.sql\n' + folder);

  const events = [];
  const start = notifications.indexOf('  function textoNotificacion(i, alAbrir) {');
  const end = notifications.indexOf('\n  function pintar()', start);
  const render = new Function('h', 'avisoClave', 'cerrar', 'document', 'CustomEvent', 'hace',
    notifications.slice(start, end) + '\nreturn textoNotificacion;')(
    (_, attributes) => attributes, () => false, () => {},
    { dispatchEvent: event => events.push(event) }, class { constructor(type, options) { this.type = type; this.detail = options.detail; } },
    () => 'now');
  const item = render({ ...request.json, t: Date.now() });
  assert.equal(item.role, 'button');
  assert.equal(item.tabindex, '0');
  await item.onclick();
  assert.equal(events[0].type, 'solh:ubicar-archivos');
  assert.equal(events[0].detail, folder);
  let prevented = false;
  item.onkeydown({ key: 'Enter', preventDefault() { prevented = true; } });
  assert.equal(prevented, true);
  assert.equal(events[1].detail, folder);
});

test('failed downloads remain informational and capture text is preserved', () => {
  const failed = notify({ estado: 'fallida', nombre: 'backup.sql', carpeta: '/tmp', error: 'Network error' })[0][1].json;
  assert.equal(failed.carpeta_descarga, undefined);
  assert.equal(failed.titulo, 'No se pudo completar la descarga');
  assert.equal(failed.cuerpo, 'backup.sql\nNetwork error');
  const capture = notify({ estado: 'terminada', nombre: 'page.png', carpeta: '/tmp/captures', captura: true })[0][1].json;
  assert.equal(capture.titulo, 'Captura guardada');
  assert.equal(capture.carpeta_descarga, '/tmp/captures');
  assert.equal(notify({ estado: 'en curso' }).length, 0);
});
