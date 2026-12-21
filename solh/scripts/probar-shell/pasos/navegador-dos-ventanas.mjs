// Dos ventanas del Navegador: cada una con sus pestañas, y lo que avisa el visor va solo a la dueña.
import assert from 'node:assert/strict';

export default async function ({ evaluar, esperar }) {
  const hasta = async expr => {
    for (let i = 0; i < 100; i++) {
      if (await evaluar(expr)) return;
      await esperar(100);
    }
    assert.fail(expr);
  };
  const ventanas = `[...document.querySelectorAll('#apps [data-app=navegador]')]`;
  const pestanas = () => evaluar(`${ventanas}.map(v => [...v.querySelectorAll('.nv-tab')].map(t => t.dataset.pestana))`);
  const abrir = async () => {
    await evaluar(`document.querySelector('#dock [data-id=navegador]').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    await evaluar(`[...document.querySelectorAll('.menu-ctx button')].find(b => b.textContent === 'Abrir').click()`);
    await esperar(1500);
  };
  const avisar = d => evaluar(`dispatchEvent(new CustomEvent('solh:navegador', { detail: ${JSON.stringify(d)} }))`);
  await hasta(`!!document.querySelector('#dock [data-id=navegador]')`);
  await abrir();
  await abrir();
  await hasta(`${ventanas}.length === 2 && ${ventanas}.every(v => v.querySelector('.nv-tab'))`);
  const [[a], [b]] = await pestanas();
  assert.notEqual(a, b);

  await avisar({ tipo: 'nueva', pestana: 'v900', origen: b });
  assert.deepEqual(await pestanas(), [[a], [b, 'v900']]);
  await avisar({ tipo: 'atajo', pestana: a, atajo: 'nueva' });
  assert.deepEqual((await pestanas()).map(p => p.length), [2, 2]);
  await avisar({ tipo: 'cerrada', pestana: 'v900' });
  assert.deepEqual((await pestanas()).map(p => p.length), [2, 1]);

  await evaluar(`${ventanas}[0].querySelector('.ventana-cerrar').click()`);
  await hasta(`${ventanas}.length === 1`);
  assert.deepEqual(await pestanas(), [[b]]);
}
