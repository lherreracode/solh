// Explorador FTP del Editor con el servidor simulado en la página (/api/archivos/ftp/*): conectar, crear una carpeta y un archivo
// desde la barra de la ruta (el archivo nuevo se abre en una pestaña) y el menú contextual de una subcarpeta.
export default async function ({ evaluar, esperar, errores }) {
  const hasta = async (expr, ms = 8000) => { for (let t = 0; t < ms; t += 100) { if (await evaluar(expr)) return; await esperar(100); } throw new Error('no se cumplió: ' + expr); };
  const R = `document.querySelector('#app-editor')`;
  await hasta(`!!document.querySelector('#dock')`);
  const antes = errores.length;
  await evaluar(`(() => {
    const S = window.__ftp = { pedidos: [], filas: [{ nombre: 'web', carpeta: true, tamano: null }, { nombre: 'leeme.txt', carpeta: false, tamano: 5 }] };
    localStorage.setItem('solh.fm.ftp', JSON.stringify([{ id: 'prueba', nombre: 'Servidor de prueba', protocolo: 'ftp', servidor: 'ftp.ejemplo.com', puerto: 21, usuario: 'yo', ruta: '/', sinClave: true }]));
    const json = v => Promise.resolve(new Response(JSON.stringify(v), { status: 200, headers: { 'Content-Type': 'application/json' } }));
    const fetchReal = window.fetch;
    window.fetch = (url, op) => {
      const u = new URL(url, location.href);
      if (!u.pathname.startsWith('/api/archivos/ftp/')) return fetchReal(url, op);
      const accion = u.pathname.slice('/api/archivos/ftp/'.length);
      const c = op?.body && typeof op.body === 'string' && op.body.startsWith('{') ? JSON.parse(op.body) : {};
      S.pedidos.push({ accion, ruta: c.ruta, nombre: c.nombre, nuevo: c.nuevo, texto: c.texto });
      if (accion === 'listar') return json({ ruta: c.ruta || '/', filas: c.ruta === '/web' ? [] : S.filas, truncada: false });
      if (accion === 'crear') { S.filas.push({ nombre: c.nombre, carpeta: true, tamano: null }); return json({ ok: true }); }
      if (accion === 'guardar_texto') { S.filas.push({ nombre: c.nombre, carpeta: false, tamano: 0 }); return json({ ok: true, version: 'v1' }); }
      if (accion === 'leer_texto') return json({ ok: true, contenido: '', version: 'v1', fin_linea: 'LF', bom: false });
      return json({ ok: true });
    };
  })()`);
  await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-app', { detail: { id: 'editor' } }))`);
  await hasta(`!!${R}?.querySelector('.ed')`);
  await evaluar(`document.dispatchEvent(new Event('solh:conexiones-ftp'))`);
  await hasta(`!!${R}.querySelector('[aria-label="Explorador FTP o SFTP"]')`);
  await evaluar(`${R}.querySelector('[aria-label="Explorador FTP o SFTP"]').click()`);
  await hasta(`${R}.querySelector('[aria-label="Explorador FTP o SFTP"] use')?.getAttribute('href') === '#i-ftp'`);
  console.log('icono del FTP: ftp');
  await hasta(`!!${R}.querySelector('.ed-ftp-panel [aria-label="Servidor de prueba"]')`);
  await evaluar(`${R}.querySelector('.ed-ftp-panel [aria-label="Servidor de prueba"]').click()`);
  await hasta(`!!${R}.querySelector('.ed-ftp-ruta [aria-label="Nueva carpeta en esta carpeta"]')`);

  const nombrar = async (nombre) => {
    await hasta(`!!document.querySelector('.ed-modal[role=dialog] input')`);
    await evaluar(`(() => { const i = document.querySelector('.ed-modal[role=dialog] input'); i.value = ${JSON.stringify(nombre)}; document.querySelector('.ed-modal[role=dialog] .aj-boton.principal').click(); })()`);
  };
  await evaluar(`${R}.querySelector('.ed-ftp-ruta [aria-label="Nueva carpeta en esta carpeta"]').click()`);
  await nombrar('nueva');
  await hasta(`window.__ftp.pedidos.some(p => p.accion === 'crear' && p.ruta === '/' && p.nombre === 'nueva')`);
  await hasta(`[...${R}.querySelectorAll('.ed-ftp-panel .ed-nodo-nombre')].some(n => n.textContent === 'nueva')`);
  console.log('nueva carpeta: creada y listada');

  await evaluar(`${R}.querySelector('.ed-ftp-ruta [aria-label="Nuevo archivo en esta carpeta"]').click()`);
  await nombrar('index.html');
  await hasta(`window.__ftp.pedidos.some(p => p.accion === 'guardar_texto' && p.nuevo === true && p.texto === '' && p.nombre === 'index.html')`);
  await hasta(`[...${R}.querySelectorAll('.ed-tab')].some(t => t.textContent.includes('index.html'))`);
  console.log('nuevo archivo: creado vacío y abierto');

  await evaluar(`(() => { const f = [...${R}.querySelectorAll('.ed-ftp-panel .ed-nodo')].find(n => n.textContent.includes('web')); const r = f.getBoundingClientRect(); f.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: r.left + 10, clientY: r.top + 5 })); })()`);
  await hasta(`[...document.querySelectorAll('.ed-menu [role=menuitem]')].map(b => b.textContent).join('|') === 'Nuevo archivo…|Nueva carpeta…|Abrir esta carpeta'`);
  await evaluar(`[...document.querySelectorAll('.ed-menu [role=menuitem]')].find(b => b.textContent === 'Nueva carpeta…').click()`);
  await nombrar('img');
  await hasta(`window.__ftp.pedidos.some(p => p.accion === 'crear' && p.ruta === '/web' && p.nombre === 'img')`);
  console.log('menú de una subcarpeta: crea adentro');
  // Desconectar (desde la barra de la ruta) y volver a conectar (desde la lista).
  await evaluar(`${R}.querySelector('.ed-ftp-ruta [aria-label="Desconectar"]').click()`);
  await hasta(`!${R}.querySelector('.ed-ftp-ruta') && !!${R}.querySelector('.ed-ftp-panel [aria-label="Conectar Servidor de prueba"]')`);
  await hasta(`!${R}.querySelector('.ed-ftp-panel .fm-lugar small')?.textContent.includes('Conectado')`);
  const listados = await evaluar(`window.__ftp.pedidos.filter(p => p.accion === 'listar').length`);
  await evaluar(`${R}.querySelector('.ed-ftp-panel [aria-label="Conectar Servidor de prueba"]').click()`);
  await hasta(`!!${R}.querySelector('.ed-ftp-ruta') && window.__ftp.pedidos.filter(p => p.accion === 'listar').length > ${listados}`);
  await hasta(`!!${R}.querySelector('.ed-ftp-panel [aria-label="Desconectar Servidor de prueba"]')`);
  await evaluar(`${R}.querySelector('.ed-ftp-panel [aria-label="Desconectar Servidor de prueba"]').click()`);
  await hasta(`!${R}.querySelector('.ed-ftp-ruta')`);
  console.log('desconectar y conectar: desde la barra y desde la lista');
  if (errores.length > antes) throw new Error(errores.slice(antes).join(' | '));
}
