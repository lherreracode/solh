// Motor común de los juegos de LH (Corre y Salta, Mundo): lienzo, marcador, botón, bucle de paso fijo, pausa, récord y el contrato de cierre del
// shell. No sabe qué juego monta: recibe la definición del juego y solo la usa (ver corredor.js o mundo.js, al lado de juego.js).
//
// Una definición de juego tiene:
//   ancho, alto          tamaño del lienzo
//   ayuda                texto bajo el juego (y la etiqueta del lienzo)
//   etiquetaPuntos       «Puntos», «Monedas»…
//   record               { clave, limite }: dónde se guarda el récord en el navegador del shell y su valor máximo válido
//   teclas               teclas de movimiento → campo de la entrada ({ ArrowLeft: 'left', … }); vacío si el juego no se mueve con teclas
//   crear()              estado inicial (con `phase`: 'ready' | 'running' | 'over' | 'won')
//   avanzar(estado, entrada)  un paso de 1/60 s
//   accion(estado)       saltar, empezar o volver a jugar; devuelve el estado nuevo
//   puntos(estado)       el número del marcador
//   dibujar(ctx, estado, sprites, entrada)
//   ganado               texto del marcador al ganar (opcional)
import { h } from '/dom.js'; // absoluto: el motor vive en apps/<juego>/juegos/
import { createAccumulator, stepsFor, resetAccumulator } from './loop.js';
import { loadSprites } from './sprites.js';
import { leerRecord, guardarRecord } from './records.js';

/** Monta el juego `juego` en `contenedor`. `senal` se dispara al cerrar la ventana (contrato de montar del shell de SOLH). */
export async function montarJuego(contenedor, juego, senal) {
  const sprites = await loadSprites();
  const reloj = createAccumulator();
  const entrada = { left: false, right: false, down: false };
  let estado = juego.crear();
  let record = leerRecord(juego.record);
  let cuadro = 0;
  let pausa = false;
  const pista = h('canvas', { width: juego.ancho, height: juego.alto, tabindex: '0', 'aria-label': juego.ayuda });
  const ctx = pista.getContext('2d');
  const marcador = h('span');
  const boton = h('button', { type: 'button', onclick: () => {
    if (estado.phase === 'running' && !pausa) pausar();
    else accion();
    pista.focus();
  } });
  const panel = h('div', { class: 'juego-lh' }, pista, h('footer', {}, marcador, boton), h('small', { texto: juego.ayuda }));
  contenedor.append(panel);

  function pintar() {
    juego.dibujar(ctx, estado, sprites, entrada);
    const fin = estado.phase === 'won' ? (juego.ganado ?? '¡Ganaste!') + ' · ' : estado.phase === 'over' ? 'Fin de la partida · ' : '';
    const texto = fin + juego.etiquetaPuntos + ' ' + juego.puntos(estado) + ' · Récord ' + record;
    if (marcador.textContent !== texto) marcador.textContent = texto;
    const etiqueta = pausa ? 'Continuar' : estado.phase === 'running' ? 'Pausar' : estado.phase === 'ready' ? 'Jugar' : 'Volver a jugar';
    if (boton.textContent !== etiqueta) boton.textContent = etiqueta;
  }
  function avanzar(ahora) {
    cuadro = 0;
    for (let n = stepsFor(reloj, ahora); n > 0; n--) juego.avanzar(estado, entrada);
    if (estado.phase === 'running') cuadro = requestAnimationFrame(avanzar);
    else record = guardarRecord(juego.record, juego.puntos(estado)).best;
    pintar();
  }
  function accion() {
    if (!pausa) estado = juego.accion(estado);
    pausa = false;
    if (!cuadro) {
      resetAccumulator(reloj);
      cuadro = requestAnimationFrame(avanzar);
    }
    pintar();
  }
  function pausar() {
    if (estado.phase !== 'running') return;
    cancelAnimationFrame(cuadro);
    cuadro = 0;
    pausa = true;
    entrada.left = entrada.right = entrada.down = false;
    pintar();
  }
  pista.addEventListener('pointerdown', () => { pista.focus(); accion(); });
  pista.addEventListener('blur', pausar);
  pista.addEventListener('keydown', e => {
    if (juego.teclas[e.key]) entrada[juego.teclas[e.key]] = true;
    else if ([' ', 'ArrowUp', 'Enter'].includes(e.key)) { if (!e.repeat) accion(); }
    else return;
    e.preventDefault();
  });
  pista.addEventListener('keyup', e => { if (juego.teclas[e.key]) entrada[juego.teclas[e.key]] = false; });
  // El botón controla la pausa sin que el cambio de foco adelante su acción.
  boton.addEventListener('mousedown', e => e.preventDefault());
  window.addEventListener('blur', pausar, { signal: senal });
  document.addEventListener('visibilitychange', () => { if (document.hidden) pausar(); }, { signal: senal });
  pintar();
  return { mostrar: () => pista.focus(), ocultar: pausar, cerrar: () => { pausar(); cancelAnimationFrame(cuadro); cuadro = 0; } };
}
