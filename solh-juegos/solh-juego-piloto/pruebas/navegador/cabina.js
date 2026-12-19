// Prueba de composición: la cabeza de la mascota original (lh-reposo.png) sobre la cabina del cuadro normal, en varias posiciones y tamaños.
import { cargarHoja } from '/apps/piloto/piloto/sprites.js';
import { cargarMascota } from '/pruebas/comun.js';
const hoja = await cargarHoja(new URL('/apps/piloto/piloto/sprites/player/lh-classic/', location.origin));
const m = await cargarMascota();
const Z = 6, variantes = [[32, 27, 9], [32, 28, 10], [32, 29, 11], [32, 26, 8]];
const c = document.createElement('canvas'); c.width = (variantes.length + 1) * (64 * Z + 10) + 10; c.height = 64 * Z + 20;
const x = c.getContext('2d'); x.imageSmoothingEnabled = false; x.fillStyle = '#1d5c96'; x.fillRect(0, 0, c.width, c.height);
x.drawImage(hoja.lienzo('normal', 0), 10, 10, 64 * Z, 64 * Z);
for (const [i, [cx, cy, ancho]] of variantes.entries()) {
  const t = document.createElement('canvas'); t.width = t.height = 64; const tx = t.getContext('2d');
  tx.drawImage(hoja.lienzo('normal', 0), 0, 0);
  tx.imageSmoothingEnabled = true; tx.imageSmoothingQuality = 'high';
  // Cabeza y gorra de la mascota: recorte de lh-reposo.png (256×256), región de la gorra a la boca.
  const alto = Math.round(ancho * 1.05);
  tx.drawImage(m, 78, 8, 108, 112, cx - ancho / 2, cy - alto / 2, ancho, alto);
  x.drawImage(t, 20 + (i + 1) * (64 * Z + 10), 10, 64 * Z, 64 * Z);
}
await fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas: { 'etapa1-cabina-prueba': c.toDataURL() } }) });
