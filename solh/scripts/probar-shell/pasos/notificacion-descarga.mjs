import assert from 'node:assert/strict';

export default async function ({ evaluar, esperar }) {
  const carpeta = process.env.CASA + '/prueba';
  const hasta = async expr => {
    for (let i = 0; i < 60; i++) {
      if (await evaluar(expr)) return;
      await esperar(100);
    }
    assert.fail(expr);
  };
  await hasta("!!document.querySelector('#btn-notif')");
  await evaluar("import('/webapp.js').then(() => true)");
  await evaluar(`window.dispatchEvent(new CustomEvent('solh:tewha-descarga', { detail: {
    id: 42, estado: 'terminada', nombre: 'aviso.pdf', carpeta: ${JSON.stringify(carpeta)}
  } }));`);
  const toast = "document.querySelector('#toasts .notif-texto:is([title=\"Abrir carpeta de descarga en Archivos\"], [data-tooltip=\"Abrir carpeta de descarga en Archivos\"])')";
  await hasta(`!!${toast}`);
  await evaluar(`${toast}.click()`);
  await hasta(`!!document.querySelector('#app-archivos.activa .fm-lista [role=option]') &&
    document.querySelector('#app-archivos.activa .fm-lista').textContent.includes('a.txt')`);
  assert.equal(await evaluar(`!!${toast}`), false);

  await evaluar("document.querySelector('#btn-notif').click()");
  const centro = "document.querySelector('#centro-notif:not([hidden]) .notif-texto:is([title=\"Abrir carpeta de descarga en Archivos\"], [data-tooltip=\"Abrir carpeta de descarga en Archivos\"])')";
  await hasta(`!!${centro}`);
  await evaluar(`${centro}.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))`);
  await hasta("document.querySelector('#centro-notif').hidden");
}
