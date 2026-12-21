import assert from 'node:assert/strict';

export default async function ({ evaluar, esperar }) {
  const hasta = async expr => {
    for (let i = 0; i < 80; i++) {
      if (await evaluar(expr)) return;
      await esperar(100);
    }
    assert.fail(expr);
  };
  const app = "document.querySelector('#app-navegador')";
  const dock = "document.querySelector('#dock [data-id=navegador]')";
  await hasta(`!!${dock}`);
  await evaluar(`${dock}.click()`);
  await hasta(`!!${app}?.querySelector('.nv-tab.activa')`);
  const estrella = `${app}.querySelector('.nv-favorito')`;
  const lista = `${app}.querySelector('.nv-lista-favoritos')`;
  const abrirLista = () => evaluar(`${app}.querySelector('.nv-ver-favoritos').click()`);
  await evaluar(`window.dispatchEvent(new CustomEvent('solh:navegador', { detail: {
    tipo: 'estado', pestana: 's1', url: 'https://example.invalid/guia', titulo: 'Guía de prueba',
  } }))`);
  await evaluar(`${estrella}.click()`);
  assert.equal(await evaluar(`${estrella}.getAttribute('aria-pressed')`), 'true');
  await evaluar(`${app}.querySelector('.ventana-cerrar').click()`);
  await hasta(`!${app}`);
  await evaluar(`${dock}.click()`);
  await hasta(`!!${app}?.querySelector('.nv-ver-favoritos')`);
  await abrirLista();
  assert.equal(await evaluar(`${lista}.querySelector('.nv-abrir-favorito').textContent`), 'Guía de prueba');
  // Crear una carpeta desde la cabecera y meter el favorito arrastrándolo.
  await evaluar(`${lista}.querySelector('.nv-crear-carpeta').click()`);
  await evaluar(`${lista}.querySelector('.nv-carpeta-campo').value = 'Trabajo'`);
  await evaluar(`${lista}.querySelector('.nv-carpeta-aceptar').click()`);
  const arrastrar = (origen, destino) => evaluar(`(() => {
    const datos = new DataTransfer();
    const soltar = (selector, tipo) => ${lista}.querySelector(selector).dispatchEvent(new DragEvent(tipo, { bubbles: true, cancelable: true, dataTransfer: datos }));
    soltar('${origen}', 'dragstart'); soltar('${destino}', 'dragover'); soltar('${destino}', 'drop');
  })()`);
  await arrastrar('.nv-fila-favorito', '.nv-carpeta-fav > summary');
  assert.equal(await evaluar(`${lista}.querySelectorAll('.nv-carpeta-fav .nv-abrir-favorito').length`), 1);
  await arrastrar('.nv-fila-favorito', '.nv-descargas-cab');
  assert.equal(await evaluar(`${lista}.querySelectorAll('.nv-carpeta-fav .nv-abrir-favorito').length`), 0);
  await evaluar(`${lista}.querySelector('.nv-quitar-carpeta').click()`);
  await evaluar(`${lista}.querySelector('.nv-quitar-favorito').click()`);
  assert.equal(await evaluar(`${lista}.querySelectorAll('.nv-abrir-favorito').length`), 0);
}
