import assert from 'node:assert/strict';
import { createServer } from 'node:http';

export default async function ({ evaluar, evaluarEn, objetivos, esperar }) {
  const sitio = createServer((_, r) => {
    r.writeHead(200, { 'Content-Type': 'text/html' });
    r.end('<title>Pestaña de prueba</title><h1>Inspector</h1>');
  });
  await new Promise(r => sitio.listen(0, '127.0.0.1', r));
  const url = `http://127.0.0.1:${sitio.address().port}/`;
  const hasta = async (f, detalle) => {
    for (let i = 0; i < 100; i++) {
      if (await f()) return;
      await esperar(100);
    }
    assert.fail(detalle);
  };
  const inspector = async () => (await objetivos()).some(t => t.url.startsWith('devtools://devtools/'));
  const f12 = () => evaluar(`document.querySelector('#app-navegador .nv-direccion')
    .dispatchEvent(new KeyboardEvent('keydown', { key: 'F12', bubbles: true, cancelable: true }))`);
  try {
    await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-url', { detail: { url: ${JSON.stringify(url)} } }))`);
    await hasta(async () => {
      const pestana = (await objetivos()).find(t => t.url === url);
      return pestana && await evaluarEn(pestana, 'document.readyState === "complete" && document.visibilityState === "visible"');
    }, 'No se cargó la pestaña local visible.');
    await f12();
    await hasta(inspector, 'F12 no abrió el inspector.');
    await f12();
    await hasta(async () => !(await inspector()), 'F12 no cerró el inspector.');
  } finally {
    await new Promise(r => sitio.close(r));
  }
}
