import test from 'node:test';
import assert from 'node:assert/strict';
import { crearCargadorHojas } from '../../profiles/kiosk/shell/cargar-hojas.js';

function docFalso() {
  const head = { children: [], append(n) { this.children.push(n); n.parentNode = this; } };
  return {
    head,
    createElement(tag) {
      const listeners = {};
      return {
        tag, rel: '', href: '',
        addEventListener(ev, fn) { (listeners[ev] ??= []).push(fn); },
        dispatch(ev) { for (const fn of listeners[ev] ?? []) fn(); },
        remove() {
          const i = head.children.indexOf(this);
          if (i >= 0) head.children.splice(i, 1);
          this.parentNode = null;
        },
      };
    },
  };
}

test('una hoja exitosa se carga una sola vez', async () => {
  const doc = docFalso();
  const { cargarHojas } = crearCargadorHojas({ doc, timeoutMs: 1000 });
  const p1 = cargarHojas(['/a.css']);
  const p2 = cargarHojas(['/a.css']);
  assert.equal(doc.head.children.length, 1);
  doc.head.children[0].dispatch('load');
  await Promise.all([p1, p2]);
  await cargarHojas(['/a.css']);
  assert.equal(doc.head.children.length, 1);
});

test('una hoja fallida se quita y puede reintentarse', async () => {
  const doc = docFalso();
  const { cargarHojas } = crearCargadorHojas({ doc, timeoutMs: 1000 });
  const p1 = cargarHojas(['/b.css']);
  assert.equal(doc.head.children.length, 1);
  doc.head.children[0].dispatch('error');
  await p1;
  assert.equal(doc.head.children.length, 0); // se quitó el link fallido

  const p2 = cargarHojas(['/b.css']);
  assert.equal(doc.head.children.length, 1); // reintento real
  doc.head.children[0].dispatch('load');
  await p2;
  assert.equal(doc.head.children.length, 1);
});

test('solicitudes concurrentes comparten una sola carga pendiente', async () => {
  const doc = docFalso();
  const { cargarHojas } = crearCargadorHojas({ doc, timeoutMs: 1000 });
  const p = Promise.all([cargarHojas(['/c.css']), cargarHojas(['/c.css', '/c.css'])]);
  assert.equal(doc.head.children.length, 1);
  doc.head.children[0].dispatch('load');
  await p;
  assert.equal(doc.head.children.length, 1);
});

test('timeout permite reintentar (no queda bloqueado)', async () => {
  const doc = docFalso();
  const original = globalThis.setTimeout;
  let dispara;
  globalThis.setTimeout = (fn) => { dispara = fn; return 1; };
  try {
    const { cargarHojas } = crearCargadorHojas({ doc, timeoutMs: 10 });
    const p1 = cargarHojas(['/t.css']);
    assert.equal(doc.head.children.length, 1);
    dispara(); // vence el timeout
    await p1;
    assert.equal(doc.head.children.length, 0);

    const p2 = cargarHojas(['/t.css']);
    assert.equal(doc.head.children.length, 1);
    doc.head.children[0].dispatch('load');
    await p2;
  } finally {
    globalThis.setTimeout = original;
  }
});
