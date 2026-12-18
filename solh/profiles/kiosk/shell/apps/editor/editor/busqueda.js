export const base = ruta => ruta.slice(ruta.lastIndexOf('/') + 1);
export const dirDe = ruta => ruta.slice(0, ruta.lastIndexOf('/')) || '/';

export function puntajeArchivo(consulta, ruta, obtenerBase = base) {
  if (!consulta) return 1;
  const consultaMinuscula = consulta.toLowerCase();
  return puntajePreparado(consultaMinuscula, ruta, ruta.toLowerCase(), obtenerBase(ruta).toLowerCase());
}

export function puntajePreparado(consultaMinuscula, ruta, rutaMinuscula, nombre) {
  if (!consultaMinuscula) return 1;
  let indice = 0;
  let puntaje = 0;
  let anterior = -2;
  for (const caracter of consultaMinuscula) {
    const posicion = rutaMinuscula.indexOf(caracter, indice);
    if (posicion < 0) return -1;
    puntaje += (posicion === anterior + 1 ? 5 : 1)
      + (posicion === 0 || '/._-'.includes(rutaMinuscula[posicion - 1]) ? 4 : 0);
    anterior = posicion;
    indice = posicion + 1;
  }
  return puntaje + (nombre.startsWith(consultaMinuscula) ? 20 : nombre.includes(consultaMinuscula) ? 10 : 0) - ruta.length * 0.01;
}
