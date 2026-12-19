// node --test polkit/probar-regla.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const fuente = readFileSync(new URL('50-solh-discos.rules', import.meta.url), 'utf8');

const nodo = (path, mountpoints = [], children) => ({ path, mountpoints, ...(children && { children }) });
// SOLH corriendo desde un USB cifrado (sda), un pendrive montado (sdb) y un disco interno (nvme0n1).
const EQUIPO = [
  nodo('/dev/sda', [], [nodo('/dev/sda1'), nodo('/dev/sda2', [], [nodo('/dev/mapper/solh', ['/'])])]),
  nodo('/dev/sdb', [], [nodo('/dev/sdb1', ['/media/solh/PEN'])]),
  nodo('/dev/nvme0n1', [], [nodo('/dev/nvme0n1p1', [null])]),
];

function decidir(device, { removible = 'true', sudo = true, active = true, id = 'org.freedesktop.udisks2.open-device', lsblk } = {}) {
  const reglas = [];
  const polkit = {
    Result: { YES: 'yes' },
    addRule: (f) => { reglas.push(f); },
    spawn: (cmd) => (lsblk ?? (() => JSON.stringify({ blockdevices: EQUIPO })))(cmd),
  };
  new Function('polkit', fuente)(polkit);
  const datos = { 'drive.removable': removible, device };
  for (const regla of reglas) {
    const r = regla({ id, lookup: (k) => datos[k] }, { local: true, active, user: 'cualquiera', pid: 1, isInGroup: (g) => sudo && g === 'sudo' });
    if (r !== undefined) return r;
  }
  return undefined;
}

test('un pendrive se puede abrir sin clave, entero o por partición', () => {
  assert.equal(decidir('/dev/sdb'), 'yes');
  assert.equal(decidir('/dev/sdb1'), 'yes');
});

test('el disco del que corre el sistema no, aunque sea extraíble', () => {
  for (const d of ['/dev/sda', '/dev/sda1', '/dev/sda2', '/dev/mapper/solh']) assert.equal(decidir(d), undefined, d);
});

test('basta con que lleve /boot, /home o la memoria de intercambio', () => {
  for (const m of ['/boot', '/boot/efi', '/usr', '/var', '/home', '[SWAP]']) {
    const lsblk = () => JSON.stringify({ blockdevices: [nodo('/dev/sdc', [], [nodo('/dev/sdc1', [m])])] });
    assert.equal(decidir('/dev/sdc', { lsblk }), undefined, m);
  }
});

test('ante la duda no se permite', () => {
  assert.equal(decidir('/dev/sdz'), undefined);
  assert.equal(decidir(undefined), undefined);
  assert.equal(decidir('/dev/sdb', { lsblk: () => { throw new Error('sin lsblk'); } }), undefined);
  assert.equal(decidir('/dev/sdb', { lsblk: () => 'basura' }), undefined);
});

test('el resto de las condiciones sigue valiendo', () => {
  assert.equal(decidir('/dev/sdb', { sudo: false }), undefined, 'fuera del grupo sudo');
  assert.equal(decidir('/dev/sdb', { active: false }), undefined);
  assert.equal(decidir('/dev/sdb', { id: 'org.freedesktop.udisks2.modify-device-other-seat' }), undefined);
  assert.equal(decidir('/dev/sdb', { id: 'org.freedesktop.udisks2.encrypted-unlock-system' }), undefined);
});

const INTERNO = [
  'org.freedesktop.udisks2.open-device-system',
  'org.freedesktop.udisks2.modify-device-system',
  'org.freedesktop.udisks2.filesystem-mount-system',
  'org.freedesktop.udisks2.filesystem-take-ownership',
];

test('un disco interno se puede abrir, formatear, borrarle particiones, montar y tomar posesión, desde cualquier programa de la sesión', () => {
  for (const id of INTERNO) {
    assert.equal(decidir('/dev/nvme0n1', { id, removible: 'false' }), 'yes', id);
    assert.equal(decidir('/dev/nvme0n1p1', { id, removible: 'false' }), 'yes', id);
  }
});

test('el disco del sistema nunca, para ninguna acción', () => {
  for (const id of [...INTERNO, 'org.freedesktop.udisks2.modify-device', 'org.freedesktop.udisks2.filesystem-mount']) {
    for (const d of ['/dev/sda', '/dev/sda2', '/dev/mapper/solh']) assert.equal(decidir(d, { id, removible: 'false' }), undefined, `${id} ${d}`);
  }
});

test('disco interno: ante la duda no se permite', () => {
  const o = { id: 'org.freedesktop.udisks2.modify-device-system', removible: 'false' };
  assert.equal(decidir('/dev/sdz', o), undefined, 'disco desconocido');
  assert.equal(decidir('/dev/nvme0n1', { ...o, lsblk: () => { throw new Error('sin lsblk'); } }), undefined);
  assert.equal(decidir('/dev/nvme0n1', { ...o, sudo: false }), undefined);
});
