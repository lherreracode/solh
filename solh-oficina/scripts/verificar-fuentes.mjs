// Compara todas las familias declaradas, incluso si una aparece en un solo motor.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const leer = ruta => readFile(new URL(ruta, import.meta.url), 'utf8');
const rust = await leer('../src/fuentes.rs');
const js = await leer('../solh-documentos/ui/oficina/fuentes-oficina.js');
const { pilaFuente, BASE } = await import('data:text/javascript;base64,' + Buffer.from(js).toString('base64'));
const baseRust = JSON.parse(rust.match(/pub const BASE: &str = (".*");/)[1]);
assert.equal(BASE, baseRust);
assert.equal(pilaFuente('  '), baseRust);

const escritorio = [...js.matchAll(/\['([^']+)',\s*\['([^']+)',\s*'([^']+)'\]\]/g)]
  .map(([, familia, sustituto, generico]) => [familia, sustituto, generico]);
const motor = [];
for (const [, nombres, sustituto, generico] of rust.matchAll(/^\s*((?:"[^"]+"\s*\|\s*)*"[^"]+")\s*=>\s*\("([^"]+)",\s*"([^"]+)"\)/gm)) {
  for (const [, familia] of nombres.matchAll(/"([^"]+)"/g)) motor.push([familia, sustituto, generico]);
}
assert.ok(motor.length && escritorio.length);
assert.deepEqual(escritorio.sort(), motor.sort());
for (const [familia, sustituto, generico] of motor) {
  const nombre = familia.toUpperCase();
  const opciones = [`"${nombre}"`];
  if (familia !== sustituto.toLowerCase()) opciones.push(`"${sustituto}"`);
  opciones.push(generico);
  assert.equal(pilaFuente(' ' + nombre + ' '), opciones.join(','));
}
console.log(`Fuentes verificadas: ${motor.length} familias y pila por omisión.`);
