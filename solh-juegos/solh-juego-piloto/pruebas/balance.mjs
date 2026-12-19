// Balance: juega cada nivel con varios pilotos sin trampas y varias semillas. Reporta muertes, si terminó el nivel, derribos y tiempo.
//   node pruebas/balance.mjs [semillas]      (por omisión 3)
import { jugarNivel, pilotoBasico, pilotoEvasivo, pilotoAvanzado } from './pilotos.js';
const semillas = Number(process.argv[2] ?? 3);
const pilotos = { basico: pilotoBasico, evasivo: pilotoEvasivo, avanzado: pilotoAvanzado };
console.log('nivel | ' + Object.keys(pilotos).map(p => `${p}: termina/muertes/derribos%/seg`).join(' | '));
for (let n = 1; n <= 20; n++) {
  const filas = [];
  for (const [nombre, piloto] of Object.entries(pilotos)) {
    let terminados = 0, muertes = 0, derribos = 0, seg = 0;
    for (let s = 1; s <= semillas; s++) {
      const r = jugarNivel(n, piloto, { semilla: s * 31 + n, max: 30000 });
      if (r.fase === 'completo') terminados++;
      muertes += r.muertes; derribos += r.derribos; seg += r.pasos / 60;
    }
    filas.push(`${terminados}/${semillas} ${(muertes / semillas).toFixed(1)} ${Math.round(derribos / semillas)}% ${Math.round(seg / semillas)}s`);
  }
  console.log(String(n).padStart(5) + ' | ' + filas.join(' | '));
}
