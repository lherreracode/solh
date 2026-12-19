// Terminal: la salida que llega en muchos pedazos chicos se pide en pocas lecturas (solhd la agrupa), y las terminales en segundo plano se leen menos seguido:
// una oculta (otra pestaña) unas 4 veces por segundo y una visible en una ventana sin el foco unas 10. Todas se leen con una sola espera (`leer-varias`): cuenta
// las entregas de cada terminal y, con seis abiertas, que siga habiendo una sola espera y que el resto del escritorio responda (Chromium abre 6 conexiones a lo sumo).
export default async function ({ evaluar, esperar, errores }) {
  const hasta = async (expr, ms = 8000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  await hasta(`!!document.querySelector('#dock')`);
  // Se anotan las entregas de cada terminal (id y momento) y cuántas lecturas hay en curso a la vez.
  await evaluar(`(() => { const f = window.fetch; window.__leer = []; window.__enCurso = 0; window.__maxEnCurso = 0; window.fetch = (u, o) => { const s = String(u); const r = f(u, o);
    if (s.includes('/api/terminal/leer')) {
      window.__maxEnCurso = Math.max(window.__maxEnCurso, ++window.__enCurso);
      r.then(x => x.clone().json()).then(j => { const t = performance.now(); for (const id of Object.keys(j)) window.__leer.push({ id, t }); })
        .catch(() => {}).finally(() => { window.__enCurso--; });
    }
    return r; }; })()`);
  const ids = () => evaluar(`[...new Set(window.__leer.map(x => x.id))]`);
  const lecturas = async (id, ms) => { const t0 = await evaluar('performance.now()'); await esperar(ms); return evaluar(`window.__leer.filter(x => x.id === ${JSON.stringify(id)} && x.t >= ${t0}).length`); };
  const orden = (id, texto) => evaluar(`fetch('/api/terminal/escribir?id=' + ${JSON.stringify(id)}, { method: 'POST', headers: { 'X-Solh-Token': sessionStorage.getItem('solh.token') }, body: ${JSON.stringify(texto)} }).then(r => r.ok)`);
  // Unos 2,5 s de salida en pedazos de un byte, cada pocos milisegundos (como un agente de IA redibujando).
  const chorro = (n, pausa) => `for i in $(seq ${n}); do printf .; sleep ${pausa}; done; echo\n`;

  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'terminal' } }))`);
  await hasta(`window.__leer.length > 0`);
  await hasta(`(() => {
    const terminal = document.querySelector('#app-terminal');
    const referencia = document.createElement('section');
    referencia.className = 'app activa';
    terminal.parentNode.append(referencia);
    try {
      const real = terminal.getBoundingClientRect();
      const normal = referencia.getBoundingClientRect();
      return Math.abs(real.width - normal.width * 0.6) < 1
        && Math.abs(real.height - normal.height * 0.6) < 1;
    } finally {
      referencia.remove();
    }
  })()`);
  const [id1] = await ids();

  // 1) Visible y con el foco: sin agrupar serían ~400 lecturas; agrupadas, muchas menos.
  await orden(id1, chorro(400, 0.002));
  const visible = await lecturas(id1, 2500);
  console.log(`visible y en foco: ${visible} lecturas en 2,5 s`);
  if (visible > 200) throw new Error(`la salida no se agrupa: ${visible} lecturas`);

  // 2) Oculta: se abre otra pestaña y la primera queda escondida mientras sigue escribiendo.
  await evaluar(`document.querySelector('#app-terminal .tm-barra > .fm-btn[aria-label="Nueva terminal"]').click()`);
  await hasta(`new Set(window.__leer.map(x => x.id)).size >= 2`);
  await esperar(300);
  await orden(id1, chorro(150, 0.02));
  const oculta = await lecturas(id1, 2500);
  console.log(`oculta: ${oculta} lecturas en 2,5 s`);
  if (oculta > 15) throw new Error(`la terminal oculta se lee demasiado seguido: ${oculta} lecturas`);

  // Al volver a la pestaña, lo guardado se dibuja y la terminal sigue andando.
  await evaluar(`document.querySelector('#app-terminal .tm-tabs .ed-tab').click()`);
  await esperar(500);

  // 3) Visible pero con el foco en otra ventana.
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'calculadora' } }))`);
  await hasta(`document.querySelector('#app-calculadora')?.classList.contains('ventana-en-foco')`);
  await hasta(`!document.querySelector('#app-terminal').classList.contains('ventana-en-foco')`);
  await orden(id1, chorro(400, 0.002));
  const sinFoco = await lecturas(id1, 2500);
  console.log(`visible sin foco: ${sinFoco} lecturas en 2,5 s`);
  if (sinFoco > 35) throw new Error(`la terminal sin foco se lee demasiado seguido: ${sinFoco} lecturas`);

  // 4) Seis terminales abiertas: una sola lectura en curso, y otro pedido del escritorio no queda en cola detrás de ellas.
  for (let i = 0; i < 4; i++) {
    await evaluar(`document.querySelector('#app-terminal .tm-barra > .fm-btn[aria-label="Nueva terminal"]').click()`);
    await hasta(`new Set(window.__leer.map(x => x.id)).size >= ${3 + i}`);
  }
  await esperar(500);
  await evaluar(`window.__maxEnCurso = window.__enCurso`);
  await esperar(2000);
  const enCurso = await evaluar(`window.__maxEnCurso`);
  console.log(`seis terminales: ${enCurso} lecturas en curso a la vez`);
  if (enCurso > 1) throw new Error(`cada terminal espera por su lado: ${enCurso} lecturas en curso`);
  const demora = await evaluar(`(async () => { const t = performance.now(); await fetch('/api/sistema', { headers: { 'X-Solh-Token': sessionStorage.getItem('solh.token') } }); return performance.now() - t; })()`);
  console.log(`otro pedido con seis terminales: ${Math.round(demora)} ms`);
  if (demora > 2000) throw new Error(`el escritorio quedó en cola detrás de las terminales: ${Math.round(demora)} ms`);

  await evaluar(`document.querySelector('#app-calculadora .ventana-cerrar').click()`);
  await evaluar(`document.querySelector('#app-terminal .ventana-cerrar').click()`);
  await hasta(`!document.querySelector('#app-terminal')`);
  console.log('cierra; errores: ' + errores.length);
}
