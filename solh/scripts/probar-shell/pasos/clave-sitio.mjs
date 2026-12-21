// Un sitio con usuario y contraseña (autenticación HTTP): el shell pregunta, y con la clave correcta la página carga.
import assert from 'node:assert/strict';
import { createServer } from 'node:http';

export default async function ({ evaluar, captura, esperar }) {
  const pedidos = [];
  const servidor = createServer((q, r) => {
    const dada = Buffer.from((q.headers.authorization ?? '').replace('Basic ', ''), 'base64').toString();
    pedidos.push(dada);
    if (dada !== 'ana:secreta') { r.writeHead(401, { 'WWW-Authenticate': 'Basic realm="zona privada"' }); r.end('no'); return; }
    r.writeHead(200, { 'Content-Type': 'text/html' });
    r.end('<title>adentro</title>hola');
  });
  await new Promise(listo => servidor.listen(0, '127.0.0.1', listo));
  const hasta = async expr => {
    for (let i = 0; i < 100; i++) {
      if (await evaluar(expr)) return;
      await esperar(100);
    }
    assert.fail(expr);
  };
  const dialogo = `document.querySelector('dialog input[type=password]')?.closest('dialog')`;
  const entrar = async clave => {
    await hasta(`!!${dialogo}`);
    await evaluar(`(() => { const d = ${dialogo}; d.querySelector('input[type=text]').value = 'ana'; d.querySelector('input[type=password]').value = '${clave}';
      [...d.querySelectorAll('button')].find(b => b.textContent === 'Entrar').click(); })()`);
    // Con la clave mal puesta el diálogo vuelve enseguida: se espera a que el servidor la reciba, no a que se cierre.
    for (let i = 0; i < 100 && !pedidos.includes(`ana:${clave}`); i++) await esperar(100);
    assert.ok(pedidos.includes(`ana:${clave}`), 'el servidor no recibió la clave');
    await esperar(800);
  };
  try {
    await hasta(`!!document.querySelector('#dock')`);
    await evaluar(`document.dispatchEvent(new CustomEvent('solh:abrir-url', { detail: { url: 'http://127.0.0.1:${servidor.address().port}/privado' } }))`);
    await hasta(`!!${dialogo}`);
    await captura('clave');
    await entrar('mala');
    await entrar('secreta'); // con la clave mal puesta vuelve a preguntar
    await hasta(`[...document.querySelectorAll('.nv-tab')].some(t => t.textContent.includes('adentro'))`);
    await hasta(`!${dialogo}`);
  } finally {
    servidor.close();
    servidor.closeAllConnections();
  }
}
