import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const vistas = readFileSync(new URL('../../visor/src/vistas/manejadores.rs', import.meta.url), 'utf8');
const menu = vistas.split('wrap_context_menu_handler!')[1]?.split('wrap_download_handler!')[0] ?? '';

test('el menú de las pestañas ofrece inspeccionar y conserva el menú del escritorio', () => {
  assert.match(menu, /if matches!\(self\.rol, Rol::Pestana\(_\)\)/);
  assert.match(menu, /add_item\(MenuId::USER_FIRST\.get_raw\(\) as i32, Some\(&cs\("Inspeccionar"\)\)\)/);
  assert.match(menu, /if !matches!\(self\.rol, Rol::Escritorio\)/);
  assert.match(menu, /m\.clear\(\)/);
});

test('inspeccionar abre el inspector en las coordenadas del clic sin alternar su cierre', () => {
  const comando = menu.split('fn on_context_menu_command(')[1] ?? '';
  assert.match(comando, /command_id != MenuId::USER_FIRST\.get_raw\(\) as i32/);
  assert.match(comando, /!matches!\(self\.rol, Rol::Pestana\(_\)\)/);
  assert.match(comando, /x: p\.xcoord\(\), y: p\.ycoord\(\)/);
  assert.match(comando, /Cliente::new\(Rol::Inspector\)/);
  assert.match(comando, /show_dev_tools\(/);
  assert.match(comando, /Some\(&punto\)/);
  assert.doesNotMatch(comando, /close_dev_tools/);
});
