import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { TEMAS, aplicarTemaIconos } from '../../profiles/kiosk/shell/iconos-tema.js';

const RAIZ = new URL('../../profiles/kiosk/shell/', import.meta.url);

// Un símbolo de mentira con lo que usa el módulo: atributos, hijos, clonarse y ponerse al lado de otro.
function simbolo(id, vista, hijos) {
  const s = {
    id, atributos: new Map(vista ? [['viewBox', vista]] : []), childNodes: hijos,
    getAttribute(n) { return this.atributos.get(n) ?? null; },
    setAttribute(n, v) { this.atributos.set(n, v); },
    removeAttribute(n) { this.atributos.delete(n); },
    replaceChildren(...n) { this.childNodes = n; },
    cloneNode() { return simbolo(this.id, this.getAttribute('viewBox'), [...this.childNodes]); },
    after(otro) { doc.simbolos.set(otro.id, otro); },
  };
  return s;
}
const doc = {
  simbolos: new Map(),
  getElementById(id) { return this.simbolos.get(id.startsWith('i-') ? id : id) ?? null; },
  createElementNS(_, nombre) { return { nombre, atributos: new Map(), setAttribute(n, v) { this.atributos.set(n, v); } }; },
};
for (const n of ['imagen', 'carpeta', 'musica', 'documentos', 'video', 'codigo']) doc.simbolos.set('i-' + n, simbolo('i-' + n, '0 0 24 24', [`dibujo-${n}`]));

test('cada ícono de cada tema tiene su archivo y la licencia está junto a ellos', () => {
  for (const [tema, nombres] of Object.entries(TEMAS)) {
    assert.match(readFileSync(new URL(`iconos-${tema}/LICENCIA.txt`, RAIZ), 'utf8'), /GPL v3/);
    for (const n of nombres) {
      assert.ok(existsSync(new URL(`iconos-${tema}/${n}.svg`, RAIZ)), `${tema}/${n}`);
      // Son imágenes: nada de scripts ni cargas externas dentro.
      assert.doesNotMatch(readFileSync(new URL(`iconos-${tema}/${n}.svg`, RAIZ), 'utf8'), /<script|onload=|href="https?:/, `${tema}/${n}`);
    }
  }
});

test('el tema macOS cambia el contenido de los símbolos y volver deja el dibujo de siempre', () => {
  aplicarTemaIconos('macos', doc);
  const carpeta = doc.getElementById('i-carpeta');
  assert.equal(carpeta.getAttribute('viewBox'), '0 0 64 64');
  assert.equal(carpeta.childNodes[0].atributos.get('href'), 'iconos-macos/carpeta.svg');
  // Los lugares nacen como copia del tipo de archivo y también cambian a su carpeta propia.
  assert.equal(doc.getElementById('i-lugar-musica').childNodes[0].atributos.get('href'), 'iconos-macos/lugar-musica.svg');
  // Pasar de un tema a otro cambia solo lo que trae el nuevo y deja lo demás como en SOLH.
  doc.simbolos.set('i-whatsapp', simbolo('i-whatsapp', '0 0 24 24', ['dibujo-whatsapp']));
  aplicarTemaIconos('macos', doc);
  assert.equal(doc.getElementById('i-whatsapp').childNodes[0].atributos.get('href'), 'iconos-macos/whatsapp.svg');
  aplicarTemaIconos('elementary', doc);
  assert.equal(carpeta.childNodes[0].atributos.get('href'), 'iconos-elementary/carpeta.svg');
  assert.deepEqual(doc.getElementById('i-whatsapp').childNodes, ['dibujo-whatsapp']);
  aplicarTemaIconos('clasicos', doc);
  assert.equal(carpeta.getAttribute('viewBox'), '0 0 24 24');
  assert.deepEqual(carpeta.childNodes, ['dibujo-carpeta']);
  assert.deepEqual(doc.getElementById('i-lugar-musica').childNodes, ['dibujo-musica']);
  // Un símbolo que no existe no rompe nada.
  assert.doesNotThrow(() => aplicarTemaIconos('macos', { getElementById: () => null }));
});
