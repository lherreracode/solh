// Contrato de cierre (PLAN-SOLID-COMPLEMENTOS.md, paso 2): abrir y cerrar cada complemento dos veces no deja escuchas vivas en window ni en
// document. Se cuentan las que se agregaron y no se quitaron (ni con removeEventListener ni abortando su señal).
export default async function ({ evaluar, esperar, errores }) {
  const hasta = async (expr, ms = 10000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return true; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  await hasta(`!!document.querySelector('#dock')`);
  // Contador de escuchas globales vivas. Se instala ahora: lo que el escritorio dejó al arrancar queda fuera de la cuenta.
  await evaluar(`(() => {
    const vivas = new Set(); window.__escuchas = vivas;
    const ids = new WeakMap(); let n = 0;
    const clave = (t, tipo, f) => { if (!ids.has(f)) ids.set(f, ++n); return (t === window ? 'window' : 'document') + ':' + tipo + ':' + ids.get(f); };
    const agregar = EventTarget.prototype.addEventListener, quitar = EventTarget.prototype.removeEventListener;
    EventTarget.prototype.addEventListener = function (tipo, f, op) {
      if ((this === window || this === document) && f) {
        const k = clave(this, tipo, f);
        const senal = typeof op === 'object' ? op?.signal : null;
        if (!senal?.aborted) { vivas.add(k); senal?.addEventListener('abort', () => vivas.delete(k)); }
      }
      return agregar.call(this, tipo, f, op);
    };
    EventTarget.prototype.removeEventListener = function (tipo, f, op) {
      if ((this === window || this === document) && f) vivas.delete(clave(this, tipo, f));
      return quitar.call(this, tipo, f, op);
    };
  })()`);
  const ids = await evaluar(`(document.documentElement.dataset.complementos ?? '').split(' ').filter(x => x && !['editor', 'docker'].includes(x))`);
  console.log('complementos: ' + ids.join(' '));
  let fugas = 0;
  for (const id of ids) {
    const vivasAntes = await evaluar(`window.__escuchas.size`);
    const errAntes = errores.length;
    for (let vuelta = 0; vuelta < 2; vuelta++) {
      await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: '${id}' } }))`);
      await hasta(`!!document.querySelector('#app-${id} .ventana-contenido')?.childElementCount`);
      await esperar(1200);
      await evaluar(`document.querySelector('#app-${id} .ventana-cerrar').click()`);
      await hasta(`!document.querySelector('#app-${id}')`);
      await esperar(400);
    }
    const quedan = (await evaluar(`window.__escuchas.size`)) - vivasAntes;
    if (quedan > 0) fugas++;
    const vivas = quedan > 0 ? ' → ' + (await evaluar(`[...window.__escuchas].map(k => k.split(':').slice(0, 2).join(':')).join(', ')`)) : '';
    console.log(`${id}: ${quedan > 0 ? quedan + ' escuchas vivas después de cerrar' + vivas : 'no deja escuchas vivas'}${errores.length > errAntes ? ' (con errores)' : ''}`);
  }
  if (fugas) throw new Error(`${fugas} complemento(s) dejan escuchas vivas al cerrarse`);
}
