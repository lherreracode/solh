// Los favoritos se guardan en el almacenamiento local del shell, separado del historial automático del visor.
const CLAVE = 'solh.navegador.favoritos';
// Las carpetas van aparte: pueden estar vacías y tienen un orden propio.
const CLAVE_CARPETAS = 'solh.navegador.favoritos.carpetas';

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

/** Nombre de carpeta: texto sin espacios de más, de hasta 40 caracteres. Vacío (o no texto) es «sin carpeta». */
export const nombreCarpeta = texto => (typeof texto === 'string' ? texto.replace(/\s+/g, ' ').trim().slice(0, 40) : '');
const conCarpeta = (favorito, carpeta) => (nombreCarpeta(carpeta) ? { ...favorito, carpeta: nombreCarpeta(carpeta) } : favorito);

export function favoritosDe(almacenamiento) {
  const disco = () => almacenamiento ?? localStorage;
  function listar() {
    try {
      const datos = JSON.parse(disco().getItem(CLAVE) ?? '[]');
      if (!Array.isArray(datos)) return [];
      const unicos = new Map();
      for (const f of datos) {
        const url = urlFavorita(f?.url);
        if (url && !unicos.has(url)) unicos.set(url, conCarpeta(conIcono({ url, titulo: typeof f.titulo === 'string' && f.titulo ? f.titulo : url }, f.icono), f.carpeta));
      }
      return [...unicos.values()];
    } catch { return []; }
  }
  function escribir(clave, datos) {
    try { disco().setItem(clave, JSON.stringify(datos)); return true; }
    catch { return false; }
  }
  const guardar = datos => escribir(CLAVE, datos);
  // Las guardadas, en su orden; las que solo figuran en un favorito (datos anteriores) van al final, alfabéticas.
  function carpetas() {
    let guardadas = [];
    try {
      const datos = JSON.parse(disco().getItem(CLAVE_CARPETAS) ?? '[]');
      if (Array.isArray(datos)) guardadas = datos.map(nombreCarpeta).filter(Boolean);
    } catch { /* lista dañada: quedan las de los favoritos */ }
    const usadas = listar().map(f => f.carpeta).filter(Boolean).sort((a, b) => a.localeCompare(b, 'es'));
    return [...new Set([...guardadas, ...usadas])];
  }
  const guardarCarpetas = nombres => escribir(CLAVE_CARPETAS, nombres);
  const sinCarpeta = ({ carpeta: _anterior, ...favorito }) => favorito;
  /** Cambia un favorito de carpeta («» es ninguna) y, si se indica otro, lo deja antes o después de él; si no, al final. */
  function mover(texto, carpeta, destino = null, despues = false) {
    const url = urlFavorita(texto);
    const datos = listar();
    const desde = datos.findIndex(f => f.url === url);
    if (desde < 0) return false;
    if (destino === url) return true;
    const nombre = nombreCarpeta(carpeta);
    // Se fija la lista antes de mover: la carpeta de origen se conserva aunque quede vacía.
    const nombres = carpetas();
    if (!guardarCarpetas(nombre && !nombres.includes(nombre) ? [...nombres, nombre] : nombres)) return false;
    const [favorito] = datos.splice(desde, 1);
    const hasta = datos.findIndex(f => f.url === destino);
    datos.splice(hasta < 0 ? datos.length : hasta + Number(despues), 0, conCarpeta(sinCarpeta(favorito), nombre));
    return guardar(datos);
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
    carpetas,
    mover,
    crearCarpeta(texto) {
      const nombre = nombreCarpeta(texto);
      const nombres = carpetas();
      return Boolean(nombre) && (nombres.includes(nombre) || guardarCarpetas([...nombres, nombre]));
    },
    moverCarpeta(nombre, destino, despues = false) {
      const nombres = carpetas();
      if (!nombres.includes(nombre) || !nombres.includes(destino)) return false;
      if (nombre === destino) return true;
      const resto = nombres.filter(n => n !== nombre);
      resto.splice(resto.indexOf(destino) + Number(despues), 0, nombre);
      return guardarCarpetas(resto);
    },
    /** Borra la carpeta; sus favoritos no se pierden, quedan sueltos. */
    quitarCarpeta(nombre) {
      const nombres = carpetas();
      return guardar(listar().map(f => (f.carpeta === nombre ? sinCarpeta(f) : f))) && guardarCarpetas(nombres.filter(n => n !== nombre));
    },
    quitar(texto) {
      const url = urlFavorita(texto);
      return url !== null && guardar(listar().filter(f => f.url !== url));
    },
  };
}
