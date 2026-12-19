import test from 'node:test';
import assert from 'node:assert/strict';
const { moverPestana, conectarOrdenPestanas } = await import('../../profiles/kiosk/shell/navegador-orden.js');

test('tabs can move left and right while preserving identity and active state', () => {
  const tabs = ['a', 'b', 'c'].map(id => ({ id }));
  const active = tabs[1];
  assert.equal(moverPestana(tabs, 'a', 'c', true), true);
  assert.deepEqual(tabs.map(t => t.id), ['b', 'c', 'a']);
  assert.equal(tabs[0], active);
  assert.equal(moverPestana(tabs, 'a', 'b', false), true);
  assert.deepEqual(tabs.map(t => t.id), ['a', 'b', 'c']);
  for (const [source, target] of [['a', 'a'], ['missing', 'b'], ['a', 'missing']]) {
    assert.equal(moverPestana(tabs, source, target), false);
    assert.deepEqual(tabs.map(t => t.id), ['a', 'b', 'c']);
  }
});

function fixture() {
  const handlers = {};
  const nodes = ['a', 'b', 'c'].map((id, i) => ({
    dataset: { pestana: id },
    classList: { add() {}, remove() {}, toggle() {} },
    closest(selector) { return selector === '.nv-tab' ? this : null; },
    getBoundingClientRect: () => ({ left: i * 100, right: (i + 1) * 100, width: 100 }),
  }));
  const list = {
    addEventListener(type, listener) { handlers[type] = listener; },
    contains: node => nodes.includes(node),
    querySelectorAll: () => nodes,
    getBoundingClientRect: () => ({ left: 0, right: 300 }),
    scrollLeft: 0,
  };
  const tabs = nodes.map(n => ({ id: n.dataset.pestana }));
  let paints = 0;
  const controller = conectarOrdenPestanas(list, { pestanas: () => tabs, alTerminar: () => paints++ });
  const fire = (type, index, clientX) => {
    let prevented = false;
    handlers[type]({ target: nodes[index], clientX, preventDefault() { prevented = true; },
      stopPropagation() {}, dataTransfer: { setData() {} } });
    return prevented;
  };
  return { controller, tabs, fire, paints: () => paints };
}

test('drag/drop uses the pointer side of the target and ignores foreign drops', () => {
  const f = fixture();
  assert.equal(f.fire('drop', 2, 290), false);
  f.fire('dragstart', 0, 20);
  assert.equal(f.controller.enCurso, true);
  assert.equal(f.fire('dragover', 2, 290), true);
  f.fire('drop', 2, 290);
  assert.deepEqual(f.tabs.map(t => t.id), ['b', 'c', 'a']);
  assert.equal(f.controller.enCurso, false);
  assert.equal(f.paints(), 1);
});

test('cancelled drag preserves tab order and clears deferred rendering', () => {
  const f = fixture();
  f.fire('dragstart', 1, 120);
  f.fire('dragend', 1, 120);
  assert.deepEqual(f.tabs.map(t => t.id), ['a', 'b', 'c']);
  assert.equal(f.controller.enCurso, false);
  assert.equal(f.paints(), 1);
});
