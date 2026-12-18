// Vista previa de Markdown. Seguridad: el HTML crudo se escapa, solo se permiten enlaces http(s), mailto, anclas y rutas
// relativas, y las imágenes solo se cargan desde el propio equipo (el servicio local), nunca de internet.
import { CM } from './editor-cm.js';
import { urlVer } from '../../api.js';

const marked = CM.marked;
const esc = t => String(t).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
let contexto = { base: '/' };

const relativa = href => !/^[a-z][a-z0-9+.-]*:/i.test(href) && !href.startsWith('//');
const segura = href => /^(https?:|mailto:|#)/i.test(href) || relativa(href);
const absoluta = href => new URL(href, 'file://' + contexto.base).pathname;
// Un `%` que no forma un código válido («100%.png») hace fallar `decodeURI`; esa ruta se usa tal cual, sin romper toda la vista previa.
const decodificar = href => { try { return decodeURI(href); } catch { return href; } };

marked.use({
  gfm: true,
  renderer: {
    html({ text }) { return esc(text); },
    link({ href, title, tokens }) {
      const dentro = this.parser.parseInline(tokens);
      if (!segura(href)) return dentro;
      // El enlace no navega: el shell lo atiende (abre archivos locales en el editor).
      return `<a data-href="${esc(href)}"${title ? ` title="${esc(title)}"` : ` title="${esc(href)}"`}>${dentro}</a>`;
    },
    image({ href, title, text }) {
      if (!relativa(href)) return `<span class="md-sin-imagen">[imagen externa: ${esc(text)}]</span>`;
      return `<img src="${esc(urlVer(absoluta(decodificar(href))))}" alt="${esc(text)}"${title ? ` title="${esc(title)}"` : ''}>`;
    },
  },
});

/** Convierte Markdown en HTML seguro. `rutaArchivo` sirve para resolver imágenes y enlaces relativos. */
export function renderizarMarkdown(texto, rutaArchivo) {
  contexto = { base: rutaArchivo.slice(0, rutaArchivo.lastIndexOf('/') + 1) || '/' };
  return marked.parse(texto, { async: false });
}
export const rutaRelativa = (href, rutaArchivo) => { contexto = { base: rutaArchivo.slice(0, rutaArchivo.lastIndexOf('/') + 1) || '/' }; return absoluta(decodificar(href.split('#')[0])); };
export { relativa };
