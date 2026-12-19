// CEF (6.2): sin SOLH_VISOR_DEPURAR el visor no abre ningún puerto TCP, ni él ni ninguno de sus procesos hijos (dibujo, GPU, red, utilidades).
// El arnés lo arranca sin las variables del protocolo de depuración (`sinDepurar`) y lee los sockets en escucha de /proc.
import { createServer } from 'node:net';

export const sinDepurar = true;

export default async function ({ esperar, visor, escuchas }) {
  // Control positivo: el detector tiene que ver un puerto que sí está abierto (este mismo proceso escucha uno), o «ninguno» no probaría nada.
  const control = createServer();
  await new Promise(r => control.listen(0, '127.0.0.1', r));
  const visto = escuchas([process.pid]);
  const puertoControl = control.address().port;
  control.close();
  if (!visto.some(e => e.puerto === puertoControl)) throw new Error('el detector de puertos no ve un socket en escucha que sí existe: la prueba no vale');

  // El visor tiene que estar de verdad en marcha (con hijos), no haber muerto al arrancar.
  let arbol = [];
  for (let t = 0; t < 20000; t += 500) { arbol = visor.arbol(); if (arbol.length >= 4) break; await esperar(500); }
  if (arbol.length < 4) throw new Error(`el visor no arrancó (procesos: ${arbol.length})`);
  await esperar(8000); // tiempo de sobra para que el shell cargue y Chromium abra lo que fuera a abrir
  arbol = visor.arbol();
  const abiertos = escuchas();
  console.log(`visor sin SOLH_VISOR_DEPURAR: ${arbol.length} procesos revisados, puertos TCP en escucha: ${abiertos.length}`);
  if (abiertos.length) throw new Error('puertos TCP abiertos sin SOLH_VISOR_DEPURAR: ' + abiertos.map(e => `${e.comando}[${e.pid}] ${e.local}`).join(', '));
}
