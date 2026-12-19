// Integración con el shell: monta juego.js como lo hace SOLH (con /dom.js del shell) y lo maneja con el teclado.
const r = [], fallos = [];
const espera = ms => new Promise(res => setTimeout(res, ms));
const tecla = (c, key, tipo = 'keydown') => c.dispatchEvent(new KeyboardEvent(tipo, { key, bubbles: true, cancelable: true }));
const verificar = (cond, msg) => { r.push((cond ? 'OK   ' : 'FALLA ') + msg); if (!cond) fallos.push(msg); };
try {
  localStorage.clear();
  const m = await import('/apps/piloto/juego.js');
  const caja = document.createElement('div'); caja.style.cssText = 'width:480px;height:700px'; document.body.append(caja);
  const api = await m.montar(caja, 'piloto');
  const c = caja.querySelector('canvas'), boton = caja.querySelector('button');
  c.focus(); await espera(200);
  verificar(c.width === 480 && c.height === 640, `modo mejorado por omisión (${c.width}×${c.height})`);
  verificar(boton.textContent === 'Despegar', 'título: botón Despegar');
  tecla(c, 'g'); await espera(100);
  verificar(c.width === 240 && localStorage.getItem('solh.games.v1.piloto.graphics') === 'clasico', 'G cambia a clásico y se guarda');
  tecla(c, 'g'); await espera(100);
  verificar(c.width === 480, 'G vuelve a mejorado');
  tecla(c, 'Enter'); await espera(300);
  verificar(boton.textContent === 'Pausar', 'Enter despega');
  tecla(c, ' '); await espera(800); tecla(c, ' ', 'keyup');
  tecla(c, 'p'); await espera(100);
  verificar(boton.textContent === 'Continuar', 'P pausa');
  tecla(c, 'p'); await espera(100);
  verificar(boton.textContent === 'Pausar', 'P reanuda');
  tecla(c, 'g'); await espera(150);
  verificar(c.width === 240 && boton.textContent === 'Pausar', 'G durante la partida cambia el dibujo sin cortar la partida');
  window.dispatchEvent(new Event('blur')); await espera(100);
  verificar(boton.textContent === 'Continuar', 'perder el foco de la ventana pausa');
  tecla(c, 'p'); await espera(150);
  verificar(boton.textContent === 'Pausar', 'reanudada antes de cerrar');
  api.cerrar(); await espera(100);
  const lienzoAntes = c.toDataURL();
  window.dispatchEvent(new Event('blur')); document.dispatchEvent(new Event('visibilitychange')); await espera(200);
  verificar(c.toDataURL() === lienzoAntes, 'después de cerrar, el blur y visibilitychange ya no tocan el juego (no repinta)');
  await espera(300);
  verificar(c.toDataURL() === lienzoAntes, 'después de cerrar, el bucle está detenido');
} catch (e) { fallos.push('ERROR ' + e.stack); r.push('ERROR ' + e.stack); }
await fetch('/fin', { method: 'POST', body: JSON.stringify({ integracion: r, fallos }) });
