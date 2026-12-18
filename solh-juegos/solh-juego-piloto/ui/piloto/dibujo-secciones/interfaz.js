// Dibujo — explosiones clásicas, marcador y carteles.
// Lo que esta sección necesita de la ventana (estado, nodos y lo que definen las otras secciones) llega en `CTXP`.
import { hudDe } from '../aviones.js';
import { ALTO, ANCHO } from '../constantes.js';
import { ceros, circulo, hash } from '../dibujo.js';
import { texto } from '../pixel.js';

export function crearInterfaz(CTXP) {
  // ---------------------------------------------------------------- efectos clásicos

  function explosionClasica(x) {
    const k = x.t / x.max, r = Math.max(1, Math.round((x.grande ? 16 : 8) * Math.sin(Math.min(1, k * 1.4) * Math.PI / 2)));
    const colores = ['#ffffff', '#fff3a0', '#ffb030', '#e5483b', '#6b2a1c'];
    circulo(CTXP.ctx, x.x, x.y, r, colores[Math.min(4, Math.floor(k * 5))]);
    if (k < 0.6) circulo(CTXP.ctx, x.x, x.y, Math.max(1, Math.floor(r / 2)), '#fff8d0');
    for (let i = 0; i < (x.grande ? 8 : 5); i++) {
      const an = hash(i, Math.round(x.x * 7 + x.y)) * Math.PI * 2, d = r + k * 10;
      CTXP.ctx.fillStyle = colores[Math.min(4, 1 + Math.floor(k * 4))];
      CTXP.ctx.fillRect(Math.round(x.x + Math.cos(an) * d), Math.round(x.y + Math.sin(an) * d), 2, 2);
    }
  }

  // ---------------------------------------------------------------- HUD y carteles

  function hud(j, record) {
    CTXP.ctx.fillStyle = 'rgba(0,0,0,0.45)';
    CTXP.ctx.fillRect(0, 0, ANCHO, 9);
    texto(CTXP.ctx, ceros(j.puntos, 7), 3, 2, '#fff');
    texto(CTXP.ctx, 'NIVEL ' + ceros(j.nivel, 2), ANCHO / 2, 2, '#f7c51e', { alinear: 'centro' });
    texto(CTXP.ctx, 'REC ' + ceros(Math.max(record, j.puntos), 7), ANCHO - 3, 2, '#9fd0ff', { alinear: 'der' });
    if (CTXP.mejorado) {
      CTXP.ctx.fillStyle = 'rgba(8,13,22,0.88)';
      CTXP.ctx.fillRect(0, ALTO - 14, ANCHO, 14);
    }
    for (let i = 0; i < Math.min(6, j.vidas); i++) if (CTXP.mascota) CTXP.ctx.drawImage(CTXP.mascota, 80, 0, 100, 112, 3 + i * 11, ALTO - 13, 10, 11);
    texto(CTXP.ctx, 'R×' + j.rizos, ANCHO / 2, ALTO - 9, '#3cbf6a', { alinear: 'centro' });
    for (let i = 0; i < 4; i++) { CTXP.ctx.fillStyle = i < j.potencia ? '#e5483b' : 'rgba(255,255,255,0.25)'; CTXP.ctx.fillRect(ANCHO - 26 + i * 6, ALTO - 9, 5, 5); }
    // Etapa 15: HUD discreto de la aeronave (nombre, habilidad, recarga, duración y escudo). Classic no muestra nada nuevo.
    const I = hudDe(j);
    if (I) {
      texto(CTXP.ctx, I.nombre.split(' ').at(-1).toUpperCase(), 3, ALTO - 30, I.lista ? '#39bdf8' : '#e9b83e');
      const w = 44, y = ALTO - 24;
      CTXP.ctx.fillStyle = 'rgba(0,0,0,0.5)'; CTXP.ctx.fillRect(3, y, w, 3);
      CTXP.ctx.fillStyle = I.activa ? '#e9b83e' : I.lista ? '#39bdf8' : '#35465a';
      const fraccion = I.activa ? I.activa / I.duracion : I.lista ? 1 : 1 - I.recarga / I.recargaTotal;
      CTXP.ctx.fillRect(3, y, Math.round(w * Math.max(0, Math.min(1, fraccion))), 3);
      if (I.escudo) texto(CTXP.ctx, 'ESC', 50, y - 1, '#8fe8ff');
      if (I.camuflaje) texto(CTXP.ctx, 'CAM', 50, y - 1, '#c08cff');
    }
    const barraJefe = j.jefe && !((j.jefe.muriendo || j.jefe.estado === 'eliminacion') && !j.jefe.def13 && !j.jefe.def14);
    if (barraJefe) {
      CTXP.ctx.fillStyle = 'rgba(0,0,0,0.5)'; CTXP.ctx.fillRect(40, 12, ANCHO - 80, 4);
      CTXP.ctx.fillStyle = j.jefe.clase === 'minijefe' ? '#ff9a2a' : '#e5483b'; CTXP.ctx.fillRect(41, 13, Math.round((ANCHO - 82) * (j.jefe.hp / j.jefe.hpMax)), 2);
      if (j.jefe.nombre) texto(CTXP.ctx, j.jefe.nombre, ANCHO / 2, 18, '#ffd7a0', { alinear: 'centro' });
      if (j.jefe.def14) {
        const e = j.jefe.escudo;
        if (e?.hp > 0) { CTXP.ctx.fillStyle = '#8fe8ff'; CTXP.ctx.fillRect(41, 17, Math.round((ANCHO - 82) * (e.hp / (e.hpMax || 1))), 1); }
        if (j.jefe.aviso) texto(CTXP.ctx, '¡AVISO!', ANCHO / 2, 25, '#ff5a3a', { alinear: 'centro' });
      }
    }
  }

  function cartel(lineas) {
    const alto = lineas.reduce((ac, l) => ac + (l.esc ?? 1) * 5 + 6, 10);
    let y = Math.round(ALTO / 2 - alto / 2);
    CTXP.ctx.fillStyle = 'rgba(8, 14, 30, 0.72)';
    CTXP.ctx.fillRect(16, y, ANCHO - 32, alto);
    CTXP.ctx.fillStyle = '#f7c51e';
    CTXP.ctx.fillRect(16, y, ANCHO - 32, 1); CTXP.ctx.fillRect(16, y + alto - 1, ANCHO - 32, 1);
    y += 8;
    for (const l of lineas) {
      texto(CTXP.ctx, l.texto, ANCHO / 2, y, l.color ?? '#fff', { esc: l.esc ?? 1, alinear: 'centro' });
      y += (l.esc ?? 1) * 5 + 6;
    }
  }

  return { cartel, explosionClasica, hud };
}
