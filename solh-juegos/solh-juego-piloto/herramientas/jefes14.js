// Laboratorio de los cuatro jefes principales (etapa 14). Herramienta SOLO de desarrollo: no se empaqueta ni se abre desde el juego.
//   node pruebas/navegador.mjs servir → http://127.0.0.1:8787/herramientas/jefes14.html
// Permite elegir jefe y semilla, fijar fase/vida/estado, destruir componentes o el núcleo, ver cajas, anclas, patrones, escudo y
// recompensas, avanzar de un paso o reproducir a 60 pasos/s y medir el coste del cuadro. No escribe archivos.
import { crearJuego, paso, golpearJefe } from '/apps/piloto/piloto/mundo.js';
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { JEFES14, ESTADOS_JEFE } from '/apps/piloto/piloto/jefes.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie, cargarPremios, cargarJefes, cargarComponentesJefe } from '/apps/piloto/piloto/sprites.js';
import { PREMIOS } from '/apps/piloto/piloto/premios.js';

const E = 2, Q = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };
const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const mascota = await new Promise(r => { const i = new Image(); i.onload = () => r(i); i.onerror = () => r(null); i.src = '/apps/piloto/piloto/sprites/lh-reposo.png'; });
const hojas = {
  lh: await cargarHoja(base('player/lh-classic/')), escolta: await cargarHoja(base('escorts/'), 'escort.png'),
  cazas: await cargarCazas(base('enemies/fighters/')), bombarderos: await cargarBombarderos(base('enemies/bombers/')),
  superficie: await cargarSuperficie(base('enemies/')), efectos: await cargarHoja(base('effects/'), 'explosions/small.png'),
  premios: await cargarPremios(base('powerups/'), PREMIOS),
  jefes14: await cargarJefes(base('bosses/')),
  componentesJefe: await cargarComponentesJefe(base('bosses/')),
};
const lienzo = document.getElementById('pantalla'), ctx = lienzo.getContext('2d');
ctx.imageSmoothingEnabled = false;
const pintor = crearPintor(ctx, { mascota, escala: E, hojas, perfil: 'alto', medir: true });
const $ = id => document.getElementById(id);
const selector = $('id');
for (const def of Object.values(JEFES14)) {
  const op = document.createElement('option'); op.value = def.id; op.textContent = `${def.id} · ${def.nombre} (nivel ${def.nivel})`; selector.append(op);
}

let j = null, reproduciendo = false, ultimo = 0, acumulado = 0, medicion = null;

function reiniciar() {
  const def = JEFES14[selector.value];
  j = crearJuego({ nivel: def.nivel, semilla: Number($('semilla').value) || 14, jefes: true });
  j.mapa.eventos = []; j.pendientes = []; j.scroll = j.mapa.largo; j.cartelT = 0; j.dios = true;
  for (let i = 0; i < 300 && !j.jefe; i++) paso(j, Q);
  while (j.jefe && !['combate', 'transicionFase', 'transformacion'].includes(j.jefe.estado)) paso(j, Q);
  aplicarVida();
  pintar();
}

function aplicarVida() {
  if (!j?.jefe) return;
  const b = j.jefe, p = Number($('vida').value) / 100;
  b.hp = Math.round(b.hpMax * p);
  b.hpNucleo = Math.max(0, b.hp - b.componentes.reduce((a, c) => a + Math.max(0, c.hp), 0));
}

function caja(x, y, w, h, color) {
  ctx.strokeStyle = color; ctx.lineWidth = 1 / E; ctx.strokeRect(Math.round(x - w / 2) + 0.5 / E, Math.round(y - h / 2) + 0.5 / E, w, h);
}

function depurar() {
  if (!j?.jefe) return;
  const b = j.jefe, def = b.def14;
  ctx.save(); ctx.setTransform(E, 0, 0, E, 0, 0);
  if ($('componentes').checked) for (const c of b.componentes) if (c.visible) caja(b.x + c.dx, b.y + c.dy, c.w, c.h, c.hp > 0 ? '#46f0a0' : '#ff5a5a');
  if ($('hitboxes').checked) {
    caja(b.x, b.y, b.w, b.h, '#ffd84a');
    caja(j.jugador.x, j.jugador.y, 4, 4, '#00ccff');
    for (const pr of j.balasEnemigas) { const d = (pr.def ?? { caja: { w: 3, h: 3 } }).caja ?? { w: 3, h: 3 }; caja(pr.x, pr.y, d.w, d.h, '#ff5ad8'); }
  }
  if ($('anclas').checked) {
    ctx.strokeStyle = '#5ad8ff'; ctx.lineWidth = 1 / E;
    for (const [nombre, [dx, dy]] of Object.entries(def.anclas ?? {})) {
      const x = b.x + dx, y = b.y + dy;
      ctx.beginPath(); ctx.moveTo(x - 3, y); ctx.lineTo(x + 3, y); ctx.moveTo(x, y - 3); ctx.lineTo(x, y + 3); ctx.stroke();
      ctx.fillStyle = '#d8f4ff'; ctx.font = '6px sans-serif'; ctx.fillText(nombre, x + 4, y - 3);
    }
  }
  if ($('escudo').checked) for (const p of def.puntosDebiles ?? []) {
    if (b.fase < p.desdeFase || b.fase > p.hastaFase) continue;
    caja(b.x + p.dx, b.y + p.dy, p.w, p.h, '#ffbd3a');
  }
  ctx.fillStyle = '#ffffff'; ctx.font = '8px monospace';
  if ($('patrones').checked) {
    const fase = def.fases[Math.min(b.fase, def.fases.length - 1)];
    ctx.fillText(`estado ${b.estado} · fase ${b.fase + 1}/${def.fases.length} · ${fase.nombre} · ${fase.patrones[b.ciclo % fase.patrones.length]} · aviso ${b.aviso}`, 4, 34);
  }
  if ($('escudo').checked && b.escudo) ctx.fillText(`escudo ${b.escudo.activo ? 'activo' : 'cerrado'} ${b.escudo.hp}/${b.escudo.hpMax} · rotos ${b.escudo.rotos} · t ${b.escudo.t}`, 4, 44);
  if ($('recompensas').checked) ctx.fillText(`premio ${def.recompensas.premio} · puntos ${def.recompensas.puntos} · únicos ${[...j.recompensas14].join(',') || '-'}`, 4, 54);
  ctx.fillStyle = '#9aa3b6'; ctx.fillText(`semilla ${$('semilla').value} · balas ${j.balasEnemigas.length}`, 4, 64);
  ctx.restore();
}

