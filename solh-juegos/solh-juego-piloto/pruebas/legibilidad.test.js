import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ALTO, ANCHO } from '../ui/piloto/constantes.js';
import { crearEscenarios } from '../ui/piloto/escenarios.js';
import { crearInterfaz } from '../ui/piloto/dibujo-secciones/interfaz.js';

test('el nivel 1 no pinta los barcos de la ilustración en el campo de combate', () => {
  const ilustracion = { width: 480, height: 640 };
  const imagenes = [];
  const rellenos = [];
  const ctx = {
    drawImage(img) { imagenes.push(img); },
    createLinearGradient() { return { addColorStop() {} }; },
    fillRect(...rect) { rellenos.push(rect); },
  };
  const pintor = crearEscenarios({
    ctx, E: 2, hojas: { fondos: { 1: ilustracion } }, capas: { nubes: false },
  });
  assert.equal(pintor.fondo({ n: 1 }, 0, 0), true);
  assert.ok(!imagenes.includes(ilustracion));
  assert.deepEqual(rellenos[0], [0, 0, ANCHO * 2, ALTO * 2]);
});

test('el HUD mejorado protege los indicadores inferiores sin cambiar el clásico', () => {
  for (const mejorado of [false, true]) {
    const rectangulos = [];
    const ctx = {
      fillRect(x, y, w, h) { rectangulos.push([x, y, w, h, this.fillStyle]); },
    };
    crearInterfaz({ ctx, mejorado }).hud({ puntos: 0, nivel: 1, vidas: 3, rizos: 3, potencia: 1 }, 0);
    const inferior = rectangulos.filter(([, y]) => y >= ALTO - 14);
    const placa = [0, ALTO - 14, ANCHO, 14, 'rgba(8,13,22,0.88)'];
    if (mejorado) assert.deepEqual(inferior[0], placa);
    else assert.ok(!inferior.some(([, , ancho]) => ancho === ANCHO));
  }
});
