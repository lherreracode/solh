export function csvDe(columnas, filas) {
  const escapar = valor => valor === null ? '' : /[",\n\r;]/.test(valor)
    ? '"' + valor.replace(/"/g, '""') + '"'
    : valor;
  return [columnas.map(escapar).join(','), ...filas.map(fila => fila.map(escapar).join(','))].join('\n') + '\n';
}

export function parsearCsv(texto, separador) {
  const filas = [];
  let fila = [];
  let campo = '';
  let entreComillas = false;
  if (texto.charCodeAt(0) === 0xFEFF) texto = texto.slice(1);
  for (let indice = 0; indice < texto.length; indice++) {
    const caracter = texto[indice];
    if (entreComillas) {
      if (caracter === '"') {
        if (texto[indice + 1] === '"') { campo += '"'; indice++; }
        else entreComillas = false;
      } else campo += caracter;
    } else if (caracter === '"' && campo === '') entreComillas = true;
    else if (caracter === separador) { fila.push(campo); campo = ''; }
    else if (caracter === '\n' || caracter === '\r') {
      if (caracter === '\r' && texto[indice + 1] === '\n') indice++;
      fila.push(campo); campo = '';
      if (fila.length > 1 || fila[0] !== '') filas.push(fila);
      fila = [];
    } else campo += caracter;
  }
  if (campo !== '' || fila.length) { fila.push(campo); filas.push(fila); }
  return filas;
}

export function detectarSeparador(texto) {
  const primeraLinea = texto.slice(0, 2000).split(/\r?\n/)[0] ?? '';
  const contar = caracter => primeraLinea.split(caracter).length;
  return [[',', contar(',')], [';', contar(';')], ['\t', contar('\t')]]
    .sort((a, b) => b[1] - a[1])[0][0];
}
