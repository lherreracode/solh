// Documentos y Hojas abren la vista previa con `POST /api/oficina/pdf-abrir` y el visor PDF del sistema.
import { readFileSync } from 'node:fs';
import { fuenteUi } from './fuente-ui.mjs';
import assert from 'node:assert/strict';

const leer = f => fuenteUi(f);
for (const f of ['documentos.js', 'hojas.js']) {
  const t = leer(f);
  assert.ok(!/h\('iframe'/.test(t), `${f}: la vista previa se abre con la asociación PDF del sistema`);
  assert.ok(!/urlPdf/.test(t), `${f}: ya no se usa la URL del PDF con token`);
  assert.ok(/import \{ panelVistaPdf \} from '\.\.?\/vista-pdf\.js'/.test(t), `${f}: falta importar el panel de la vista previa`);
  assert.equal((t.match(/panelVistaPdf\(r\.id, (ctx\.)?avisar\)/g) ?? []).length, 1, `${f}: la vista previa debe crear el panel una vez`);
  assert.ok(t.includes('panel.abrir()'), `${f}: la vista previa debe abrirse al mostrarla`);
}
const panel = leer('vista-pdf.js');
assert.ok(panel.includes("'/api/oficina/pdf-abrir'") && panel.includes("params: { id }"), 'el panel solo manda el identificador de la vista previa');
assert.ok(!/ruta|http:|https:|file:/.test(panel.replace(/\/\/.*$/gm, '')), 'el panel no maneja rutas ni direcciones');
console.log('verificar-vista-pdf: correcto');
