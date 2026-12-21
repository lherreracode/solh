// Terminal: si el shell se recarga (o el visor se cae), las terminales siguen en marcha y la app vuelve a mostrarlas, con la misma shell y
// lo que ya habían escrito, sin teclear nada por su cuenta.
export default async function ({ evaluar, esperar, errores }) {
  const hasta = async (expr, ms = 8000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr).catch(() => false)) return; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  const abrirApp = () => evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'terminal' } }))`);
  const pestanas = () => evaluar(`[...document.querySelectorAll('#app-terminal .tm-tabs .ed-tab-nombre')].map(x => x.textContent)`);
  const escribir = texto => evaluar(`(() => { const t = document.querySelector('#app-terminal .xterm-helper-textarea'); t.focus();
    const d = new DataTransfer(); d.setData('text/plain', ${JSON.stringify(texto)}); t.dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true }));
    t.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true, cancelable: true })); })()`);
  // Sin WebGL las filas quedan en el DOM y se pueden leer.
  const pantalla = `document.querySelector('#app-terminal .xterm-rows')?.textContent ?? ''`;
  const preparar = async () => { await hasta(`!!document.querySelector('#dock')`); await evaluar(`document.documentElement.dataset.gpu = '0'`); await abrirApp(); await hasta(`!!document.querySelector('#app-terminal .xterm-rows')`); };

  await preparar();
  await esperar(800);
  await escribir('MARCA=siguevivo; echo antes-de""-recargar');
  await hasta(`(${pantalla}).includes('antes-de-recargar')`);
  await evaluar(`window.__viejo = true; location.reload()`);
  await hasta(`!window.__viejo && document.readyState === 'complete'`);
  await preparar();
  await hasta(`(${pantalla}).includes('antes-de-recargar')`);
  await escribir('echo $MARCA-ok');
  await hasta(`(${pantalla}).includes('siguevivo-ok')`);
  const nombres = await pestanas();
  if (nombres.length !== 1 || nombres[0] !== 'Terminal 1') throw new Error('pestañas tras recargar: ' + nombres.join(', '));
  if (errores.length) throw new Error(errores.join('\n'));
  console.log('OK: la terminal se recuperó tras recargar el shell');
}
