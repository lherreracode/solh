import { crearArte } from '/apps/piloto/piloto/arte.js';
const a = crearArte(2);
const filas = [[...[-2, -1, 0, 1, 2].map(k => a.lh[k])], [a.escolta[-1], a.escolta[0], a.escolta[1], a.caza[0], a.caza[1], a.rojo[0], a.pesado[0], a.pesado[-1]], [a.bombarderoPesado]];
const Z = 4, c = document.createElement('canvas'); c.width = 900; c.height = 760;
const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false; ctx.fillStyle = '#2a6fa8'; ctx.fillRect(0, 0, c.width, c.height);
let y = 10;
for (const fila of filas) { let x = 10, alto = 0; for (const s of fila) { ctx.drawImage(s, x, y, s.width * Z, s.height * Z); x += s.width * Z + 12; alto = Math.max(alto, s.height * Z); } y += alto + 14; }
await fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas: { 'arte-aviones': c.toDataURL() } }) });
