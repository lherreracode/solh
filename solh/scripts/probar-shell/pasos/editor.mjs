export default async function ({ evaluar, captura, esperar, errores }) {
  const hasta = async (expr, ms = 8000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  const R = `document.querySelector('#app-editor')`;
  await hasta(`!!document.querySelector('#dock')`);
  const antes = errores.length;
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'editor' } }))`);
  await hasta(`!!${R}?.querySelector('.ed')`);
  await esperar(1500);
  console.log('inicio visible: ' + await evaluar(`!${R}.querySelector('.ed-inicio').hidden`) + ' — ' + await evaluar(`(${R}.querySelector('.ed-ini h1, .ed-inicio')?.textContent ?? '').slice(0, 60)`));
  await captura('editor-inicio');
  await evaluar(`${R}.querySelector('.ed').dispatchEvent(new KeyboardEvent('keydown', { key: 'P', ctrlKey: true, shiftKey: true, bubbles: true }))`);
  await hasta(`!!document.querySelector('.ed-modal[role=dialog]')`);
  console.log('paleta: ' + await evaluar(`document.querySelectorAll('.ed-modal[role=dialog] [role=option], .ed-modal[role=dialog] li, .ed-modal[role=dialog] button').length`) + ' elementos');
  await captura('editor-paleta');
  await evaluar(`document.querySelector('.ed-modal[role=dialog]').parentElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
  const lat = `${R}.querySelector('.ed-lateral').hidden`;
  const a = await evaluar(lat);
  await evaluar(`${R}.querySelector('.ed').dispatchEvent(new KeyboardEvent('keydown', { key: 'b', ctrlKey: true, bubbles: true }))`);
  console.log('Ctrl+B cambia el lateral: ' + (a !== await evaluar(lat)));
  // El pedido que el Editor declara en su manifiesto («atiende»): Archivos le pide abrir un archivo y aparece su pestaña.
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-editor', { detail: { ruta: ${JSON.stringify(process.env.CASA + '/prueba/a.txt')}, proyecto: false } }))`);
  await hasta(`[...${R}.querySelectorAll('.ed-tab')].some(t => t.textContent.includes('a.txt'))`);
  console.log('solh:abrir-editor (del manifiesto) abre a.txt');
  // Cambio externo con cambios sin guardar (editor/externos.js) → «Comparar y combinar» (editor/combinar.js).
  await evaluar(`${R}.querySelector('.cm-content').focus()`);
  await evaluar(`document.execCommand('insertText', false, 'mío ')`);
  await hasta(`!!${R}.querySelector('.ed-tab.activa .ed-punto')`);
  const fs = await import('node:fs');
  await esperar(1100); // la versión del archivo es su fecha de modificación
  fs.writeFileSync(process.env.CASA + '/prueba/a.txt', 'cambiado por otro programa\n');
  await evaluar(`window.dispatchEvent(new Event('focus'))`);
  await hasta(`!${R}.querySelector('.ed-aviso').hidden && ${R}.querySelector('.ed-aviso').textContent.includes('cambió en el disco')`);
  console.log('externos: ' + await evaluar(`${R}.querySelector('.ed-aviso span').textContent`));
  await evaluar(`[...${R}.querySelectorAll('.ed-aviso button')].find(b => b.textContent === 'Comparar y combinar').click()`);
  await hasta(`${R}.querySelector('.ed-aviso').textContent.startsWith('Combinando')`);
  console.log('combinar: ' + await evaluar(`${R}.querySelector('.ed-aviso span').textContent.slice(0, 70)`));
  await evaluar(`[...${R}.querySelectorAll('.ed-aviso button')].find(b => b.textContent === 'Salir sin guardar').click()`);
  await hasta(`${R}.querySelector('.ed-aviso').hidden`);
  // Barra de estado (editor/estado.js) con el archivo abierto.
  await hasta(`${R}.querySelector('.ed-estado')?.textContent.match(/Ln \\d+, Col \\d+/)`);
  console.log('barra de estado: ' + await evaluar(`${R}.querySelector('.ed-estado').textContent.slice(0, 40)`));
  // Botón «Ejecutar» (solo el icono de play): oculto en un texto, visible en un script; al tocarlo abre el panel de la terminal.
  const ejecutar = `${R}.querySelector('.ed-ejecutar')`;
  if (!(await evaluar(`${ejecutar}.hidden`))) throw new Error('el botón Ejecutar no debe verse en a.txt');
  fs.writeFileSync(process.env.CASA + '/prueba/up.sh', '#!/usr/bin/env bash\necho hola\n');
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-editor', { detail: { ruta: ${JSON.stringify(process.env.CASA + '/prueba/up.sh')}, proyecto: false } }))`);
  await hasta(`!${ejecutar}.hidden`);
  if (await evaluar(`${ejecutar}.textContent.trim() !== '' || (${ejecutar}.getAttribute('title') ?? ${ejecutar}.dataset.tooltip) !== 'Ejecutar' || !${ejecutar}.querySelector('use[href="#i-play"]')`)) throw new Error('el botón Ejecutar debe ser solo el icono de play, con «Ejecutar» de ayuda');
  await evaluar(`${ejecutar}.click()`);
  await hasta(`!${R}.querySelector('.ed-panel-term').hidden && [...${R}.querySelectorAll('.ed-panel-term .ed-tab, .ed-panel-term .tm-tabs *')].some(t => t.textContent.includes('up.sh'))`);
  console.log('ejecutar: play en up.sh abre la terminal «▶ up.sh»');
  // Barra de actividad (editor/actividad.js): el botón del explorador alterna el lateral y se marca.
  const explorador = `${R}.querySelector('.ed-barra-btn')`;
  const antesLat = await evaluar(`${R}.querySelector('.ed-lateral').hidden`);
  await evaluar(`${explorador}.click()`);
  await hasta(`${R}.querySelector('.ed-lateral').hidden !== ${antesLat}`);
  await evaluar(`${explorador}.click()`);
  console.log('barra de actividad: el explorador alterna el lateral');
  const dispositivos = `${R}.querySelector('.ed-web-dispositivos')`;
  const escritorio = `${dispositivos}.querySelector('[data-modo="escritorio"]')`;
  const hueco = `${R}.querySelector('.ed-web-hueco')`;
  const area = `${R}.querySelector('.ed-web-area')`;
  await hasta(`${dispositivos}.hidden`);
  // Vista web (editor/vista_web.js): «+» abre su pestaña con la barra de dirección.
  await evaluar(`${R}.querySelector('.ed-tab-mas').click()`);
  await hasta(`!!document.querySelector('.ed-menu [role=menuitem]')`);
  await evaluar(`[...document.querySelectorAll('.ed-menu [role=menuitem]')].find(b => b.textContent.startsWith('Cargar una URL')).click()`);
  await hasta(`!!${R}.querySelector('.ed-tab-editando .ed-web-url')`);
  await hasta(`!${dispositivos}.hidden && ${escritorio}.getAttribute('aria-pressed') === 'true'`);
  // El modo «Celular» ya no tiene botón propio: lo cubre el selector de dispositivos.
  if (await evaluar(`!!${dispositivos}.querySelector('[data-modo="celular"]')`)) throw new Error('el botón de modo Celular debía haberse quitado');
  // Una dirección sin esquema se completa con https y la pestaña toma el nombre del sitio. Fuera del visor de SOLH se avisa.
  await evaluar(`(() => { const c = ${R}.querySelector('.ed-web-url'); c.value = 'ejemplo.com'; c.form.requestSubmit(); })()`);
  await hasta(`[...${R}.querySelectorAll('.ed-tab')].some(t => t.textContent.includes('ejemplo.com'))`);
  await hasta(`${escritorio}.getAttribute('aria-pressed') === 'true' && !${dispositivos}.hidden`);
  const selector = `${dispositivos}.querySelector('.disp-selector')`;
  const marco = `${R}.querySelector('.disp-marco')`;
  // The picker is a button with a list in <body> (a popover): one option per device with a small drawing of its frame, plus «Ninguno».
  const lista = `document.getElementById(${selector}.getAttribute('aria-controls'))`;
  const rotar = `${dispositivos}.querySelector('[aria-label="Rotar el dispositivo"]')`;
  await hasta(`${lista}?.querySelectorAll('[role="option"]').length === 176 && ${lista}.querySelectorAll('.device-mini .device-preview').length === 175`);
  if (!(await evaluar(`${rotar}.hidden && !!${dispositivos}.querySelector('[aria-label="Sacar una foto"]') && !!${dispositivos}.querySelector('[aria-label="Grabar vídeo"]')`))) {
    throw new Error('sin dispositivo, Rotar debe estar oculto y Foto y Vídeo deben estar en la barra');
  }
  await evaluar(`${lista}.querySelector('[data-id="iphone-5"]').click()`);
  await hasta(`!${marco}.hidden && !!${marco}.querySelector('.apple-model-iphone-5 .home-button')
    && ${hueco}.closest('.phone-screen').offsetWidth === 320 && ${selector}.textContent === 'iPhone 5'`);
  // Rotar gira el teléfono (la pantalla pasa a 568 de ancho) y un segundo clic lo devuelve.
  await evaluar(`${rotar}.click()`);
  await hasta(`!${rotar}.hidden && ${rotar}.getAttribute('aria-pressed') === 'true' && ${hueco}.closest('.phone-screen').offsetWidth === 568`);
  await evaluar(`${rotar}.click()`);
  await hasta(`${rotar}.getAttribute('aria-pressed') === 'false' && ${hueco}.closest('.phone-screen').offsetWidth === 320`);
  await evaluar(`${escritorio}.click()`);
  await hasta(`${escritorio}.getAttribute('aria-pressed') === 'true'
    && Math.abs(${hueco}.getBoundingClientRect().width - ${area}.getBoundingClientRect().width) < 1`);
  if (!(await evaluar(`${R}.querySelector('.ed-tab.activa').textContent.includes('ejemplo.com')`))) throw new Error('cambiar de dispositivo perdió la pestaña web activa');
  // YouTube en la barra de actividad (editor/actividad.js): abre su propia solapa de Vista web (o trae al frente la que ya está en YouTube) y muestra los controles del Reproductor
  // (atrás, descargar vídeo, descargar MP3; se cierra con la X de la solapa); las descargas solo valen en una página de vídeo, cuya dirección avisa el visor (`solh:webapp-uri`).
  const youtube = `${R}.querySelector('.ed-barra-btn:is([title^="YouTube"], [data-tooltip^="YouTube"])')`;
  const controles = `${R}.querySelector('.ed-web-youtube')`;
  const bajar = `[...${controles}.querySelectorAll('.ed-web-bajar[aria-label^="Descargar"]')]`;
  // El visor avisa la dirección de la solapa por su instancia (la ruta de la solapa es `vista-web-<instancia>`).
  const direccionDelVisor = async url => {
    const instancia = await evaluar(`${R}.querySelector('.ed-tab.activa').dataset.ruta.replace('vista-web-', '')`);
    return evaluar(`window.dispatchEvent(new CustomEvent('solh:webapp-uri', { detail: { app: 'editor-web', instancia: ${JSON.stringify(instancia)}, url: ${JSON.stringify(url)} } }))`);
  };
  if (!(await evaluar(`${controles}.hidden`))) throw new Error('los controles de YouTube se ven en una página que no es de YouTube');
  await evaluar(`${youtube}.click()`);
  await hasta(`${R}.querySelector('.ed-tab.activa')?.textContent.includes('www.youtube.com') && ${youtube}.getAttribute('aria-pressed') === 'true' && !${controles}.hidden`);
  if (!(await evaluar(`[...${R}.querySelectorAll('.ed-tab')].some(t => t.textContent.includes('ejemplo.com'))`))) throw new Error('el botón de YouTube reemplazó la solapa de Vista web en vez de abrir la suya');
  const nombres = await evaluar(`[...${controles}.querySelectorAll('button')].map(b => b.getAttribute('aria-label')).join('|')`);
  if (nombres !== 'Volver a la página anterior|Descargar vídeo|Descargar MP3') throw new Error('controles de YouTube: ' + nombres);
  await direccionDelVisor('https://www.youtube.com/');
  await hasta(`${bajar}.length === 2 && ${bajar}.every(b => b.disabled)`);
  await direccionDelVisor('https://www.youtube.com/watch?v=abcdefghijk');
  await hasta(`${bajar}.every(b => !b.disabled)`);
  await direccionDelVisor('https://www.youtube.com/results?search_query=musica');
  await hasta(`${bajar}.every(b => b.disabled)`);
  const solapas = await evaluar(`${R}.querySelectorAll('.ed-tab').length`);
  await evaluar(`${youtube}.click()`);
  await esperar(300);
  if ((await evaluar(`${R}.querySelectorAll('.ed-tab').length`)) !== solapas) throw new Error('un segundo clic en YouTube abrió otra solapa');
  await evaluar(`${R}.querySelector('.ed-tab.activa .ed-tab-x').click()`);
  await hasta(`![...${R}.querySelectorAll('.ed-tab')].some(t => t.textContent.includes('youtube')) && ${controles}.hidden`);
  // Teams, debajo de YouTube en la barra: abre su propia solapa de Vista web en Teams y no muestra los controles de YouTube.
  const teams = `${R}.querySelector('.ed-barra-btn:is([title^="Microsoft Teams"], [data-tooltip^="Microsoft Teams"])')`;
  await evaluar(`${teams}.click()`);
  await hasta(`${R}.querySelector('.ed-tab.activa')?.textContent.includes('teams.microsoft.com') && ${teams}.getAttribute('aria-pressed') === 'true' && ${controles}.hidden`);
  await evaluar(`${R}.querySelector('.ed-tab.activa .ed-tab-x').click()`);
  await hasta(`![...${R}.querySelectorAll('.ed-tab')].some(t => t.textContent.includes('teams'))`);
  // Outlook, debajo de Teams: abre su propia solapa de Vista web en Outlook.
  const outlook = `${R}.querySelector('.ed-barra-btn:is([title^="Microsoft Outlook"], [data-tooltip^="Microsoft Outlook"])')`;
  await evaluar(`${outlook}.click()`);
  await hasta(`${R}.querySelector('.ed-tab.activa')?.textContent.includes('outlook.office.com') && ${outlook}.getAttribute('aria-pressed') === 'true' && ${controles}.hidden`);
  await evaluar(`${R}.querySelector('.ed-tab.activa .ed-tab-x').click()`);
  await hasta(`![...${R}.querySelectorAll('.ed-tab')].some(t => t.textContent.includes('outlook'))`);
  // WhatsApp, debajo de Outlook: igual, abre su propia solapa de Vista web en WhatsApp Web.
  const whatsapp = `${R}.querySelector('.ed-barra-btn:is([title^="WhatsApp"], [data-tooltip^="WhatsApp"])')`;
  await evaluar(`${whatsapp}.click()`);
  await hasta(`${R}.querySelector('.ed-tab.activa')?.textContent.includes('web.whatsapp.com') && ${whatsapp}.getAttribute('aria-pressed') === 'true' && ${controles}.hidden`);
  await evaluar(`${R}.querySelector('.ed-tab.activa .ed-tab-x').click()`);
  await hasta(`![...${R}.querySelectorAll('.ed-tab')].some(t => t.textContent.includes('whatsapp'))`);
  // Cada sitio tiene su propia solapa: con las tres abiertas, un nuevo clic solo trae al frente la de ese sitio.
  const base = await evaluar(`${R}.querySelectorAll('.ed-tab').length`);
  for (const boton of [youtube, teams, whatsapp]) await evaluar(`${boton}.click()`);
  await hasta(`${R}.querySelectorAll('.ed-tab').length === ${base + 3}`);
  await evaluar(`${youtube}.click()`);
  await hasta(`${R}.querySelector('.ed-tab.activa')?.textContent.includes('www.youtube.com')`);
  if ((await evaluar(`${R}.querySelectorAll('.ed-tab').length`)) !== base + 3) throw new Error('un clic en YouTube con su solapa abierta abrió otra');
  for (const sitio of ['youtube', 'teams', 'whatsapp']) await evaluar(`[...${R}.querySelectorAll('.ed-tab')].find(t => t.textContent.includes('${sitio}')).querySelector('.ed-tab-x').click()`);
  await hasta(`${R}.querySelectorAll('.ed-tab').length === ${base}`);
  console.log('vista web: el botón de YouTube abre su solapa, muestra los controles y se cierra con la X de la solapa');
  console.log('vista web: ' + await evaluar(`${R}.querySelector('.ed-web-mensaje').textContent`));
  await evaluar(`${R}.querySelector('.ventana-cerrar').click()`);
  await hasta(`!${R}`);
  console.log('cierra; errores nuevos: ' + (errores.length - antes) + (errores.length > antes ? ' → ' + errores.slice(antes).join(' / ') : ''));
}
