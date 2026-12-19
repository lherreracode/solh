// Desktop system widget: one glass card with one row per metric, each with a usage bar and its value.
export default async function ({ evaluar, captura, esperar }) {
  const hasta = async (expr, ms = 8000) => {
    for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return true; await esperar(100); }
    throw new Error('no se cumplió: ' + expr);
  };
  await hasta(`!!document.querySelector('.metrica[data-id="cpu"]:not([hidden])')`);
  await esperar(2500); // second sample: the CPU usage needs two readings
  await captura('widget-escritorio');
  const filas = JSON.parse(await evaluar(`JSON.stringify([...document.querySelectorAll('#metricas .metrica:not([hidden])')].map(f => ({
    id: f.dataset.id,
    barra: !!f.querySelector('.metrica-barra'),
    valor: f.querySelector('.metrica-valor')?.textContent.trim() ?? '',
    etiqueta: f.getAttribute('aria-label') ?? '',
  })))`));
  console.log('filas: ' + filas.map(f => `${f.id}=${f.valor}`).join(' | '));
  for (const id of ['cpu', 'mem']) {
    const f = filas.find(x => x.id === id);
    if (!f) throw new Error(`falta la fila ${id}`);
    if (!f.barra) throw new Error(`la fila ${id} no tiene barra`);
    if (!/\d\s?%/.test(f.valor)) throw new Error(`la fila ${id} no muestra un porcentaje: «${f.valor}»`);
    if (!f.etiqueta) throw new Error(`la fila ${id} no tiene aria-label`);
  }
  if (!(await evaluar(`document.querySelector('#metricas .metrica')?.dataset.id === "red"`))) {
    throw new Error("Red debe ser la primera métrica");
  }
  const red = filas.find(x => x.id === 'red');
  if (red && !/↓.*↑/.test(red.valor)) throw new Error(`la fila de red no muestra las tasas: «${red.valor}»`);
  // Clicking a row still opens the system tab of the detail.
  await evaluar(`document.querySelector('.metrica[data-id="cpu"]').click()`);
  await hasta(`!document.querySelector('#detalle').hidden`);
  await evaluar(`document.querySelector('.metrica[data-id="cpu"]').click()`);
  await hasta(`document.querySelector('#detalle').hidden`);
}
