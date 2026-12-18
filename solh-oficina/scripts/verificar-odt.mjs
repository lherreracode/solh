// ODT en Documentos (primer tramo de la etapa 3): la interfaz no debe dejar editar los párrafos que el motor marca como solo lectura (`ro`), debe poner la extensión
// correcta a las copias y el shell debe llevar los `.odt` a Documentos. La lógica del formato se prueba en Rust (`src/odt.rs`, `src/oficina.rs`).
import { readFileSync } from 'node:fs';
import { fuenteUi } from './fuente-ui.mjs';
import assert from 'node:assert/strict';

const doc = fuenteUi('documentos.js');
assert.ok(doc.includes("contenteditable: par.ro ? 'false' : par.s ? 'true' : 'plaintext-only'"), 'un párrafo `ro` no puede ser editable');
assert.ok(doc.includes("D.ruta.match(/\\.(docx|odt)$/i)") && doc.includes('(copia)${ext}'), 'la copia de un ODT debe seguir llamándose .odt');
assert.ok(doc.includes("d.formato === 'odt'"), 'al abrir un ODT se avisa qué se puede editar');
// Quién abre un .odt lo declara el manifiesto («atiende»): el shell (pedidos.js) busca el complemento por extensión.
const manifiesto = JSON.parse(readFileSync(new URL('../solh-documentos/manifiesto.json', import.meta.url), 'utf8'));
const atiende = manifiesto.atiende?.['solh:abrir-oficina']?.extensiones ?? [];
assert.ok(['docx', 'odt'].every(e => atiende.includes(e)), 'manifiesto.json: Documentos debe atender los .docx y los .odt');
const shell = '../../solh/profiles/kiosk/shell/';
for (const [archivo, patron] of [['pedidos.js', /h\.extensiones\.includes\(ext\)/], ['archivos-visores.js', /\['docx', 'odt', 'doc', 'xlsx', 'xls', 'ods'\]/]]) {
  try {
    const t = readFileSync(new URL(shell + archivo, import.meta.url), 'utf8');
    assert.ok(patron.test(t), `${archivo}: el shell debe llevar los .odt a Documentos`);
  } catch (e) { if (e.code !== 'ENOENT') throw e; /* proyecto instalado sin el árbol de solh/: no hay shell que revisar */ }
}
console.log('verificar-odt: correcto');
