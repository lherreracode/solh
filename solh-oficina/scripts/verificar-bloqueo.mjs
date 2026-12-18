// Convivencia con otras suites (ui/oficina/bloqueo-oficina.js): textos, botones, parámetros del guardado y que Documentos y Hojas lo usan.
import { readFileSync } from 'node:fs';
import { fuenteUi } from './fuente-ui.mjs';
import assert from 'node:assert/strict';
import { BOTONES_BLOQUEO, esBloqueo, paramsGuardar, textoBloqueo } from '../ui/oficina/bloqueo-oficina.js';

assert.equal(textoBloqueo({ programa: 'LibreOffice', detalle: 'lucas en mi-pc, desde 22.11.2026 16:30' }),
  'Está abierto en LibreOffice (lucas en mi-pc, desde 22.11.2026 16:30): guarda una copia o cierra el otro programa antes de guardar encima.');
assert.ok(!textoBloqueo({ programa: 'LibreOffice', detalle: '' }).includes('()'), 'sin detalle no quedan paréntesis vacíos');
assert.ok(esBloqueo({ estado: 423 }) && !esBloqueo({ estado: 409 }) && !esBloqueo(new Error('x')) && !esBloqueo(null));
// por omisión no se fuerza nada: solo con la confirmación del usuario viaja `ignorar_bloqueo`
assert.deepEqual(paramsGuardar('/a.docx', 'v1', false), { ruta: '/a.docx', version: 'v1' });
assert.deepEqual(paramsGuardar('/a.docx', 'v1', undefined), { ruta: '/a.docx', version: 'v1' });
assert.deepEqual(paramsGuardar('/a.docx', 'v1', true), { ruta: '/a.docx', version: 'v1', ignorar_bloqueo: '1' });
// el diálogo ofrece cancelar, guardar encima y la copia (lo recomendado, y no pisa nada)
assert.deepEqual(BOTONES_BLOQUEO.map(b => b.valor), [null, 'forzar', 'copia']);
assert.equal(BOTONES_BLOQUEO.find(b => b.principal).valor, 'copia');

// las dos aplicaciones lo usan y nunca mandan `ignorar_bloqueo` por su cuenta
for (const f of ['documentos.js', 'hojas.js']) {
  const t = fuenteUi(f);
  assert.ok(/from '\.\.?\/bloqueo-oficina\.js'/.test(t), `${f}: falta importar bloqueo-oficina.js`);
  assert.ok(t.includes('paramsGuardar(') && t.includes('esBloqueo(e)') && t.includes('textoBloqueo('), `${f}: debe avisar al abrir y preguntar al guardar`);
  assert.ok(!t.includes('ignorar_bloqueo'), `${f}: ignorar_bloqueo solo lo manda paramsGuardar, tras confirmar`);
  assert.ok(/guardar\(\{ forzar: true \}\)/.test(t), `${f}: guardar encima solo tras la confirmación`);
}
console.log('verificar-bloqueo: correcto');
