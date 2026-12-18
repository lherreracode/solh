// Los favoritos se guardan en el almacenamiento local del shell, separado del historial automático del visor.
const CLAVE = 'solh.navegador.favoritos';

export function urlFavorita(texto) {
  if (typeof texto !== 'string') return null;
  try {
    const url = new URL(texto);
    return (url.protocol === 'http:' || url.protocol === 'https:') && !url.username && !url.password ? url.href : null;
  } catch { return null; }
}

/** Favicon as the visor sends it: a small PNG in a data: URL. Anything else is dropped. */
export const iconoValido = icono => typeof icono === 'string' && icono.length <= 22000 && /^data:image\/png;base64,[A-Za-z0-9+/]+={0,2}$/.test(icono);
const conIcono = (favorito, icono) => (iconoValido(icono) ? { ...favorito, icono } : favorito);

export function favoritosDe(almacenamiento) {
  const disco = () => almacenamiento ?? localStorage;
  function listar() {
    try {
      const datos = JSON.parse(disco().getItem(CLAVE) ?? '[]');
      if (!Array.isArray(datos)) return [];
      const unicos = new Map();
      for (const f of datos) {
        const url = urlFavorita(f?.url);
        if (url && !unicos.has(url)) unicos.set(url, conIcono({ url, titulo: typeof f.titulo === 'string' && f.titulo ? f.titulo : url }, f.icono));
      }
      return [...unicos.values()];
    } catch { return []; }
  }
  function guardar(datos) {
    try { disco().setItem(CLAVE, JSON.stringify(datos)); return true; }
    catch { return false; }
  }
  return {
    listar,
    agregar(texto, titulo, icono) {
      const url = urlFavorita(texto);
      if (!url) return false;
      const datos = listar();
      if (datos.some(f => f.url === url)) return true;
      return guardar([conIcono({ url, titulo: (typeof titulo === 'string' && titulo.trim()) || url }, icono), ...datos]);
    },
    // The exact page renews its icon; another page of the same site only fills a missing one (login redirects).
    ponerIcono(texto, icono) {
      const url = urlFavorita(texto);
      if (!url || !iconoValido(icono)) return false;
      const sitio = new URL(url).origin;
      let cambio = false;
      const datos = listar().map(f => {
        const toca = f.url === url ? f.icono !== icono : !f.icono && new URL(f.url).origin === sitio;
        if (!toca) return f;
        cambio = true;
        return { ...f, icono };
      });
      return cambio && guardar(datos);
    },
    quitar(texto) {
      const url = urlFavorita(texto);
      return url !== null && guardar(listar().filter(f => f.url !== url));
    },
  };
}
