// El Navegador es una ventana del shell (pestañas, barra y descargas propias); las páginas las pone el visor encima del hueco. El mosaico ya no lanza nada por la API.
export default async function ({ evaluar, esperar }) {
  const hasta = async (expr, ms = 8000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  await hasta(`!!document.querySelector('#dock [data-id="navegador"]')`);
  await evaluar(`(() => {
    window.aperturasNavegador = [];
    const fetchReal = window.fetch.bind(window);
    window.fetch = (entrada, opciones) => {
      const url = new URL(entrada instanceof Request ? entrada.url : entrada, location.href);
      if (url.pathname === '/api/navegador/abrir') window.aperturasNavegador.push(url.href);
      return fetchReal(entrada, opciones);
    };
    document.querySelector('#dock [data-id="navegador"]').click();
  })()`);
  await hasta(`!!document.querySelector('#app-navegador .nv .nv-barra .nv-direccion')`);
  if (!(await evaluar(`!!document.querySelector('#app-navegador .nv-tabs[role="tablist"]') && !!document.querySelector('#app-navegador .nv-hueco')`))) {
    throw new Error('La ventana del navegador no tiene pestañas o hueco para la página');
  }
  // The device picker of the Editor's Vista web is also in the browser bar, with the same catalog (dispositivos/simulador.js).
  // Sin dispositivo, los controles siguen en la barra superior; con marco pasan a su lateral.
  await hasta(`(() => {
    const s = document.querySelector('#app-navegador .nv-barra .disp-control .disp-selector');
    return document.getElementById(s?.getAttribute('aria-controls') ?? '')?.querySelectorAll('[role="option"]').length === 176;
  })()`);
  if (!(await evaluar(`(() => {
    const b = [...document.querySelectorAll('#app-navegador .nv-barra .disp-boton')].map(x => x.getAttribute('aria-label'));
    return b.includes('Rotar el dispositivo') && b.includes('Sacar una foto') && b.includes('Grabar vídeo');
  })()`))) throw new Error('la barra del navegador debe tener los botones de rotar, foto y vídeo del simulador');
  await evaluar(`(() => {
    const selector = document.querySelector('#app-navegador .disp-selector');
    selector.click();
    const lista = document.getElementById(selector.getAttribute('aria-controls'));
    [...lista.querySelectorAll('[role="option"]')].find(o => o.dataset.id)?.click();
  })()`);
  await hasta(`(() => {
    const escena = document.querySelector('#app-navegador .nv-escena');
    const lateral = escena.querySelector('.nv-dispositivo-acciones');
    const marco = escena.querySelector('.disp-marco .phone-shell');
    return !lateral.hidden && lateral.querySelectorAll('.disp-boton').length === 3 &&
      !document.querySelector('#app-navegador .nv-barra .disp-boton') &&
      lateral.getBoundingClientRect().left >= marco.getBoundingClientRect().right;
  })()`);
  await evaluar(`(() => {
    const selector = document.querySelector('#app-navegador .disp-selector');
    selector.click();
    document.getElementById(selector.getAttribute('aria-controls')).querySelector('[data-id=""]').click();
  })()`);
  await hasta(`document.querySelector('#app-navegador .nv-dispositivo-acciones').hidden &&
    document.querySelectorAll('#app-navegador .nv-barra .disp-boton').length === 3`);
  const areaAntes = await evaluar(`JSON.stringify(document.querySelector('#app-navegador .nv-area').getBoundingClientRect().toJSON())`);
  const opcion = '#app-navegador .nv-sugerencias [role="option"]';
  await evaluar(`(() => {
    const campo = document.querySelector('#app-navegador .nv-direccion');
    campo.focus();
    campo.value = 'algo';
    campo.dispatchEvent(new Event('input'));
    window.dispatchEvent(new CustomEvent('solh:navegador', { detail: {
      tipo: 'historial', entradas: ['https://duckduckgo.com/?kl=ar-es&q=algo', 'https://ejemplo.com/'],
    } }));
    campo.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
  })()`);
  if (!(await evaluar(`(() => {
    const filas = document.querySelectorAll('${opcion}');
    const campo = document.querySelector('#app-navegador .nv-direccion');
    const lista = document.querySelector('#app-navegador .nv-sugerencias');
    const area = document.querySelector('#app-navegador .nv-area');
    return filas.length === 1 && filas[0].id === campo.getAttribute('aria-activedescendant') &&
      !lista.hidden && lista.getBoundingClientRect().top >= campo.getBoundingClientRect().bottom &&
      lista.getBoundingClientRect().bottom > area.getBoundingClientRect().top;
  })()`))) throw new Error('El historial debe filtrar, admitir selección y quedar encima del área de la página');
  if ((await evaluar(`JSON.stringify(document.querySelector('#app-navegador .nv-area').getBoundingClientRect().toJSON())`)) !== areaAntes) {
    throw new Error('Las sugerencias no deben mover ni redimensionar el área de la página');
  }
  if (!(await evaluar(`(() => {
    const fila = document.querySelector('${opcion}');
    const url = fila.querySelector('.nv-sugerencia-url');
    return fila.querySelector('.nv-sugerencia-dominio')?.textContent === 'duckduckgo.com' &&
      // la ruta lleva la consulta y el fragmento (navegador.js): sirve para distinguir dos búsquedas del mismo sitio
      url?.textContent === '/?kl=ar-es&q=algo' && fila.getAttribute('aria-label') === 'duckduckgo.com/?kl=ar-es&q=algo' &&
      getComputedStyle(url).textOverflow === 'ellipsis' &&
      fila.getAttribute('aria-selected') === 'true';
  })()`))) throw new Error('La sugerencia debe distinguir el dominio de la URL y resaltar la selección');
  await evaluar(`document.querySelector('#app-navegador .nv-direccion').dispatchEvent(
    new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
  if (!(await evaluar(`document.querySelector('#app-navegador .nv-sugerencias').hidden &&
    document.activeElement.matches('.nv-direccion')`))) throw new Error('Escape debe cerrar el historial y conservar el foco');
  // Un enlace de otra aplicación usa la misma ventana (no abre otra).
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-url', { detail: { url: 'https://ejemplo.com/' } }))`);
  await esperar(300);
  if ((await evaluar(`document.querySelectorAll('#app-navegador').length`)) !== 1) throw new Error('Se abrió más de una ventana del navegador');
  const pedidos = await evaluar('window.aperturasNavegador');
  if (pedidos.length) throw new Error('El shell pidió la ventana nativa vieja: ' + JSON.stringify(pedidos));
  await evaluar(`document.querySelector('#app-navegador .ventana-cerrar').click()`);
  await hasta(`!document.querySelector('#app-navegador')`);
}
