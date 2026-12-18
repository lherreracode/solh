// Prueba del dibujo de gráficos de Hojas (graficos-hoja.js) con Node: escalas, cantidad de marcas por tipo, escape de texto y casos vacíos.
import assert from 'node:assert/strict';
import { escala, escapar, svgGrafico } from '../solh-hojas/ui/oficina/graficos-hoja.js';

const cuenta = (svg, etiqueta) => (svg.match(new RegExp(`<${etiqueta}[ >]`, 'g')) ?? []).length;
const serie = (nombre, val, cat = val.map((_, i) => 'c' + (i + 1))) => ({ nombre, cat, val });

// escalas: siempre incluyen el cero, el rango cubre los datos y hay entre 3 y 8 marcas
for (const [a, b] of [[0, 7], [0, 135900], [-3, 12], [5, 5], [0, 0], [0.001, 0.009], [-1e6, 2e6], [0, 1]]) {
  const e = escala(a, b);
  assert.ok(e.min <= Math.min(0, a) && e.max >= Math.max(0, b), `cubre ${a}..${b}: ${JSON.stringify(e)}`);
  assert.ok(e.marcas.length >= 3 && e.marcas.length <= 8, `marcas ${a}..${b}: ${e.marcas.length}`);
  assert.equal(e.marcas[0], e.min); assert.equal(e.marcas.at(-1), e.max);
}
assert.deepEqual(escala(0, 135900).marcas, [0, 50000, 100000, 150000]);

// columnas: una barra por valor no vacío (más el fondo)
const col = svgGrafico({ tipo: 'columnas', titulo: 'Ventas & "más"', series: [serie('A', [1, 2, null, 4]), serie('B', [4, 3, 2, 1])] }, 400, 260);
assert.equal(cuenta(col, 'rect') - 1 - 2 /* leyenda */, 7);
assert.ok(col.includes('Ventas &amp; &quot;más&quot;') && !col.includes('Ventas & "'), 'el título se escapa');
assert.ok(!/NaN|undefined|Infinity/.test(col), 'sin valores inválidos');
// barras: horizontales
const bar = svgGrafico({ tipo: 'barras', titulo: '', series: [serie('A', [3, -2, 5])] }, 360, 220);
assert.equal(cuenta(bar, 'rect') - 1, 3); assert.ok(!/NaN|undefined/.test(bar));
// líneas: un punto por valor y la línea se corta en los huecos
const lin = svgGrafico({ tipo: 'lineas', titulo: 't', series: [serie('A', [1, 2, null, 4, 5, 6])] }, 400, 240);
assert.equal(cuenta(lin, 'circle'), 5); assert.equal(cuenta(lin, 'polyline'), 2);
// torta: un sector por valor positivo; un solo sector es un círculo entero
const tor = svgGrafico({ tipo: 'torta', titulo: 'x', series: [serie('A', [10, 0, 30, null, 60], ['a', 'b', 'c', 'd', 'e'])] }, 300, 260);
assert.equal(cuenta(tor, 'path'), 3); assert.ok(tor.includes('60 %') && tor.includes('10 %'));
assert.equal(cuenta(svgGrafico({ tipo: 'torta', titulo: '', series: [serie('A', [5])] }, 300, 260), 'circle'), 1);
// sin datos, tipo desconocido o área diminuta: aviso en vez de un dibujo roto
for (const g of [{ tipo: 'columnas', titulo: '', series: [] }, { tipo: 'torta', titulo: '', series: [serie('A', [0, 0])] }, { tipo: 'otro', titulo: '', series: [] }, { tipo: 'lineas', titulo: '', series: [serie('A', [null, null])] }]) {
  const s = svgGrafico(g, 300, 200);
  assert.ok(s.includes('<text') && !/NaN|undefined/.test(s), JSON.stringify(g));
}
assert.ok(svgGrafico({ tipo: 'columnas', titulo: '', series: [serie('A', [1, 2])] }, 5, 5).includes('viewBox="0 0 60 50"'), 'tamaño mínimo');
assert.equal(escapar(`<a href="x">&'</a>`), '&lt;a href=&quot;x&quot;&gt;&amp;&#39;&lt;/a&gt;');
// muchos puntos: no explota ni se vuelve ilegible
const muchos = Array.from({ length: 500 }, (_, i) => Math.sin(i / 10) * 100);
assert.ok(!/NaN|undefined/.test(svgGrafico({ tipo: 'lineas', titulo: '', series: [serie('A', muchos)] }, 500, 300)));
console.log('gráficos de hojas: ok');
