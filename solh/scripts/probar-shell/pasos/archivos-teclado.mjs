// Ratón y teclado de Archivos (archivos-eventos.js): ordenar por columna, flechas, búsqueda por escritura, filtro, Ctrl+L y Enter en la ruta.
export default async function ({ evaluar, esperar, errores }) {
  const hasta = async (expr, ms = 6000) => {
    for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return true; await esperar(100); }
    throw new Error('no se cumplió: ' + expr);
  };
  const casa = process.env.CASA;
  const A = `document.querySelector('#app-archivos')`;
  const L = `${A}.querySelector('.fm-lista')`;
  const nombres = `[...${A}.querySelectorAll('.fm-lista [role=option]')].map(x => x.querySelector('.fm-nombre, [class*=nombre]')?.textContent ?? x.textContent).join('|')`;
  const elegida = `[...${A}.querySelectorAll('.fm-lista [role=option][aria-selected=true]')].map(x => x.textContent).join('|')`;
  const tecla = (key, extra = {}) => evaluar(`${L}.dispatchEvent(new KeyboardEvent('keydown', Object.assign({ key: ${JSON.stringify(key)}, bubbles: true, cancelable: true }, ${JSON.stringify(extra)})))`);
  const paso = async (nombre, fn) => { const antes = errores.length; await fn(); console.log(nombre + (errores.length > antes ? ' — CON ERRORES' : ' — ok')); };
  await hasta(`!!document.querySelector('#dock')`);
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:ubicar-archivos', { detail: ${JSON.stringify(casa + '/prueba')} }))`);
  await hasta(`${A}?.querySelectorAll('.fm-lista [role=option]').length >= 3`);
  await esperar(400);
  await evaluar(`${L}.focus()`);

  await paso('flechas: Inicio y abajo', async () => {
    await tecla('Home'); await hasta(`${elegida}.includes('a.txt')`);
    await tecla('ArrowDown'); await hasta(`${elegida}.includes('b.txt')`);
  });
  await paso('búsqueda por escritura: «f» salta a foto.png', async () => {
    await tecla('f'); await hasta(`${elegida}.includes('foto.png')`);
  });
  await paso('ordenar por nombre al revés con la cabecera', async () => {
    const antes = await evaluar(nombres);
    const cab = `${A}.querySelector('.fm-cab button[data-campo]')`;
    if (!(await evaluar(`!!${cab}`))) await tecla('2', { ctrlKey: true }); // la cabecera existe en la vista de lista
    await evaluar(`${A}.querySelector('.fm-cab button[data-campo]')?.click()`);
    await hasta(`${nombres} !== ${JSON.stringify(antes)}`);
    console.log('   ' + (await evaluar(nombres)).replace(/\s+/g, ' ').slice(0, 80));
  });
  await paso('filtro por nombre y Escape', async () => {
    await evaluar(`(() => { const f = ${A}.querySelector('.fm-filtro'); f.value = 'foto'; f.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    await hasta(`${A}.querySelectorAll('.fm-lista [role=option]').length === 1`);
    await evaluar(`${A}.querySelector('.fm-filtro').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
    await hasta(`${A}.querySelectorAll('.fm-lista [role=option]').length >= 3`);
  });
  await paso('Ctrl+L edita la ruta y Enter navega', async () => {
    await tecla('l', { ctrlKey: true });
    await hasta(`document.activeElement === ${A}.querySelector('.fm-ruta')`);
    await evaluar(`(() => { const c = ${A}.querySelector('.fm-ruta'); c.value = '~'; c.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); })()`);
    await hasta(`[...${A}.querySelectorAll('.fm-lista [role=option]')].some(x => x.textContent.includes('Proyectos'))`);
  });
}
