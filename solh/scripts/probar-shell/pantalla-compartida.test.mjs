import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const read = path => readFileSync(new URL('../../' + path, import.meta.url), 'utf8');

test('screen sharing ships an explicit interactive portal selector, never a default source', () => {
  const portal = read('profiles/kiosk/portals/SOLH');
  assert.match(portal, /chooser_type=dmenu/);
  assert.match(portal, /chooser_cmd=\/usr\/lib\/solh\/solh-screen-chooser/);
  assert.doesNotMatch(portal, /chooser_type=(none|default)/);
  assert.match(read('profiles/kiosk/portals/solh-portals.conf'), /org\.freedesktop\.impl\.portal\.ScreenCast=wlr/);
  const manifest = JSON.parse(read('base/paquete.json'));
  assert.ok(manifest.depende.includes('slurp'));
  assert.match(read('profiles/kiosk/packages.txt'), /^slurp$/m);
  const serialized = JSON.stringify(manifest);
  for (const path of ['usr/lib/solh/solh-screen-chooser', 'etc/xdg/xdg-desktop-portal-wlr/SOLH',
    'usr/share/xdg-desktop-portal/solh-portals.conf']) assert.ok(serialized.includes(path));
});

test('capture readiness is cleared and environment imported before web clients start', () => {
  const source = read('sesion/src/wsession.rs');
  assert.ok(source.indexOf('remove_var("SOLH_SCREENCAST_PORTAL")') < source.indexOf('set_var("SOLH_SCREENCAST_PORTAL", "1")'));
  assert.ok(source.indexOf('dbus-update-activation-environment') < source.indexOf('let mut solhd ='));
  assert.match(source, /Ok\(status\) if status\.success\(\)/);
  const handler = read('visor/src/vistas/manejadores.rs');
  assert.match(handler, /crate::pantalla_compartida::permisos/);
  assert.match(handler, /XDG_SESSION_TYPE/);
  assert.match(handler, /if let Some\(mask\) = allowed\s*\{\s*cb.cont\(mask\)/);
});
