// Laboratorio de las seis aeronaves (etapa 15). Herramienta SOLO de desarrollo: no se empaqueta ni se abre desde el juego.
//   node pruebas/navegador.mjs servir → http://127.0.0.1:8787/herramientas/aviones15.html
// Permite elegir avión, nivel y semilla, ajustar velocidad/cadencia/daño/potencia, probar armas, rizo y habilidades,
// forzar animaciones, dibujar hitboxes y anclas, simular desbloqueos SIN tocar el perfil real y medir el coste por cuadro.
import { crearJuego, paso, aplicarPremio } from '/apps/piloto/piloto/mundo.js';
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { IDS_AVIONES, AVIONES15 } from '/apps/piloto/piloto/aviones.js';
import { perfilVacio, aplicarEvento } from '/apps/piloto/piloto/desbloqueos.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie, cargarPremios, cargarAviones } from '/apps/piloto/piloto/sprites.js';
import { PREMIOS } from '/apps/piloto/piloto/premios.js';

const E = 2, Q = { izq: false, der: false, arr: false, aba: false, fuego: true, rizo: false, habilidad: false };
const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const mascota = await new Promise(r => { const i = new Image(); i.onload = () => r(i); i.onerror = () => r(null); i.src = '/apps/piloto/piloto/sprites/lh-reposo.png'; });
const aviones = await cargarAviones(base('player/'));
const hojas = {
  lh: aviones['lh-classic'], escolta: await cargarHoja(base('escorts/'), 'escort.png'),
  cazas: await cargarCazas(base('enemies/fighters/')), bombarderos: await cargarBombarderos(base('enemies/bombers/')),
  superficie: await cargarSuperficie(base('enemies/')), efectos: await cargarHoja(base('effects/'), 'explosions/small.png'),
  premios: await cargarPremios(base('powerups/'), PREMIOS), aviones,
};
const lienzo = document.getElementById('pantalla'), ctx = lienzo.getContext('2d');
ctx.imageSmoothingEnabled = false;
const $ = id => document.getElementById(id);
const selector = $('id');
for (const id of IDS_AVIONES) {
  const op = document.createElement('option'); op.value = id; op.textContent = AVIONES15[id].nombre; selector.append(op);
}
let j = null, pintor = null, reproduciendo = false, cuadro = 0, ultimo = 0, acumulado = 0, perfilCopia = perfilVacio(), medias = [];

function reiniciar() {
  const id = selector.value;
  j = crearJuego({ nivel: Number($('nivel').value), semilla: Number($('semilla').value) || 15, avion: id, premios: { ampliados: true } });
  j.avion15 = { ...j.avion15 };
  aplicarAjustes();
  pintor = crearPintor(ctx, { mascota, escala: E, hojas, perfil: 'alto', medir: true, avion: id });
  medias = [];
  pintar();
}

function aplicarAjustes() {
  if (!j) return;
  j.avion15.vel = Number($('vel').value) / 100;
  j.jugador.dano = Number($('dan').value) / 100;
  j.jugador.cadencia = Number($('cad').value) / 100;
  j.potencia = Number($('pot').value);
}

function caja(x, y, w, h, color) {
  ctx.save(); ctx.setTransform(E, 0, 0, E, 0, 0);
  ctx.strokeStyle = color; ctx.lineWidth = 1 / E; ctx.strokeRect(Math.round(x - w / 2) + 0.5 / E, Math.round(y - h / 2) + 0.5 / E, w, h);
  ctx.restore();
}

function depurar() {
  if (!j || !$('cajas').checked) return;
  const p = j.jugador, HB = j.avion15.hitbox, T = j.avion15.tamano;
  caja(p.x, p.y, HB.w, HB.h, '#39bdf8');
  caja(p.x, p.y, T.w, T.h, 'rgba(233,184,62,0.55)');
  for (const b of j.balasEnemigas) caja(b.x, b.y, b.w ?? 3, b.h ?? 3, '#ff5ad8');
  if ($('anclas').checked) {
    ctx.save(); ctx.setTransform(E, 0, 0, E, 0, 0);
    ctx.fillStyle = '#e9b83e'; ctx.fillRect(p.x * E - 1, (p.y - 8) * E, 2, 2);
    ctx.restore();
  }
}

