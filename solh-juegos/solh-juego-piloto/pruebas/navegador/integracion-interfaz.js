// Integración de la etapa 16 desde juego.js: ?interfaz sustituye el Canvas original por las 18 pantallas.
// Se ejecuta con `node pruebas/navegador.mjs integracion-interfaz interfaz` (y con `interfaz&audio`).
const r = [], fallos = [];
const espera = ms => new Promise(res => setTimeout(res, ms));
const verificar = (cond, msg) => { r.push((cond ? 'OK   ' : 'FALLA ') + msg); if (!cond) fallos.push(msg); };
const texto = (raiz, s) => [...raiz.querySelectorAll('button')].find(b => b.textContent.includes(s));
const pulsar = (raiz, s) => { const b = texto(raiz, s); if (!b) throw new Error('No aparece el botón «' + s + '»'); b.click(); };
const tecla = (key, tipo = 'keydown') => window.dispatchEvent(new KeyboardEvent(tipo, { key, bubbles: true, cancelable: true }));
try {
  localStorage.clear();
  const m = await import('/apps/piloto/juego.js');
  const caja = document.createElement('div');
  caja.style.cssText = 'width:480px;height:700px';
  document.body.append(caja);
  const api = await m.montar(caja, 'piloto');
  const raiz = caja.querySelector('.lh-interfaz');
  verificar(!!raiz, '?interfaz monta la interfaz completa');
  verificar(!caja.querySelector('.juego-piloto'), 'no se monta el título original detrás de los menús');
  verificar(!!raiz?.querySelector('[data-pantalla="splash"]'), 'empieza en la pantalla de presentación');
  pulsar(raiz, 'Entrar en el menú'); await espera(150);
  verificar(!!raiz.querySelector('[data-pantalla="menu"]'), 'el splash abre el menú principal');
  pulsar(raiz, 'Continuar campaña'); await espera(350);
  const lienzo = raiz.querySelector('canvas');
  verificar(!!raiz.querySelector('[data-pantalla="hud"]'), 'Continuar campaña abre el HUD');
  verificar(lienzo?.width === 480 && lienzo?.height === 640, `el HUD dibuja a doble resolución (${lienzo?.width}×${lienzo?.height})`);
  tecla('p'); await espera(150);
  verificar(!!raiz.querySelector('[data-pantalla="pausa"]'), 'P abre el menú de pausa');
  const antes = lienzo.toDataURL();
  await espera(300);
  verificar(lienzo.toDataURL() === antes, 'con un menú encima no se simula ni se repinta la partida');
  tecla('p'); await espera(150);
  verificar(!!raiz.querySelector('[data-pantalla="hud"]'), 'P vuelve al combate');
  api.ocultar(); await espera(100);
  verificar(!!raiz.querySelector('[data-pantalla="pausa"]'), 'ocultar la app pausa la partida como en el título original');
  api.cerrar(); await espera(100);
  verificar(!caja.querySelector('.lh-interfaz'), 'cerrar retira la interfaz y sus listeners');
  window.dispatchEvent(new Event('blur')); document.dispatchEvent(new Event('visibilitychange')); await espera(150);
  verificar(!caja.querySelector('.lh-interfaz'), 'después de cerrar, blur y visibilitychange no reactivan nada');
} catch (e) { fallos.push('ERROR ' + e.stack); r.push('ERROR ' + e.stack); }
await fetch('/fin', { method: 'POST', body: JSON.stringify({ integracion: r, fallos }) });
