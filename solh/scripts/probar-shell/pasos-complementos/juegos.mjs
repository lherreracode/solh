// Los juegos de LH (Corre y Mundo) montados con el motor común: cada uno muestra su marcador y avanza al jugar.
export default async function ({ evaluar, esperar, captura }) {
  const hasta = async (expr, ms = 8000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return true; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  await hasta(`!!document.querySelector('#dock')`);
  for (const [id, etiqueta, ajena] of [['runner', 'Puntos', 'Monedas'], ['world', 'Monedas', 'Puntos']]) {
    const A = `document.querySelector('#app-${id}')`;
    await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: '${id}' } }))`);
    await hasta(`!!${A}?.querySelector('.juego-lh canvas')`);
    const marcador = `${A}.querySelector('.juego-lh footer span').textContent`;
    const boton = `${A}.querySelector('.juego-lh footer button')`;
    if (!(await evaluar(marcador)).startsWith(etiqueta) || (await evaluar(marcador)).includes(ajena)) throw new Error(`${id}: marcador «${await evaluar(marcador)}»`);
    await evaluar(`${boton}.click()`);
    await hasta(`${boton}.textContent === 'Pausar'`);
    if (id === 'world') await evaluar(`${A}.querySelector('canvas').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }))`);
    await esperar(1500);
    await captura('juego-' + id);
    console.log(`${id}: ${await evaluar(marcador)} · botón «${await evaluar(`${boton}.textContent`)}»`);
    await evaluar(`${A}.querySelector('.ventana-cerrar').click()`);
    await hasta(`!${A}`);
  }
}
