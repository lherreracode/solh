// Genera ui/vendor/ con esbuild: un módulo principal (cm.js) y un archivo por lenguaje.
import { build } from 'esbuild';
import { rmSync, readdirSync, statSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const aqui = path.dirname(fileURLToPath(import.meta.url));
const salida = path.resolve(aqui, '../../profiles/kiosk/shell/apps/editor/vendor');
rmSync(salida, { recursive: true, force: true });
await build({
  entryPoints: { cm: path.join(aqui, 'entrada.js') },
  outdir: salida, bundle: true, splitting: true, format: 'esm', minify: true, target: 'es2022',
  legalComments: 'none', logLevel: 'info', chunkNames: 'l-[hash]',
});
const archivos = readdirSync(salida);
const total = archivos.reduce((s, f) => s + statSync(path.join(salida, f)).size, 0);
console.log(`${archivos.length} archivos, ${(total / 1024).toFixed(0)} KB en total`);
