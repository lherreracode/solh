// «Abrir» con la aplicación ya abierta abre otra ventana, y cerrar una no se lleva la otra.
import assert from 'node:assert/strict';

export default async function ({ evaluar, captura, esperar }) {
  const hasta = async expr => {
    for (let i = 0; i < 100; i++) {
      if (await evaluar(expr)) return;
      await esperar(100);
    }
    assert.fail(expr);
  };
  await hasta(`!!document.querySelector('#dock')`);
  for (const id of ['archivos', 'navegador', 'terminal', 'calendario', 'calculadora', 'procesos']) {
    const ventanas = `[...document.querySelectorAll('#apps [data-app=${id}]')]`;
    const llenas = n => `${ventanas}.length === ${n} && ${ventanas}.every(v => v.querySelector('.ventana-contenido').childElementCount)`;
    // Clic derecho → «Abrir» en el menú de SOLH.
    const abrir = async () => {
      await evaluar(`(() => {
        const menu = document.querySelector('#menu-solh');
        if (!menu.matches(':popover-open')) menu.showPopover();
      })()`);
      await hasta(`!!document.querySelector('#menu-solh [data-id=${id}]')`);
      await evaluar(`document.querySelector('#menu-solh [data-id=${id}]').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
      await evaluar(`[...document.querySelectorAll('.menu-ctx button')].find(b => b.textContent === 'Abrir').click()`);
    };
    await abrir();
    await hasta(llenas(1));
    await esperar(1000);
    await abrir();
    await hasta(llenas(2));
    await esperar(600);
    await captura('dos-' + id);
    await evaluar(`${ventanas}[0].querySelector('.ventana-cerrar').click()`);
    await hasta(llenas(1));
    // Con solo la segunda abierta, abrir la aplicación la trae al frente en vez de crear otra.
    await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: '${id}' } }))`);
    await esperar(800);
    await hasta(llenas(1));
    await evaluar(`${ventanas}[0].querySelector('.ventana-cerrar').click()`);
    await hasta(llenas(0));
    console.log(`${id}: abre dos y cierra cada una`);
  }
}
