export const comillas = (motor, nombre) => motor === 'mysql'
  ? '\x60' + nombre.replace(/\x60/g, '\x60\x60') + '\x60'
  : '"' + nombre.replace(/"/g, '""') + '"';

export const literal = (motor, valor) => "'" + (motor === 'mysql' ? valor.replace(/\\/g, '\\\\') : valor).replace(/'/g, "''") + "'";

export const tablaSql = tabla => ['postgres', 'oracle'].includes(tabla.motor)
  ? `${comillas(tabla.motor, tabla.esquema)}.${comillas(tabla.motor, tabla.nombre)}`
  : tabla.motor === 'mysql'
    ? `${comillas('mysql', tabla.base)}.${comillas('mysql', tabla.nombre)}`
    : comillas('sqlite', tabla.nombre);

/** Sentencias que merecen una segunda confirmación en modo escritura (aviso, no seguridad: el motor es quien manda). */
export function destructivas(sql) {
  const limpio = sql.replace(/\/\*[\s\S]*?\*\//g, ' ').replace(/--[^\n]*/g, ' ').replace(/'(?:[^']|'')*'/g, "''");
  return limpio.split(';').map(s => s.trim()).filter(s => /^(drop|truncate)\b/i.test(s) || (/^(delete|update)\b/i.test(s) && !/\bwhere\b/i.test(s)));
}