function pintar() {
  if (!j || !pintor) return;
  const t0 = performance.now();
  pintor.partida(j, { alfa: 1, pasos: 0 });
  const coste = performance.now() - t0;
  if (medias.length < 240) medias.push(coste);
  depurar();
  const def = j.avion15, S = j.hab;
  $('estado').textContent = [
    `${def.nombre} · nivel ${j.nivel} · fase ${j.fase} · puntos ${j.puntos}`,
    `vel ${def.vel.toFixed(2)} · acel ${def.acel} · giro ${def.manejo}° · dano ${j.jugador.dano.toFixed(2)} · cad ${j.jugador.cadencia.toFixed(2)}`,
    `hitbox ${def.hitbox.w}×${def.hitbox.h} · dibujo ${def.tamano.w}×${def.tamano.h} · balas ${j.balas.length}/${j.balasEnemigas.length}`,
    `hab ${def.habilidad?.nombre ?? 'ninguna'} · activa ${S?.activa ?? 0} · recarga ${S?.recarga ?? 0} · usos ${S?.usos ?? 0}`,
    `escudo ${j.jugador.escudoHab} · camuflaje ${j.jugador.camuflaje} · impulso ${j.jugador.impulso} · plasma ${j.jugador.plasma}`,
    `desbloqueos simulados: ${perfilCopia.desbloqueados.join(', ')}`,
    `dibujo medio ${(medias.reduce((a, b) => a + b, 0) / (medias.length || 1)).toFixed(2)} ms · picos ${pintor.medidas?.max ?? 0}`,
  ].join('\n');
}

function bucle(ahora) {
  if (!reproduciendo) return;
  acumulado += Math.min(100, ahora - ultimo); ultimo = ahora;
  let pasos = 0;
  while (acumulado >= 1000 / 60 && pasos < 6) { paso(j, Q); acumulado -= 1000 / 60; pasos++; }
  pintar();
  cuadro = requestAnimationFrame(bucle);
}

$('reiniciar').onclick = () => { reproduciendo = false; cancelAnimationFrame(cuadro); reiniciar(); };
$('paso').onclick = () => { paso(j, Q); pintar(); };
$('play').onclick = () => {
  reproduciendo = !reproduciendo;
  $('play').textContent = reproduciendo ? 'Pausar' : 'Reproducir';
  if (reproduciendo) { ultimo = performance.now(); cuadro = requestAnimationFrame(bucle); } else cancelAnimationFrame(cuadro);
};
$('hab').onclick = () => { paso(j, { ...Q, habilidad: true }); pintar(); };
$('rizo').onclick = () => { paso(j, { ...Q, rizo: true }); pintar(); };
$('premios').onclick = () => { for (const id of ['P', 'E', 'R', 'S', 'M', 'L']) aplicarPremio(j, id); pintar(); };
for (const [k, id] of [['vel', 'vel'], ['cad', 'cad'], ['dan', 'dan'], ['pot', 'pot']]) $(k).oninput = () => { aplicarAjustes(); pintar(); };
for (const b of document.querySelectorAll('[data-estado]')) b.onclick = () => { j.depurarAnim = b.dataset.estado; pintar(); };
for (const b of document.querySelectorAll('[data-desbloqueo]')) b.onclick = () => {
  const ev = b.dataset.desbloqueo === 'campaña'
    ? { tipo: 'campaña', continuaciones: 0, asistencias: 0 }
    : { tipo: 'jefe', id: b.dataset.desbloqueo === 'jefe5' ? 'b01-poseidon' : 'b02-coloso', nivel: b.dataset.desbloqueo === 'jefe5' ? 5 : 10 };
  perfilCopia = aplicarEvento(perfilCopia, ev).perfil; // copia en memoria: jamás localStorage
  pintar();
};
selector.onchange = reiniciar;
reiniciar();
