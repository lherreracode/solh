// Ejercita el gestor de archivos sobre la casa aislada del arnés: menú contextual, propiedades, buscar, tamaños, crear carpeta y visor.
export default async function ({ evaluar, captura, esperar, errores }) {
  const hasta = async (expr, ms = 6000) => {
    for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return true; await esperar(100); }
    throw new Error('no se cumplió: ' + expr);
  };
  const casa = process.env.CASA;
  const A = `document.querySelector('#app-archivos')`;
  const paso = async (nombre, fn) => { const antes = errores.length; await fn(); console.log(nombre + (errores.length > antes ? ' — CON ERRORES' : ' — ok')); };
  await hasta(`!!document.querySelector('#dock')`);
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:ubicar-archivos', { detail: ${JSON.stringify(casa + '/prueba')} }))`);
  await hasta(`${A}?.querySelectorAll('.fm-lista [role=option]').length >= 3`);
  await esperar(500);
  const fila = n => `[...${A}.querySelectorAll('.fm-lista [role=option]')].find(x => x.textContent.includes('${n}'))`;
  const menuAbierto = `!!${A}.querySelector('.fm-menu:not([hidden])')`;
  const escape = () => evaluar(`document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
  const dialogo = `document.querySelector('.ed-modal[role=dialog]')`;
  const cerrarDialogo = () => evaluar(`${dialogo}.parentElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);

  await paso('Cerrar solo el panel elegido en vista de iconos', async () => {
    const paneles = `[... ${A}.querySelectorAll('.fm-panel:not([hidden])')]`;
    const cierres = `${paneles}.flatMap(p => [...p.querySelectorAll('.fm-cerrar-panel')].filter(b => b.getClientRects().length))`;
    await hasta(`${cierres}.length === 0`);
    await evaluar(`${A}.querySelector('[aria-label="Vista de iconos"]').click()`);
    await evaluar(`${A}.querySelector('[data-paneles="4"]').click()`);
    await hasta(`${cierres}.length === 4`);
    await evaluar(`window.panelesAntes = ${paneles}; ${cierres}[1].click()`);
    await hasta(`${paneles}.length === 3 && ${paneles}.every((p, i) => p === window.panelesAntes[[0, 2, 3][i]])`);
    await evaluar(`${cierres}[0].click()`);
    await hasta(`${cierres}.length === 2`);
    await evaluar(`${cierres}[0].click()`);
    await hasta(`${paneles}.length === 1 && ${paneles}[0] === window.panelesAntes[3] && ${cierres}.length === 0`);
    await evaluar(`delete window.panelesAntes; ${A}.querySelector('[aria-label="Vista de detalles"]').click()`);
  });

  await paso('menú contextual de un archivo', async () => {
    await evaluar(`(() => { const f = ${fila('a.txt')}; const r = f.getBoundingClientRect(); f.dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: r.x + 20, clientY: r.y + 5 })); f.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.x + 20, clientY: r.y + 5 })); })()`);
    await hasta(menuAbierto);
    const items = await evaluar(`[...${A}.querySelectorAll('.fm-menu:not([hidden]) [role=menuitem]')].map(b => b.textContent.trim() + (b.disabled ? ' (off)' : '')).join(' | ')`);
    console.log('   ' + items);
    await captura('menu');
  });
  await paso('Propiedades… (archivos-visores)', async () => {
    await evaluar(`[...${A}.querySelectorAll('.fm-menu:not([hidden]) [role=menuitem]')].find(b => b.textContent.includes('Propiedades')).click()`);
    await hasta(`!!${dialogo}`);
    console.log('   ' + (await evaluar(`${dialogo}.textContent.replace(/\\s+/g, ' ').slice(0, 140)`)));
    await captura('propiedades');
    await cerrarDialogo();
  });
  await paso('Buscar archivos (archivos-herramientas)', async () => {
    await evaluar(`${A}.querySelector('.fm-lista').dispatchEvent(new KeyboardEvent('keydown', { key: 'f', ctrlKey: true, bubbles: true }))`);
    await hasta(`!!${dialogo}`);
    await captura('buscar');
    await cerrarDialogo();
  });
  await paso('Explorar tamaños (archivos-herramientas)', async () => {
    await evaluar(`(() => { const l = ${A}.querySelector('.fm-lista'); l.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 600, clientY: 600 })); })()`);
    await hasta(menuAbierto);
    const hay = await evaluar(`!![...${A}.querySelectorAll('.fm-menu:not([hidden]) [role=menuitem]')].find(b => /tamaño|espacio/i.test(b.textContent))`);
    if (hay) {
      await evaluar(`[...${A}.querySelectorAll('.fm-menu:not([hidden]) [role=menuitem]')].find(b => /tamaño|espacio/i.test(b.textContent)).click()`);
      const tamanos = `document.querySelector('.ed-modal[aria-label="Tamaño del contenido"]')`;
      await hasta(`!!${tamanos}`, 8000);
      const acciones = `[...${tamanos}.querySelectorAll('.ed-modal-botones button')]`;
      await hasta(`${acciones}.length === 6 && ${acciones}.every(b =>
        b.textContent.trim() === '' && b.querySelector('svg use') && (b.title || b.dataset.tooltip) === b.getAttribute('aria-label') && (b.title || b.dataset.tooltip))`);
      await captura('tamanos');
      await evaluar(`${tamanos}.querySelector('[aria-label="Cerrar"]').click()`);
      await hasta(`!${tamanos}`);
    } else { console.log('   (el menú no ofrece explorar tamaños aquí)'); await escape(); }
  });
  await paso('Nueva carpeta (archivos-operaciones)', async () => {
    await evaluar(`${A}.querySelector('.fm-lista').dispatchEvent(new KeyboardEvent('keydown', { key: 'N', shiftKey: true, ctrlKey: true, bubbles: true }))`);
    await hasta(`!!${dialogo}?.querySelector('input')`);
    await evaluar(`(() => { const i = ${dialogo}.querySelector('input'); i.value = 'carpeta-del-arnes'; i.dispatchEvent(new Event('input', { bubbles: true })); i.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); })()`);
    await hasta(`!!${fila('carpeta-del-arnes')}`, 6000);
  });
  await paso('Visor de imágenes (archivos-visor)', async () => {
    await evaluar(`(() => { const f = ${fila('foto.png')}; f.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); })()`);
    await hasta(`!!document.querySelector('#app-imagen.activa')`);
    await esperar(500);
    // Un clic en la ventana de Archivos la trae al frente (pointerdown) y le da el foco; el headless no siempre emite `focusin` con solo llamar a `.focus()`.
    await evaluar(`(() => { const l = ${A}.querySelector('.fm-lista'); l.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })); l.focus(); })()`);
    try {
      await hasta(`${A}.classList.contains('ventana-en-foco') && !!document.querySelector('#app-imagen.activa') && !document.querySelector('dialog:modal')`);
    } catch (e) {
      // Diagnóstico: cuál de las tres condiciones falla y dónde está el foco.
      console.log('   diagnóstico: ' + await evaluar(`JSON.stringify({
        archivosEnFoco: ${A}.classList.contains('ventana-en-foco'),
        imagenActiva: !!document.querySelector('#app-imagen.activa'),
        dialogoModal: !!document.querySelector('dialog:modal'),
        enFoco: [...document.querySelectorAll('.ventana-en-foco')].map(n => n.id),
        activas: [...document.querySelectorAll('.app.activa')].map(n => n.id),
        documentoConFoco: document.hasFocus(),
        foco: document.activeElement?.className || document.activeElement?.tagName,
        focoDentroDeArchivos: ${A}.contains(document.activeElement),
      })`));
      throw e;
    }
    await evaluar(`window.dispatchEvent(new CustomEvent('solh:alt-tab'))`);
    await evaluar(`[...document.querySelectorAll('.alternador-ventana')].find(b => (b.title || b.dataset.tooltip) === 'Visor de imágenes').click()`);
    await hasta(`!!document.querySelector('#app-imagen.ventana-en-foco')`);
    await captura('visor');
    // Se mueve arrastrando la barra del título; desde un botón de la barra no, y maximizado (botón o doble clic en la barra) ocupa todo; al restaurar vuelve a donde estaba.
    const arrastrar = (selector, dx, dy) => evaluar(`(async () => {
      const v = document.querySelector('#app-imagen.activa'), d = v.querySelector(${JSON.stringify(selector)}), b = v.querySelector('header');
      const r = d.getBoundingClientRect(), x = r.x + 5, y = r.y + 5, ev = (t, cx, cy) => new PointerEvent(t, { bubbles: true, button: 0, pointerId: 1, clientX: cx, clientY: cy });
      const antes = v.getBoundingClientRect();
      d.dispatchEvent(ev('pointerdown', x, y)); b.dispatchEvent(ev('pointermove', x + ${dx}, y + ${dy}));
      await new Promise(f => requestAnimationFrame(() => requestAnimationFrame(f)));
      b.dispatchEvent(ev('pointerup', x + ${dx}, y + ${dy}));
      const despues = v.getBoundingClientRect();
      return [Math.round(despues.x - antes.x), Math.round(despues.y - antes.y)].join(',');
    })()`);
    const movido = await arrastrar('header .ventana-titulo', -120, 60);
    if (movido !== '-120,60') throw new Error('el visor no se movió con la barra del título: ' + movido);
    const desdeBoton = await arrastrar('header button', -50, 50);
    if (desdeBoton !== '0,0') throw new Error('arrastrar desde un botón de la barra movió el visor: ' + desdeBoton);
    await captura('visor-movido');
    const completa = await evaluar(`(() => { const v = document.querySelector('#app-imagen.activa'); const antes = v.getBoundingClientRect(); v.querySelector('header').dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); const r = v.getBoundingClientRect(), max = v.classList.contains('maximizada'), area = v.parentElement.getBoundingClientRect();
      v.querySelector('header .ventana-control').click(); const d = v.getBoundingClientRect();
      return max && Math.round(r.width) === Math.round(area.width) && Math.round(r.x) === Math.round(area.x) && !v.classList.contains('maximizada') && Math.round(d.x) === Math.round(antes.x) && Math.round(d.width) === Math.round(antes.width); })()`);
    if (!completa) throw new Error('el visor no se maximiza/restaura como una ventana (doble clic y botón)');
    await evaluar(`document.querySelector('#app-imagen.activa .ventana-cerrar').click()`);
    await hasta(`!document.querySelector('#app-imagen')`);
  });
  await paso('Copiar y pegar (archivos-operaciones)', async () => {
    const l = `${A}.querySelector('.fm-lista')`;
    await evaluar(`(() => { const f = ${fila('b.txt')}; const r = f.getBoundingClientRect(); f.dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: r.x + 20, clientY: r.y + 5 })); })()`);
    await evaluar(`${l}.dispatchEvent(new KeyboardEvent('keydown', { key: 'c', ctrlKey: true, bubbles: true }))`);
    await evaluar(`${l}.dispatchEvent(new KeyboardEvent('keydown', { key: 'v', ctrlKey: true, bubbles: true }))`);
    await esperar(1500);
    if (await evaluar(`!!${dialogo}`)) { console.log('   pregunta: ' + (await evaluar(`${dialogo}.textContent.replace(/\\s+/g, ' ').slice(0, 120)`))); await captura('pegar-pregunta'); await evaluar(`[...${dialogo}.querySelectorAll('button')].find(b => /copia|ambos|conservar/i.test(b.textContent))?.click()`); await esperar(1500); }
    console.log('   filas: ' + (await evaluar(`[...${A}.querySelectorAll('.fm-lista [role=option]')].map(x => x.querySelector('.fm-nombre, [class*=nombre]')?.textContent ?? x.textContent.slice(0, 20)).join(', ')`)));
    await captura('tras-pegar');
  });
  await paso('Selección con recuadro (archivos-recuadro)', async () => {
    // Arrastrar desde el vacío de abajo hasta la primera fila selecciona todo lo que toca; un clic en el vacío sin moverse deselecciona.
    const recuadro = dx => evaluar(`(async () => {
      // Puede haber varias listas en la ventana (paneles ocultos); el recuadro se prueba en la que se ve.
      const listas = [...${A}.querySelectorAll('.fm-lista')], l = listas.find(n => n.offsetWidth > 0 && n.offsetHeight > 0) || listas[0];
      const r = l.getBoundingClientRect(), filas = [...l.querySelectorAll('[data-i]')];
      const x = r.left + l.clientWidth - 30, y = r.top + l.clientHeight - 10;
      const en = document.elementFromPoint(x, y);
      if (en !== l) {
        const d = n => n ? n.tagName.toLowerCase() + (n.id ? '#' + n.id : '') + (typeof n.className === 'string' && n.className ? '.' + n.className.trim().split(' ').join('.') : '') : 'nada';
        return 'el punto de partida no está en el vacío de la lista (' + JSON.stringify({ en: d(en), punto: [Math.round(x), Math.round(y)], lista: [Math.round(r.width), Math.round(r.height)], listas: listas.length, filas: filas.length, desborda: l.scrollHeight > l.clientHeight, dialogo: !!document.querySelector('dialog, .ed-modal'), ventanaDelPunto: en && en.closest('.app') ? en.closest('.app').id : null }) + ')';
      }
      const destino = filas[0].getBoundingClientRect();
      const ev = (t, cx, cy, b) => new PointerEvent(t, { bubbles: true, cancelable: true, isPrimary: true, pointerType: 'mouse', pointerId: 7, button: 0, buttons: b, clientX: cx, clientY: cy });
      const [fx, fy] = ${dx === null} ? [x, y] : [destino.left + 2, destino.top + 2];
      l.dispatchEvent(ev('pointerdown', x, y, 1));
      l.dispatchEvent(ev('pointermove', fx, fy, 1));
      await new Promise(f => requestAnimationFrame(() => requestAnimationFrame(f)));
      l.dispatchEvent(ev('pointerup', fx, fy, 0));
      l.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1, clientX: fx, clientY: fy }));
      return l.querySelectorAll('[aria-selected=true]').length + '/' + filas.length + (l.querySelector('.fm-recuadro') ? ' (quedó el recuadro)' : '');
    })()`);
    const todo = await recuadro(1);
    const [elegidas, total] = todo.split('/');
    if (Number(elegidas) < 2 || elegidas !== total) throw new Error('el recuadro no seleccionó todas las filas: ' + todo);
    console.log('   recuadro: ' + todo);
    await captura('recuadro');
    const clic = await recuadro(null);
    if (!clic.startsWith('0/')) throw new Error('un clic en el vacío no deseleccionó: ' + clic);
  });
}