function pintar() {
  pintor.partida(j, { alfa: 1, pasos: 0 });
  depurar();
  medicion = pintor.medidas;
  const b = j?.jefe, def = b?.def14;
  const fase = def?.fases[Math.min(b?.fase ?? 0, (def?.fases.length ?? 1) - 1)];
  $('estado').textContent = [
    `id: ${def?.id ?? '-'}  estado: ${b?.estado ?? '-'}  fase: ${b ? b.fase + 1 : '-'}/${def?.fases.length ?? '-'}  ciclo ${b?.ciclo ?? '-'}`,
    `vida: ${b?.hp ?? 0}/${b?.hpMax ?? 0}  núcleo: ${Math.max(0, b?.hpNucleo ?? 0)}  transformado: ${b?.transformado ?? '-'}`,
    `componentes: ${b?.componentes.map(c => `${c.id}=${c.hp}/${c.blindaje}${c.visible ? '' : ' (oculto)'}`).join(', ') ?? '-'}`,
    `patrones: ${fase?.patrones.join(' → ') ?? '-'}  cadencia ${fase?.cadencia ?? '-'}  aviso ${def?.aviso ?? '-'}`,
    `escudo: ${JSON.stringify(def?.escudo ?? null)}  actual ${JSON.stringify(b?.escudo ?? null)}`,
    `movimiento: ${def?.movimiento ?? '-'}  anclas: ${JSON.stringify(def?.anclas ?? {})}`,
    `recompensa: ${JSON.stringify(def?.recompensas ?? {})}  dada: ${[...(j?.recompensas14 ?? [])].join(',') || 'no'}`,
    `eventos: ${j?.eventos.join(', ') || '-'}`,
    `estados posibles: ${ESTADOS_JEFE.join(' · ')}`,
    `dibujo ms (-prom/p95): ${medicion ? medicion.partida?.toFixed?.(2) ?? JSON.stringify(medicion).slice(0, 90) : '-'}`,
  ].join('\n');
}

function avanzar(n = 1) { for (let i = 0; i < n && j; i++) paso(j, Q); pintar(); }

selector.onchange = reiniciar;
$('reiniciar').onclick = reiniciar;
$('semilla').onchange = reiniciar;
$('vida').oninput = () => { aplicarVida(); pintar(); };
$('paso').onclick = () => avanzar(1);
$('play').onclick = () => { reproduciendo = !reproduciendo; $('play').textContent = reproduciendo ? 'Pausa' : 'Reproducir'; ultimo = performance.now(); acumulado = 0; if (reproduciendo) requestAnimationFrame(bucle); };
$('matarComponente').onclick = () => { const c = j.jefe?.componentes.find(c => c.visible && c.hp > 0); if (c) golpearJefe(j, { x: j.jefe.x + c.dx, y: j.jefe.y + c.dy, w: 1, h: 1 }, c.hp + c.blindaje); pintar(); };
$('matarNucleo').onclick = () => { const b = j.jefe; if (b) golpearJefe(j, { x: b.x + b.w / 2 - 1, y: b.y + b.h / 2 - 1, w: 1, h: 1 }, b.hpNucleo + 100); pintar(); };
for (const boton of document.querySelectorAll('[data-fase]')) boton.onclick = () => {
  const def = JEFES14[selector.value], n = Math.min(Number(boton.dataset.fase), def.fases.length - 1);
  const hasta = def.fases[n].hasta;
  const fraccion = n === 0 ? Math.min(0.99, hasta + 0.05) : Math.max(0.01, hasta + 0.01);
  const b = j.jefe;
  b.hp = Math.round(b.hpMax * fraccion);
  b.hpNucleo = Math.max(0, b.hp - b.componentes.reduce((a, c) => a + Math.max(0, c.hp), 0));
  for (const c of b.componentes) c.visible = (c.apareceEnFase ?? 0) <= n;
  b.fase = n;
  $('vida').value = Math.round(fraccion * 100);
  pintar();
};
for (const boton of document.querySelectorAll('[data-estado]')) boton.onclick = () => { if (j?.jefe) { j.jefe.estado = boton.dataset.estado; j.jefe.estadoT = 0; pintar(); } };
for (const id of ['hitboxes', 'anclas', 'patrones', 'componentes', 'escudo', 'recompensas']) $(id).onchange = pintar;

function bucle(ahora) {
  if (!reproduciendo) return;
  acumulado += Math.min(250, ahora - ultimo); ultimo = ahora;
  while (j && acumulado >= 1000 / 60) { paso(j, Q); acumulado -= 1000 / 60; }
  pintar();
  requestAnimationFrame(bucle);
}

reiniciar();
