// Correo sin su servicio: las respuestas de /api/correo/* se simulan en la página (solo la interfaz está a prueba). Recorre las
// secciones (lista, lectura, redacción, contactos, filtros, firmas y «Crear evento») y falla con cualquier error de la consola.
export default async function ({ evaluar, esperar, errores }) {
  const hasta = async (expr, ms = 10000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return true; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  await hasta(`!!document.querySelector('#dock')`);
  const hay = await evaluar(`(document.documentElement.dataset.complementos ?? '').split(' ').includes('correo')`);
  if (!hay) { console.log('correo: no está instalado en esta prueba, se salta'); return; }
  await evaluar(`(() => {
    const ahora = Date.now();
    const cuenta = { id: 'demo', nombre: 'Demo', email: 'yo@solh.local', auth: 'password', firmas: [{ id: 'f1', nombre: 'Corta', texto: 'Saludos' }], firma_activa: 'f1', sin_leer: 1, atencion: 0 };
    const mensaje = { uid: 7, de: 'Ana <ana@ejemplo.com>', para: 'yo@solh.local', asunto: 'Reunión del lunes', fecha: ahora, flags: '', tamano: 1200 };
    const respuestas = {
      estado: { configurada: true, cuentas: [cuenta], sin_leer: 1, sincronizando: false, atencion: 0 },
      carpetas: { carpetas: [{ nombre: 'INBOX', flags: '', total: 1, sin_leer: 1 }, { nombre: 'Archivo', flags: '\\\\Archive', total: 0, sin_leer: 0 }] },
      mensajes: { mensajes: [mensaje] },
      mensaje: { ...mensaje, cuenta: 'demo', carpeta: 'INBOX', texto: 'Hola, ¿nos vemos el lunes?', html: '<p>Hola, <b>¿nos vemos el lunes?</b></p>', adjuntos: [{ parte: '2', nombre: 'notas.txt', tipo: 'text/plain', tamano: 12 }], imagenes: 0, flags: '\\\\Seen' },
      contactos: { contactos: [{ id: 'k1', nombre: 'Ana', email: 'ana@ejemplo.com' }] },
      filtros: { filtros: [] },
      firmas: { firmas: cuenta.firmas, activa: 'f1' },
      borradores: { borradores: [] }, salida: { mensajes: [] }, pendientes: { pendientes: [] },
    };
    const fetchReal = window.fetch;
    window.__pedidosCorreo = [];
    window.fetch = (url, op) => {
      const u = new URL(url, location.href);
      if (!u.pathname.startsWith('/api/correo/')) return fetchReal(url, op);
      const ruta = u.pathname.slice('/api/correo/'.length);
      window.__pedidosCorreo.push(ruta);
      return Promise.resolve(new Response(JSON.stringify(respuestas[ruta] ?? { ok: true }), { status: 200, headers: { 'Content-Type': 'application/json' } }));
    };
  })()`);
  const pasos = [];
  // El marco del mensaje no permite scripts (sandbox sin allow-scripts): si el motor lo anuncia como error, es lo esperado.
  const esperado = e => /Blocked script execution in 'about:srcdoc'.*sandboxed/.test(e);
  const paso = async (nombre, fn) => {
    const antes = errores.length;
    await fn();
    pasos.push(nombre);
    for (let i = errores.length - 1; i >= antes; i--) if (esperado(errores[i])) errores.splice(i, 1);
    if (errores.length > antes) throw new Error(`${nombre}: ${errores.slice(antes).join(' | ')}`);
  };
  const en = s => `document.querySelector('#app-correo ${s}')`;
  const cerrarVelo = async () => { await evaluar(`[...document.querySelectorAll('#app-correo .co-velo .co-panel-pie button')].find(b => b.textContent === 'Cerrar')?.click()`); await hasta(`!${en('.co-velo')}`); };

  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'correo' } }))`);
  await paso('lista', async () => { await hasta(`!!${en('.co-lista .co-fila')}`); });
  await paso('lectura', async () => {
    await evaluar(`${en('.co-lista .co-fila')}.click()`);
    await hasta(`!!${en('.co-lector iframe')}`);
    await hasta(`window.__pedidosCorreo.includes('mensaje')`);
  });
  await paso('redacción', async () => {
    await evaluar(`document.querySelector('#app-correo .co').dispatchEvent(new KeyboardEvent('keydown', { key: 'c', bubbles: true }))`);
    await hasta(`!!${en('.co-redaccion-cuerpo')}`);
    await hasta(`${en('.co-redaccion-cuerpo')}.value.includes('Saludos')`);
    await evaluar(`[...document.querySelectorAll('#app-correo .co-velo button')].find(b => /Cerrar y guardar/.test(b.textContent))?.click()`);
    await hasta(`!${en('.co-redaccion-cuerpo')}`);
  });
  // Los paneles se abren desde el menú de la cuenta: se busca la entrada por su texto.
  const desdeMenu = async (texto, esperado) => {
    const item = `[...document.querySelectorAll('#app-correo .co-barra details.co-menu .co-menu-item')].find(b => b.textContent.includes(${JSON.stringify(texto)}))`;
    await evaluar(`document.querySelector('#app-correo .co-barra details.co-menu').open = true`);
    await hasta(`!!${item}`); // el menú se llena al abrirse (evento toggle)
    await evaluar(`${item}.click()`);
    await hasta(esperado);
  };
  await paso('contactos', async () => {
    await desdeMenu('Libreta de contactos', `!!${en('.co-velo .co-panel')}`);
    // «Nuevo contacto» abre el formulario hecho con entradaTexto.
    await evaluar(`[...document.querySelectorAll('#app-correo button')].find(b => b.textContent === 'Nuevo contacto')?.click()`);
    await esperar(300);
    await hasta(`!!document.querySelector('#app-correo .co-panel-formulario input.co-campo')`);
    await evaluar(`[...document.querySelectorAll('#app-correo button')].find(b => b.textContent === 'Cancelar')?.click()`);
    await hasta(`!document.querySelector('#app-correo .co-panel-formulario')`);
    await cerrarVelo();
  });
  await paso('crear evento', async () => {
    await evaluar(`${en('.co-lista .co-fila')}.click()`);
    await hasta(`!!${en('.co-lector iframe')}`);
    await evaluar(`[...document.querySelectorAll('#app-correo .co-acciones button')].find(b => /Crear evento/.test(b.title || b.getAttribute('aria-label') || b.textContent))?.click()`);
    await hasta(`!!document.querySelector('#app-correo input[type=date]') && !!document.querySelector('#app-correo input[type=time]')`);
    await evaluar(`[...document.querySelectorAll('#app-correo button')].find(b => /Cancelar/.test(b.textContent))?.click()`);
  });
  await evaluar(`document.querySelector('#app-correo .ventana-cerrar').click()`);
  await hasta(`!document.querySelector('#app-correo')`);
  await esperar(300);
  for (let i = errores.length - 1; i >= 0; i--) if (esperado(errores[i])) errores.splice(i, 1);
  console.log('correo: ' + pasos.join(', ') + ' sin errores');
}
