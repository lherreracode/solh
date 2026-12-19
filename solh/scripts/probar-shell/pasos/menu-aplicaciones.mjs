import assert from 'node:assert/strict';

export default async function ({ evaluar, esperar, captura }) {
  const hasta = async expr => { for (let i = 0; i < 100; i++) { if (await evaluar(expr)) return; await esperar(100); } assert.fail(expr); };
  await hasta(`!!document.querySelector('#dock .mosaico')`);
  await evaluar(`document.querySelector('#btn-logo').click()`);
  await hasta(`document.querySelectorAll('#menu-solh .menu-apps button').length > 5`);
  await captura('menu-aplicaciones');
  const buscar = `document.querySelector('#menu-solh input[type=search]')`;
  await evaluar(`${buscar}.value = 'calcu'; ${buscar}.dispatchEvent(new Event('input'))`);
  assert.equal(await evaluar(`document.querySelectorAll('#menu-solh .menu-apps button').length`), 1);
  // Fijar al dock con el clic derecho y liberar.
  const item = `document.querySelector('#menu-solh .menu-apps button')`;
  const derecho = `${item}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`;
  await evaluar(derecho);
  await evaluar(`document.querySelector('.menu-ctx button').click()`);
  await hasta(`!!document.querySelector('#dock [data-id=calculadora]')`);
  await evaluar(derecho);
  await evaluar(`document.querySelector('.menu-ctx button').click()`);
  await hasta(`!document.querySelector('#dock [data-id=calculadora]')`);
  await evaluar(`${item}.click()`);
  await hasta(`!!document.querySelector('#app-calculadora.ventana-en-foco') && !document.querySelector('#menu-solh:popover-open')`);
}
