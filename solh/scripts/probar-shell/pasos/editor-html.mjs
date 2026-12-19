// Editor: an .html file gets a bar with «Ver como página», which shows the page rendered (isolated frame) instead of the code; Markdown keeps its own bar.
export default async function ({ evaluar, captura, esperar }) {
  const fs = await import('node:fs');
  const hasta = async (expr, ms = 8000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  const R = `document.querySelector('#app-editor')`;
  await hasta(`!!document.querySelector('#dock')`);
  const pagina = process.env.CASA + '/prueba/pagina.html';
  fs.writeFileSync(pagina, '<!doctype html><title>Prueba</title><style>h1 { color: rgb(200, 0, 0); }</style><h1 id="t">Hola página</h1><script>window.parent.__ejecutoScript = true;</script>\n');
  fs.writeFileSync(process.env.CASA + '/prueba/notas.md', '# Notas\n');
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-editor', { detail: { ruta: ${JSON.stringify(pagina)}, proyecto: false } }))`);
  await hasta(`[...${R}.querySelectorAll('.ed-tab')].some(t => t.textContent.includes('pagina.html'))`);
  await hasta(`!${R}.querySelector('.ed-barra-md').hidden`);
  const barra = await evaluar(`${R}.querySelector('.ed-barra-md').textContent`);
  if (!barra.includes('pagina.html · HTML')) throw new Error('la barra no dice «pagina.html · HTML»: ' + barra);
  const boton = `[...${R}.querySelectorAll('.ed-barra-md button')].find(b => b.textContent === 'Ver como página')`;
  await hasta(`!!${boton}`);
  await evaluar(`${boton}.click()`);
  const marco = `${R}.querySelector('.ed-previa iframe')`;
  await hasta(`!!${marco} && !${R}.querySelector('.ed-previa').hidden`);
  const estado = JSON.parse(await evaluar(`JSON.stringify({
    sandbox: ${marco}.getAttribute('sandbox'),
    srcdoc: ${marco}.srcdoc,
    codigoOculto: getComputedStyle(${R}.querySelector('.ed-cm')).display === 'none',
    volver: [...${R}.querySelectorAll('.ed-barra-md button')].some(b => b.textContent === 'Volver a editar'),
  })`));
  if (estado.sandbox !== '') throw new Error('el marco tiene que estar aislado (sandbox vacío): ' + estado.sandbox);
  if (!estado.srcdoc.includes('<h1 id="t">Hola página</h1>')) throw new Error('el marco no muestra el documento: ' + estado.srcdoc.slice(0, 80));
  if (!estado.codigoOculto) throw new Error('el código sigue visible en «Ver como página»');
  if (!estado.volver) throw new Error('falta «Volver a editar»');
  await esperar(500);
  if (await evaluar(`window.__ejecutoScript === true`)) throw new Error('el script de la página llegó al shell');
  await captura('editor-html-pagina');
  console.log('Ver como página: marco aislado con el documento, código oculto');
  // Editing while «Al lado» updates the page.
  await evaluar(`[...${R}.querySelectorAll('.ed-barra-md button')].find(b => b.textContent === 'Al lado').click()`);
  await hasta(`getComputedStyle(${R}.querySelector('.ed-cm')).display !== 'none'`);
  await evaluar(`${R}.querySelector('.cm-content').focus()`);
  await evaluar(`document.execCommand('insertText', false, '<p>Texto nuevo</p>')`);
  await hasta(`${marco}?.srcdoc.includes('<p>Texto nuevo</p>')`);
  console.log('Al lado: la página se actualiza mientras se escribe');
  await evaluar(`[...${R}.querySelectorAll('.ed-barra-md button')].find(b => b.textContent === 'Al lado').click()`);
  await hasta(`${R}.querySelector('.ed-previa').hidden`);
  // Markdown keeps its own bar and wording.
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-editor', { detail: { ruta: ${JSON.stringify(process.env.CASA + '/prueba/notas.md')}, proyecto: false } }))`);
  await hasta(`[...${R}.querySelectorAll('.ed-barra-md button')].some(b => b.textContent === 'Ver con formato')`);
  await hasta(`${R}.querySelector('.ed-barra-md').textContent.includes('notas.md · Markdown')`);
  console.log('Markdown sigue con «Ver con formato»');
}
