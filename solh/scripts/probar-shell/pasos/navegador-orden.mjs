// Exercise tab reordering through the mounted browser UI, with page-status updates mid-drag.
export default async function ({ evaluar, esperar }) {
  const until = async expression => {
    for (let i = 0; i < 80; i++) {
      if (await evaluar(expression)) return;
      await esperar(100);
    }
    throw new Error('Tab reordering condition failed: ' + expression);
  };
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'navegador' } }))`);
  await until(`!!document.querySelector('#app-navegador .nv-tab')`);
  await evaluar(`(() => {
    const button = document.querySelector('#app-navegador .nv-nueva');
    button.click(); button.click();
  })()`);
  await until(`document.querySelectorAll('#app-navegador .nv-tab').length === 3`);
  const result = await evaluar(`(() => {
    const list = document.querySelector('#app-navegador .nv-tabs');
    const tabs = [...list.querySelectorAll('.nv-tab')];
    const original = tabs.map(t => t.dataset.pestana);
    const active = list.querySelector('[aria-selected="true"]').dataset.pestana;
    const transfer = new DataTransfer();
    tabs[0].dispatchEvent(new DragEvent('dragstart', { bubbles: true, dataTransfer: transfer }));
    window.dispatchEvent(new CustomEvent('solh:navegador', {
      detail: { tipo: 'estado', pestana: original[0], titulo: 'Updated during drag', url: 'about:blank' }
    }));
    const keptSource = list.contains(tabs[0]);
    const x = tabs[2].getBoundingClientRect().right - 2;
    tabs[2].dispatchEvent(new DragEvent('dragover', { bubbles: true, cancelable: true, clientX: x, dataTransfer: transfer }));
    tabs[2].dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, clientX: x, dataTransfer: transfer }));
    return {
      original, actual: [...list.querySelectorAll('.nv-tab')].map(t => t.dataset.pestana),
      active, activeAfter: list.querySelector('[aria-selected="true"]').dataset.pestana,
      keptSource, titleUpdated: list.lastElementChild.textContent.includes('Updated during drag')
    };
  })()`);
  if (JSON.stringify(result.actual) !== JSON.stringify([...result.original.slice(1), result.original[0]]) ||
      result.active !== result.activeAfter || !result.keptSource || !result.titleUpdated) {
    throw new Error('Tab reordering lost order, active identity or deferred status: ' + JSON.stringify(result));
  }
}
