import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const config = readFileSync(new URL('../../profiles/kiosk/labwc/rc.xml', import.meta.url), 'utf8');
const actions = new Map([...config.matchAll(/<keybind key="([^"]+)">\s*<action name="Execute" command="([^"]+)"\s*\/>\s*<\/keybind>/g)]
  .map(([, key, command]) => [key, command]));

test('volume down uses the multimedia key without binding plain F10', () => {
  assert.equal(actions.get('XF86AudioLowerVolume')?.split(' &amp;&amp; ')[0], "sh -c 'wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-");
  assert.doesNotMatch(config, /<keybind key="F10">/);
});

test('volume up uses the multimedia key, capped at 100%, without binding plain F11', () => {
  assert.equal(actions.get('XF86AudioRaiseVolume')?.split(' &amp;&amp; ')[0], "sh -c 'wpctl set-volume --limit 1.0 @DEFAULT_AUDIO_SINK@ 5%+");
  assert.doesNotMatch(config, /<keybind key="F11">/);
});

test('las teclas de volumen muestran el indicador solo si el ajuste tiene éxito', () => {
  for (const key of ['XF86AudioLowerVolume', 'XF86AudioRaiseVolume']) {
    assert.ok(actions.get(key)?.includes(' &amp;&amp; exec &quot;${SOLH_BIN:-/usr/local/bin}/solh-sesion&quot; volumen-osd'));
  }
});

test('F9 y la tecla multimedia alternan el silencio y muestran el indicador', () => {
  const comando = "sh -c 'wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle &amp;&amp; exec &quot;${SOLH_BIN:-/usr/local/bin}/solh-sesion&quot; volumen-osd'";
  for (const tecla of ['F9', 'XF86AudioMute']) {
    assert.equal(actions.get(tecla), comando);
  }
});

test('Alt+F4 sobre el escritorio avisa al visor y solo cierra la ventana enfocada si es otra', () => {
  const regla = config.match(/<keybind key="A-F4">([\s\S]*?)<\/keybind>/)?.[1] ?? '';
  assert.match(regla, /<action name="If">\s*<query identifier="ar\.com\.solh\.Escritorio"\/>/);
  const [, entonces = '', sino = ''] = regla.match(/<then>([\s\S]*?)<\/then>\s*<else>([\s\S]*?)<\/else>/) ?? [];
  assert.match(entonces, /solh-visor&quot; --cerrar-ventana/);
  assert.doesNotMatch(entonces, /name="Close"/);
  assert.match(sino, /<action name="Close"\/>/);
});
