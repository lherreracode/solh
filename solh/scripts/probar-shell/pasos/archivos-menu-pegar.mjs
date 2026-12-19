export default async function ({ evaluar, esperar, errores }) {
  const hasta = async (expr, ms = 6000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  const A = `document.querySelector('#app-archivos')`;
  await hasta(`!!document.querySelector('#dock')`);
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:ubicar-archivos', { detail: ${JSON.stringify(process.env.CASA + '/prueba')} }))`);
  await hasta(`${A}?.querySelectorAll('.fm-lista [role=option]').length >= 3`);
  const antes = errores.length;
  await evaluar(`(() => { const f = [...${A}.querySelectorAll('.fm-lista [role=option]')].find(x => x.textContent.includes('a.txt')); const r = f.getBoundingClientRect(); f.dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: r.x + 20, clientY: r.y + 5 })); ${A}.querySelector('.fm-lista').dispatchEvent(new KeyboardEvent('keydown', { key: 'c', ctrlKey: true, bubbles: true })); })()`);
  await evaluar(`${A}.querySelector('.fm-lista').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 700, clientY: 650 }))`);
  await hasta(`!!${A}.querySelector('.fm-menu:not([hidden])')`);
  console.log('menú del área vacía: ' + await evaluar(`[...${A}.querySelectorAll('.fm-menu:not([hidden]) [role=menuitem]')].map(b => b.textContent.trim() + (b.disabled ? ' (off)' : '')).join(' | ')`));
  console.log(errores.length > antes ? 'CON ERRORES: ' + errores.slice(antes).join(' / ') : 'sin errores');
}
