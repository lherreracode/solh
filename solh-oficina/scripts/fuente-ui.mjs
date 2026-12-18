// Fuente de una ventana de Oficina para las verificaciones de texto: el archivo principal (ui/oficina/hojas.js, documentos.js) y, si
// está dividida, sus secciones (ui/oficina/hojas-secciones/*.js, documentos-secciones/*.js), una detrás de otra.
import { readFileSync, readdirSync, existsSync } from 'node:fs';

export function fuenteUi(archivo) {
  const app = /^(documentos|hojas)\.js$/.exec(archivo)?.[1];
  const ui = new URL(app ? `../solh-${app}/ui/oficina/` : '../ui/oficina/', import.meta.url);
  let texto = readFileSync(new URL(archivo, ui), 'utf8');
  const carpeta = new URL(archivo.replace(/\.js$/, '-secciones/'), ui);
  if (existsSync(carpeta)) for (const f of readdirSync(carpeta).filter(x => x.endsWith('.js')).sort()) texto += '\n' + readFileSync(new URL(f, carpeta), 'utf8');
  return texto;
}
