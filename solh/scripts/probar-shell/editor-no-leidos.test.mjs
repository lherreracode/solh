import test from 'node:test';
import assert from 'node:assert/strict';
import { noLeidos } from '../../profiles/kiosk/shell/apps/editor/editor/actividad.js';

test('reads the unread count that Teams and WhatsApp put in the page title', () => {
  assert.equal(noLeidos('(1) Chat | PAGLIAROLI, GERMAN | Microsoft Teams'), 1);
  assert.equal(noLeidos('(12) WhatsApp'), 12);
  assert.equal(noLeidos('  (3) WhatsApp'), 3);
});

test('no count when the title has no leading (N)', () => {
  assert.equal(noLeidos('Chat | Microsoft Teams'), 0);
  assert.equal(noLeidos('WhatsApp'), 0);
  assert.equal(noLeidos('Reunión (2) | Microsoft Teams'), 0);
  assert.equal(noLeidos('(0) WhatsApp'), 0);
  assert.equal(noLeidos(''), 0);
  assert.equal(noLeidos(undefined), 0);
  assert.equal(noLeidos({ toString: () => '(5) x' }), 0);
});

test('Outlook: el visor antepone el contador al título y se lee igual', () => {
  assert.equal(noLeidos('(4) Correo: Bandeja de entrada - Lucas - Outlook'), 4);
  assert.equal(noLeidos('Correo: Bandeja de entrada - Outlook'), 0);
});
