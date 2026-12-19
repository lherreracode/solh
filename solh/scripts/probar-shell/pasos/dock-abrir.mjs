import assert from 'node:assert/strict';

export default async function ({ evaluar, esperar }) {
  const hasta = async (expr) => {
    for (let i = 0; i < 100; i++) {
      if (await evaluar(expr)) return;
      await esperar(100);
    }
    assert.fail(expr);
  };
  const boton = 'document.querySelector("#dock [data-id=editor]")';
  const abrir = async () => {
    await evaluar(`${boton}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    assert.deepEqual(await evaluar(`[...document.querySelectorAll('.menu-ctx button')].map(b => b.textContent)`), ['Abrir', 'Liberar del dock']);
    await evaluar(`document.querySelector('.menu-ctx button').click()`);
  };
  // Un Editor limpio no requiere el servicio para elegir proyecto.
  await evaluar(`(() => {
    const original = window.fetch;
    window.fetch = (url, ...args) => new URL(url).pathname === '/api/archivos/lugares'
      ? Promise.resolve(Response.json([])) : original(url, ...args);
  })()`);
  await hasta(`!!${boton}`);
  await abrir();
  await hasta(`!!document.querySelector('#app-editor.ventana-en-foco .ed-tabs')`);
  const sesion = '{"proyecto":"/proyecto-previo","pestanas":["/proyecto-previo/notas.txt"]}';
  await evaluar(`localStorage.setItem('solh.editor.sesion', ${JSON.stringify(sesion)})`);
  await abrir();
  await hasta(`document.querySelectorAll('#apps [data-app=editor].activa .ed-tabs').length === 2`);
  assert.equal(await evaluar(`document.querySelectorAll('#apps [data-app=editor].ventana-en-foco .ed-tabs [role=tab]').length`), 0);
  assert.equal(await evaluar(`localStorage.getItem('solh.editor.sesion')`), sesion);
  await evaluar(`${boton}.click()`);
  assert.equal(await evaluar(`document.querySelectorAll('#apps [data-app=editor].activa').length`), 2);
  await evaluar(`document.querySelector('#apps [data-app=editor].ventana-en-foco .ventana-cerrar').click()`);
  await hasta(`document.querySelectorAll('#apps [data-app=editor].activa').length === 1`);
  assert.equal(await evaluar(`${boton}.getAttribute('aria-pressed')`), 'true');
}
