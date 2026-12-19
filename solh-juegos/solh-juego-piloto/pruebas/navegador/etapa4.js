// Etapa 4: los 6 bombarderos dentro del juego (modo mejorado): vuelo, giros, daño por % de vida, aviso de ataque y destrucción; más una partida.
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie } from '/apps/piloto/piloto/sprites.js';
import { paso, crearJuego } from '/apps/piloto/piloto/mundo.js';
import { BOMBARDEROS, AVISO_ENTRADA } from '/apps/piloto/piloto/bombarderos.js';
import { escena, cargarMascota } from '/pruebas/comun.js';
const mascota = await cargarMascota();
const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const hojas = { lh: await cargarHoja(base('player/lh-classic/')), escolta: await cargarHoja(base('escorts/'), 'escort.png'), cazas: await cargarCazas(base('enemies/fighters/')), bombarderos: await cargarBombarderos(base('enemies/bombers/')), superficie: await cargarSuperficie(base('enemies/')) };
for (const [modelo, animaciones] of Object.entries({ fortress: ['normal', 'dano', 'ataque'], titan: ['normal', 'izquierda', 'derecha', 'dano', 'ataque', 'destruccion'] })) {
  const hojaModelo = hojas.bombarderos[modelo];
  if (animaciones.some(anim => !hojaModelo?.def.animaciones[anim])) throw new Error('Hoja incompleta: ' + modelo);
}
const Q = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };
const estados = ['vuelo', 'giro der.', 'giro izq.', 'daño leve 60%', 'humo 40%', 'crítico 15%', 'aviso ataque', 'destrucción'];
const W = 120, Z = 2, capturas = {}, informe = [];
const hoja = document.createElement('canvas');
hoja.width = estados.length * (W * Z + 6) + 110; hoja.height = 6 * (W * Z + 6) + 24;
const hx = hoja.getContext('2d'); hx.fillStyle = '#222'; hx.fillRect(0, 0, hoja.width, hoja.height); hx.imageSmoothingEnabled = false;
hx.fillStyle = '#fff'; hx.font = '13px sans-serif';
estados.forEach((e, i) => hx.fillText(e, 114 + i * (W * Z + 6), 16));
for (const [fila, tipo] of Object.keys(BOMBARDEROS).entries()) {
  const D = BOMBARDEROS[tipo], nivel = Math.max(D.nivelMin, 4);
  hx.fillStyle = '#fff'; hx.fillText(`${D.id} ${D.nombre}`, 4, 40 + fila * (W * Z + 6)); hx.fillText(D.hoja ? 'hoja' : 'provisorio', 4, 58 + fila * (W * Z + 6));
  for (const [col, estado] of estados.entries()) {
    const c = document.createElement('canvas'); c.width = 480; c.height = 640;
    const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false;
    const pintor = crearPintor(ctx, { mascota, escala: 2, hojas });
    const j = escena(nivel, { pasos: 30, fuego: () => false, potencia: 1, escoltas: 0 });
    j.dios = true; j.enemigos = []; j.balasEnemigas = []; j.mapa.eventos = [{ s: 0, tipo: 'bombardero', x: 120, clase: tipo, lado: 1 }]; j.idxEvento = 0; j.cartelT = 0; j.jugador.x = 40; j.jugador.y = 300;
    for (let i = 0; i < (D.aviso ? AVISO_ENTRADA + 2 : 2); i++) paso(j, Q);
    const e = j.enemigos.find(x => x.tipo === tipo);
    if (!e) { informe.push(`${tipo}: no apareció`); continue; }
    e.x = e.x0 = e.px = 120; e.y = e.py = 130; e.fuegoT = 9999; e.def = { ...e.def, movimiento: { tipo: 'cruce', vy: 0, amplitud: 0, w: 0, permanencia: 1e9, retiro: 0 } }; e.yObjetivo = 0;
    const ver = () => pintor.partida(j, { record: 0, alfa: 1, pasos: 1 });
    const pct = { 'daño leve 60%': 0.6, 'humo 40%': 0.4, 'crítico 15%': 0.15 }[estado];
    if (pct) e.hp = Math.max(1, Math.round(e.hpMax * pct));
    for (let i = 0; i < 40; i++) { paso(j, Q); e.x = 120; e.y = 130; e.px = estado === 'giro der.' ? 119 : estado === 'giro izq.' ? 121 : 120; e.py = 130; if (estado === 'aviso ataque') e.aviso = 6; ver(); }
    if (estado === 'humo 40%') { e.t = 0; ver(); }
    if (estado === 'destrucción') {
      e.hp = 0;
      for (let i = 0; i < 12; i++) { paso(j, Q); ver(); }
    }
    hx.drawImage(c, 240 - W / 2, 260 - W / 2, W, W, 110 + col * (W * Z + 6), 24 + fila * (W * Z + 6), W * Z, W * Z);
    if (estado === 'destrucción') for (let i = 0; i < 40; i++) { paso(j, Q); ver(); }
  }
}
capturas['etapa4-modelos'] = hoja.toDataURL();
// Partida: nivel 18 con piloto invulnerable que dispara, 50 s; capturas cuando hay un bombardero en pantalla.
{
  const c = document.createElement('canvas'); c.width = 480; c.height = 640;
  const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false;
  const pintor = crearPintor(ctx, { mascota, escala: 2, hojas });
  for (const n of [11, 18]) {
    const j = crearJuego({ nivel: n, semilla: 7 }); j.dios = true;
    let hechas = 0;
    for (let i = 0; i < 60 * 70 && hechas < 2; i++) {
      paso(j, { ...Q, fuego: true, izq: i % 240 < 120, der: i % 240 >= 120 });
      pintor.partida(j, { record: 0, alfa: 1, pasos: 1 });
      const b = j.enemigos.find(e => e.def && e.y > 60 && e.y < 200 && (hechas === 0 || e.hp < e.hpMax * 0.5 || e.muriendo));
      if (b && i % 30 === 0) { capturas[`etapa4-partida-n${n}-${hechas + 1}`] = c.toDataURL(); hechas++; i += 300; }
    }
    if (!hechas) informe.push(`nivel ${n}: no se vio ningún bombardero en 70 s`);
  }
}
await fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas, informe: informe.join('\n') || 'ok' }) });
