// Abre y cierra cada aplicación integrada, prueba los pedidos de pedidos.js y que cerrar dispare la señal de la ventana.
export default async function ({ evaluar, captura, esperar, errores }) {
  const hasta = async (expr, ms = 6000) => {
    for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return true; await esperar(100); }
    throw new Error('no se cumplió: ' + expr);
  };
  await hasta(`!!document.querySelector('#dock')`);
  await captura('00-escritorio');
  const ids = ['archivos', 'calendario', 'terminal', 'reproductor', 'calculadora', 'procesos', 'tienda'];
  for (const id of ids) {
    const antes = errores.length;
    await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: '${id}' } }))`);
    await hasta(`!!document.querySelector('#app-${id} .ventana-contenido')?.childElementCount`);
    await esperar(600);
    await captura('app-' + id);
    await evaluar(`document.querySelector('#app-${id} .ventana-cerrar').click()`);
    await hasta(`!document.querySelector('#app-${id}')`);
    console.log(`${id}: abre y cierra${errores.length > antes ? ' (con errores)' : ''}`);
  }
  // Ajustes por solh:abrir con sección (lo que hacen el centro de control y las notificaciones)
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir', { detail: { id: 'ajustes', seccion: 'seguridad' } }))`);
  await hasta(`!!document.querySelector('#app-ajustes .ventana-contenido')?.childElementCount`);
  await esperar(600);
  await hasta(`(() => {
    const ajustes = document.querySelector('#app-ajustes');
    const referencia = document.createElement('section');
    referencia.className = 'app activa';
    ajustes.parentNode.append(referencia);
    try {
      const real = ajustes.getBoundingClientRect();
      const normal = referencia.getBoundingClientRect();
      return Math.abs(real.width - normal.width * 0.6) < 1
        && Math.abs(real.height - normal.height * 0.6) < 1;
    } finally {
      referencia.remove();
    }
  })()`);
  await captura('ajustes-seguridad');
  await evaluar(`document.querySelector('#app-ajustes .ventana-cerrar').click()`);
  await hasta(`!document.querySelector('#app-ajustes')`);
  console.log('ajustes: abre en su sección y cierra');
  // Equipos enlazados: sin equipo enlazado se ofrecen los dos caminos (generar un código y usar el de otra PC), y lo que falta se valida antes de pedir nada.
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir', { detail: { id: 'ajustes', seccion: 'equipos' } }))`);
  await hasta(`[...document.querySelectorAll('#app-ajustes .aj-enlace-tarjeta h3')].map(n => n.textContent).join('|') === 'Generar un código|Usar el código de otra PC'`);
  await evaluar(`[...document.querySelectorAll('#app-ajustes .aj-boton')].find(b => b.textContent === 'Unir').click()`);
  await hasta(`document.querySelector('#app-ajustes .aj-msg')?.textContent === 'Escanea y elige el equipo al que te quieres unir.'`);
  // Escanear (con solhd simulado) encuentra un equipo; sin el código de 5 cifras no se une.
  await evaluar(`[...document.querySelectorAll('#app-ajustes .aj-boton')].find(b => b.textContent === 'Escanear').click()`);
  await hasta(`document.querySelector('#aj-enlace-equipo')?.value === '192.168.1.60'`);
  await evaluar(`[...document.querySelectorAll('#app-ajustes .aj-boton')].find(b => b.textContent === 'Unir').click()`);
  await hasta(`document.querySelector('#app-ajustes .aj-msg')?.textContent === 'Escribe el código de 5 cifras que muestra el otro equipo.'`);
  await hasta(`(() => {
    const botones = [...document.querySelectorAll('#app-ajustes .aj-item')];
    return botones.find(b => b.textContent.trim() === 'Equipos enlazados')?.querySelector('use')?.getAttribute('href') === '#i-equipos'
      && !!document.querySelector('symbol#i-equipos')
      && botones.find(b => b.textContent.trim() === 'Red')?.querySelector('use')?.getAttribute('href') === '#i-red';
  })()`);
  await captura('ajustes-equipos');
  await evaluar(`document.querySelector('#app-ajustes .ventana-cerrar').click()`);
  await hasta(`!document.querySelector('#app-ajustes')`);
  console.log('ajustes: equipos enlazados ofrece generar un código y escanear para usar el de otra PC');
  // Diagnóstico ya no es una aplicación del menú: se abre como sección de Ajustes.
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir', { detail: { id: 'ajustes', seccion: 'diagnostico' } }))`);
  await hasta(`!!document.querySelector('#app-ajustes .dg')`);
  await captura('ajustes-diagnostico');
  await evaluar(`document.querySelector('#app-ajustes .ventana-cerrar').click()`);
  await hasta(`!document.querySelector('#app-ajustes')`);
  console.log('ajustes: diagnóstico se abre como sección y cierra');
  // Visor de PDF: una ventana del shell (no una nativa de labwc) con el PDF de solhd en un iframe y el nombre del archivo en la barra.
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:ver-pdf', { detail: { ruta: ${JSON.stringify(process.env.CASA + '/prueba/doc.pdf')} } }))`);
  await hasta(`document.querySelector('#app-pdf iframe.visor-pdf-marco')?.contentDocument?.contentType === 'application/pdf'`);
  const tituloPdf = await evaluar(`document.querySelector('#app-pdf .ventana-titulo').textContent`);
  if (tituloPdf !== 'doc.pdf') throw new Error('título del Visor de PDF: ' + tituloPdf);
  await esperar(1500);
  await captura('visor-pdf');
  await evaluar(`document.querySelector('#app-pdf .ventana-cerrar').click()`);
  await hasta(`!document.querySelector('#app-pdf')`);
  console.log('ver-pdf: abre el PDF en una ventana del shell y cierra');
  // pedidos con método: abrir terminal de un contenedor y ubicar en Archivos
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:ubicar-archivos', { detail: '/tmp' }))`);
  await hasta(`!!document.querySelector('#app-archivos .fm-lista')`);
  await esperar(800);
  const ruta = await evaluar(`document.querySelector('#app-archivos .fm-ruta')?.value || [...document.querySelectorAll('#app-archivos .fm-migas *')].map(x => x.textContent).join('/')`);
  console.log('ubicar-archivos → ' + ruta);
  await captura('archivos-ubicar');
  await evaluar(`document.querySelector('#app-archivos .ventana-cerrar').click()`);
  // complemento sin instalar → Tienda
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-oficina', { detail: { ruta: '/x.xlsx' } }))`);
  await esperar(1500);
  console.log('abrir-oficina sin Hojas → ventana abierta: ' + await evaluar(`[...document.querySelectorAll('section.app')].map(s => s.id).join(',')`));
  const tecla = (key, extra = '') => evaluar(`document.dispatchEvent(new KeyboardEvent('keydown', { key: ${JSON.stringify(key)}, bubbles: true, cancelable: true${extra} }))`);
  // F4 es de las aplicaciones (p. ej. «editar» en mc): no abre la calculadora, ni con Alt.
  await tecla('F4');
  await tecla('F4', ', altKey: true');
  await esperar(300);
  if (await evaluar(`!!document.querySelector('#app-calculadora')`)) throw new Error('F4 abrió la calculadora');
  console.log('F4: no abre la calculadora');
  // La tecla de calculadora (XF86Calculator) llega a la página como LaunchApplication2 / LaunchApp2.
  await evaluar(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'LaunchApplication2', code: 'LaunchApp2', bubbles: true, cancelable: true }))`);
  await hasta(`!!document.querySelector('#app-calculadora')`);
  console.log('tecla de calculadora: abre la calculadora');
  await evaluar(`document.querySelector('#app-calculadora .ventana-cerrar').click()`);
  await hasta(`!document.querySelector('#app-calculadora')`);
}
