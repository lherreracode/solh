// Series del controlador de relleno (ui/oficina/serie-relleno.js): progresiones, tendencia lineal, hacia atrás, ruido de coma flotante y casos que no son serie.
import assert from 'node:assert/strict';
import { extender, serieNumerica, textoDeNumero } from '../solh-hojas/ui/oficina/serie-relleno.js';

const n = v => ({ t: 'n', v });
const cercano = (a, b) => assert.ok(a.length === b.length && a.every((x, i) => Math.abs(x - b[i]) < 1e-9), `${JSON.stringify(a)} ≠ ${JSON.stringify(b)}`);

// serie: dos o más números sin fórmula
assert.deepEqual(serieNumerica([n(1), n(2)]), [1, 2]);
assert.equal(serieNumerica([n(1)]), null, 'una sola celda se copia');
assert.equal(serieNumerica([]), null);
assert.equal(serieNumerica(undefined), null);
assert.equal(serieNumerica([n(1), { t: 's', v: 'a' }]), null, 'con texto no hay serie');
assert.equal(serieNumerica([n(1), { t: 'n', v: 2, formula: 'A1+1' }]), null, 'con fórmula no hay serie: se repite la fórmula desplazada');
assert.equal(serieNumerica([n(1), undefined]), null, 'una celda vacía rompe la serie');
assert.equal(serieNumerica([n(1), { t: 'n', v: NaN }]), null);

// progresiones aritméticas hacia delante y hacia atrás
cercano(extender([1, 2], 3, 1), [3, 4, 5]);
cercano(extender([1, 3], 3, 1), [5, 7, 9]);
cercano(extender([10, 8], 3, 1), [6, 4, 2]);
cercano(extender([3, 4], 4, -1), [2, 1, 0, -1]);
cercano(extender([5, 5, 5], 2, 1), [5, 5]);
// sin ruido de coma flotante
assert.deepEqual(extender([0.1, 0.2], 3, 1), [0.3, 0.4, 0.5]);
assert.deepEqual(extender([0.5, 1], 2, 1), [1.5, 2]);
// tendencia lineal (mínimos cuadrados) cuando los pasos no son iguales: 1, 2, 4 en x = 0, 1, 2 → pendiente 1,5 y ordenada 5/6; x = 3 → 16/3 y x = 4 → 41/6
cercano(extender([1, 2, 4], 2, 1), [16 / 3, 41 / 6]);
// y hacia atrás sobre la misma recta: x = -1 → -2/3
cercano(extender([1, 2, 4], 1, -1), [-2 / 3]);
// el cero no sale como «-0»
assert.ok(Object.is(extender([2, 1], 1, 1)[0], 0), 'cero, no -0');
// resultados que no se pueden escribir como un número normal: no hay serie
assert.equal(extender([1e14, 5e14], 3, 1), null, 'enorme (el segundo paso ya pasa de 1e15)');
assert.equal(extender([1e-7, 2e-7], 2, 1), null, 'diminuto');
// texto que se escribe en la celda: coma decimal
assert.equal(textoDeNumero(1.5), '1,5');
assert.equal(textoDeNumero(-3), '-3');
assert.equal(textoDeNumero(0.3), '0,3');
console.log('verificar-serie-relleno: correcto');
