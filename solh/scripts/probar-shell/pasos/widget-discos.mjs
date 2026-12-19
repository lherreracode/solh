import assert from 'node:assert/strict';

export default async function ({ evaluar, esperar }) {
  await evaluar(`(() => {
    const fetchOriginal = window.fetch;
    const disco = (montaje, libre, actividad, usb = false) => ({
      montaje, libre, total: 100, ...(usb && { usb, disco_io: { actividad_porcentaje: actividad } }),
    });
    const muestra = { cpu: 12, discos: [
      disco('/', 60), disco('/media/usb-activo', 25, 90, true),
      disco('/media/usb-inactivo', 80, 0, true), disco('/media/usb-sin-datos', 5, null, true),
    ], discos_sin_montar: [
      { nombre: 'sdc', usb: true, disco_io: { actividad_porcentaje: 98 } },
      { nombre: 'sdd', usb: false, disco_io: { actividad_porcentaje: 0 } },
    ], gpus: [
      { origen: 'amdgpu', uso: 20, vram_usada: 70, vram_total: 100 },
      { origen: 'nvidia', uso: 20, vram_usada: 91, vram_total: 100 },
      { origen: 'amdgpu', uso: 20 },
    ], disco_io: { actividad_porcentaje: 89 } };
    window.fetch = (url, ...args) => new URL(url).pathname === '/api/sistema'
      ? Promise.resolve(Response.json(muestra)) : fetchOriginal(url, ...args);
  })()`);

  let filas;
  for (let i = 0; i < 60; i++) {
    filas = await evaluar(`[...document.querySelectorAll('#metricas [data-id^="disco"]:not([hidden])')].map(f => ({
      nombre: f.querySelector('.metrica-etiqueta').textContent,
      valor: f.querySelector('.metrica-valor').textContent,
      ancho: f.querySelector('.metrica-barra').hidden ? null : f.querySelector('.metrica-barra i').style.width,
      niveles: ['valor', 'barra', 'detalle'].map(tipo => f.querySelector('.metrica-' + tipo).dataset.nivel),
      espacio: f.querySelector('.metrica-detalle').textContent,
      etiqueta: f.getAttribute('aria-label'),
    }))`);
    if (filas.some(f => f.nombre === 'USB · usb-sin-datos')) break;
    await esperar(100);
  }
  assert.deepEqual(filas.map(({ valor, ancho }) => [valor, ancho]), [
    ['89 %', '89%'], ['90 %', '90%'], ['0 %', '0%'], ['…', null], ['98 %', '98%'], ['0 %', '0%'],
  ]);
  // todo disco sin montar tiene su fila, sea USB o interno y tenga o no actividad (panel.js, actualizarDiscosSueltos)
  assert.equal(filas[4].nombre, 'USB · sdc');
  assert.equal(filas[4].espacio, 'Sin montar');
  assert.equal(filas[5].nombre, 'Disco · sdd');
  assert.equal(filas[5].espacio, 'Sin montar');
  assert.deepEqual(filas.map(f => f.niveles), [
    ['alto', 'alto', ''], ['critico', 'critico', ''], ['', '', ''], ['', '', 'critico'], ['critico', 'critico', ''], ['', '', ''],
  ]);
  const gpu = await evaluar(`[...document.querySelectorAll('#metricas [data-id^="gpu"]:not([hidden])')]
    .map(f => ['valor', 'detalle'].map(tipo => f.querySelector('.metrica-' + tipo).dataset.nivel))`);
  assert.deepEqual(gpu, [['', 'alto'], ['', 'critico'], ['', '']]);
  for (const [i, libre] of [60, 25, 80, 5].entries()) {
    const espacio = `${libre} B libres · ${100 - libre} B usados · 100 B total`;
    assert.equal(filas[i].espacio, espacio);
    assert.ok(filas[i].etiqueta.includes(espacio), filas[i].etiqueta);
  }
}
