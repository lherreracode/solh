// Analiza una lámina: tamaño, transparencia real y colores del fondo (muestras en una grilla gruesa).
const archivo = new URLSearchParams(location.search).get('img') ?? 'originales/etapa1-lh-classic.png';
const img = await new Promise((r, e) => { const i = new Image(); i.onload = () => r(i); i.onerror = e; i.src = '/recursos/' + archivo; });
const c = document.createElement('canvas'); c.width = img.width; c.height = img.height;
const ctx = c.getContext('2d'); ctx.drawImage(img, 0, 0);
const d = ctx.getImageData(0, 0, c.width, c.height).data;
let transparentes = 0, semi = 0;
for (let i = 3; i < d.length; i += 4) { if (d[i] === 0) transparentes++; else if (d[i] < 255) semi++; }
const muestra = (x, y) => { const i = (y * c.width + x) * 4; return `#${[d[i], d[i + 1], d[i + 2]].map(v => v.toString(16).padStart(2, '0')).join('')}`; };
const filas = [];
for (let y = 10; y < c.height; y += 100) filas.push(String(y).padStart(4) + ': ' + Array.from({ length: 16 }, (_, k) => muestra(10 + k * 96, y)).join(' '));
const hist = new Array(11).fill(0);
for (let i = 3; i < d.length; i += 4) hist[Math.min(10, Math.floor(d[i] / 25.6))]++;
// Franjas horizontales con píxeles casi opacos (alfa ≥ 230): dónde hay sprites.
const opacoFila = [];
for (let y = 0; y < c.height; y++) { let n = 0; for (let x = 0; x < c.width; x++) if (d[(y * c.width + x) * 4 + 3] >= 230) n++; opacoFila.push(n); }
const franjas = []; let ini = -1;
for (let y = 0; y <= c.height; y++) { const hay = y < c.height && opacoFila[y] > 3; if (hay && ini < 0) ini = y; if (!hay && ini >= 0) { if (y - ini > 6) franjas.push(`${ini}-${y - 1}`); ini = -1; } }
const informe = `histograma de alfa (deciles 0…255): ${hist.join(' ')}\nfranjas con píxeles opacos (y): ${franjas.join(', ')}\n` + `${archivo}: ${c.width}×${c.height}, píxeles transparentes ${transparentes}, semitransparentes ${semi} de ${c.width * c.height}\nfondo (muestras cada 96×100 px):\n${filas.join('\n')}`;
await fetch('/fin', { method: 'POST', body: JSON.stringify({ informe }) });
