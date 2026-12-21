// Tema de íconos. Los íconos del shell son <symbol> de un solo sprite (index.html) que todo el escritorio usa con ico(nombre). Para cambiar de tema
// no se tocan los lugares donde se usan: se cambia el contenido de cada <symbol> (a una imagen del tema o a su dibujo propio) y los <use> se repintan solos.
// Tema «macos»: íconos de WhiteSur (GPL v3, ver iconos-macos/LICENCIA.txt) para archivos, carpetas, lugares y aplicaciones. Los glifos de interfaz (flechas,
// wifi, reproducción…) no cambian.

const MACOS = ['carpeta', 'home', 'escritorio', 'descargas', 'papelera', 'archivo', 'texto', 'imagen', 'musica', 'video', 'codigo', 'comprimido',
  'documentos', 'hojas', 'presentacion', 'pdf', 'disk', 'impresora', 'whatsapp', 'teams', 'youtube', 'browser', 'files', 'editor', 'correo', 'outlook',
  'calendario', 'docker', 'settings', 'tienda', 'lugar-documentos', 'lugar-musica', 'lugar-imagen', 'lugar-video', 'lugar-proyectos'];
// Tema «elementary»: íconos de elementary OS (GPL v3, ver iconos-elementary/LICENCIA.txt). No trae marcas como WhatsApp ni Teams: esas quedan como están.
const ELEMENTARY = ['carpeta', 'home', 'escritorio', 'descargas', 'papelera', 'lugar-documentos', 'lugar-musica', 'lugar-imagen', 'lugar-video', 'lugar-proyectos',
  'archivo', 'texto', 'imagen', 'musica', 'video', 'codigo', 'comprimido', 'documentos', 'hojas', 'presentacion', 'pdf', 'disk', 'files', 'editor', 'calculadora',
  'terminal', 'tienda'];
/** Los temas con íconos de otro autor y los nombres de ícono que cambian en cada uno (sus archivos están en `iconos-<tema>/<nombre>.svg`). */
export const TEMAS = { macos: MACOS, elementary: ELEMENTARY };
const TODOS = [...new Set(Object.values(TEMAS).flat())];

// Los lugares (Documentos, Música…) comparten nombre con el tipo de archivo; con su propio nombre pueden ser una carpeta en el tema nuevo.
const LUGARES = { 'lugar-documentos': 'documentos', 'lugar-musica': 'musica', 'lugar-imagen': 'imagen', 'lugar-video': 'video', 'lugar-proyectos': 'codigo' };
const SVG = 'http://www.w3.org/2000/svg';
const originales = new Map();

/** Prepara los lugares con el dibujo de siempre (copia del símbolo del tipo de archivo). Se llama una vez, con el sprite ya en la página. */
export function prepararLugares(doc = globalThis.document) {
  if (!doc?.getElementById) return;
  for (const [lugar, tipo] of Object.entries(LUGARES)) {
    const base = doc.getElementById('i-' + tipo);
    if (!base || doc.getElementById('i-' + lugar)) continue;
    const copia = base.cloneNode(true);
    copia.id = 'i-' + lugar;
    base.after(copia);
  }
}

/** `tema`: 'macos' (WhiteSur) o 'elementary' ponen los íconos de ese tema; cualquier otro valor deja los de SOLH. */
export function aplicarTemaIconos(tema, doc = globalThis.document) {
  if (!doc?.getElementById) return;
  prepararLugares(doc);
  const propios = TEMAS[tema] ?? [];
  for (const nombre of TODOS) {
    const simbolo = doc.getElementById('i-' + nombre);
    if (!simbolo) continue;
    if (!originales.has(nombre)) originales.set(nombre, { vista: simbolo.getAttribute('viewBox'), hijos: [...simbolo.childNodes] });
    const guardado = originales.get(nombre);
    if (propios.includes(nombre)) {
      const imagen = doc.createElementNS(SVG, 'image');
      imagen.setAttribute('href', `iconos-${tema}/${nombre}.svg`);
      imagen.setAttribute('width', '64');
      imagen.setAttribute('height', '64');
      simbolo.setAttribute('viewBox', '0 0 64 64');
      simbolo.replaceChildren(imagen);
    } else {
      if (guardado.vista === null) simbolo.removeAttribute('viewBox'); else simbolo.setAttribute('viewBox', guardado.vista);
      simbolo.replaceChildren(...guardado.hijos);
    }
  }
}
