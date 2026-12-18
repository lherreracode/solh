/** Carpetas de un esquema de PostgreSQL en el árbol (como en DBeaver). Cada una se consulta recién al abrirla. */
export function crearCarpetasEsquema({ filas, literal, clave }) {
  const CARPETAS = [['tablas', 'Tablas'], ['foraneas', 'Tablas foráneas'], ['vistas', 'Vistas'], ['materializadas', 'Vistas materializadas'], ['indices', 'Índices'],
    ['funciones', 'Funciones'], ['secuencias', 'Secuencias'], ['tipos', 'Tipos de datos'], ['agregacion', 'Funciones de agregación']];
  const RELKIND = { tablas: "'r','p'", foraneas: "'f'", vistas: "'v'", materializadas: "'m'" };

  const carpetas = n => CARPETAS.map(([grupo, nombre]) => ({ tipo: 'carpeta-bd', grupo, nombre, motor: n.motor, conexion: n.conexion, base: n.base, esquema: n.esquema, clave: clave('g', n.conexion, n.base, n.esquema, grupo) }));

  async function contenido(n) {
    const c = { id: n.conexion, motor: n.motor }, E = literal('postgres', n.esquema);
    const leer = sql => filas(c, sql, { base: n.base || undefined });
    const comun = { motor: n.motor, conexion: n.conexion, base: n.base ?? '', esquema: n.esquema };
    if (RELKIND[n.grupo]) {
      const r = await leer(`SELECT c.relname, pg_total_relation_size(c.oid), c.reltuples::bigint FROM pg_class c JOIN pg_namespace ns ON ns.oid = c.relnamespace WHERE ns.nspname = ${E} AND c.relkind IN (${RELKIND[n.grupo]}) ORDER BY 1`);
      const vista = n.grupo === 'vistas' || n.grupo === 'materializadas';
      return r.map(f => ({ ...comun, tipo: 'tabla', nombre: f[0], vista, tamano: Number(f[1]) || 0, filas: Math.max(0, Number(f[2]) || 0), clave: clave('t', n.conexion, comun.base, comun.esquema, f[0]) }));
    }
    const sql = {
      indices: `SELECT i.relname, 'en ' || t.relname, pg_get_indexdef(i.oid) FROM pg_index x JOIN pg_class i ON i.oid = x.indexrelid JOIN pg_class t ON t.oid = x.indrelid JOIN pg_namespace ns ON ns.oid = i.relnamespace WHERE ns.nspname = ${E} ORDER BY 1`,
      funciones: `SELECT p.proname, '(' || pg_get_function_identity_arguments(p.oid) || ')', pg_get_functiondef(p.oid) FROM pg_proc p JOIN pg_namespace ns ON ns.oid = p.pronamespace WHERE ns.nspname = ${E} AND p.prokind IN ('f','p') ORDER BY 1, 2`,
      agregacion: `SELECT p.proname, '(' || pg_get_function_identity_arguments(p.oid) || ')', p.proname || '(' || pg_get_function_identity_arguments(p.oid) || ') devuelve ' || pg_get_function_result(p.oid) FROM pg_proc p JOIN pg_namespace ns ON ns.oid = p.pronamespace WHERE ns.nspname = ${E} AND p.prokind = 'a' ORDER BY 1, 2`,
      secuencias: `SELECT sequencename, data_type::text, 'Tipo: ' || data_type::text || E'\\nInicio: ' || start_value || E'\\nIncremento: ' || increment_by || E'\\nMínimo: ' || min_value || E'\\nMáximo: ' || max_value || E'\\nÚltimo valor: ' || COALESCE(last_value::text, '(sin usar)') FROM pg_sequences WHERE schemaname = ${E} ORDER BY 1`,
      tipos: `SELECT t.typname, CASE t.typtype WHEN 'e' THEN 'enumeración' WHEN 'd' THEN 'dominio' WHEN 'r' THEN 'rango' ELSE 'compuesto' END, CASE t.typtype WHEN 'e' THEN (SELECT string_agg(enumlabel, E'\\n' ORDER BY enumsortorder) FROM pg_enum WHERE enumtypid = t.oid) WHEN 'd' THEN format_type(t.typbasetype, t.typtypmod) WHEN 'c' THEN (SELECT string_agg(attname || ' ' || format_type(atttypid, atttypmod), E'\\n' ORDER BY attnum) FROM pg_attribute WHERE attrelid = t.typrelid AND attnum > 0 AND NOT attisdropped) ELSE '' END FROM pg_type t JOIN pg_namespace ns ON ns.oid = t.typnamespace WHERE ns.nspname = ${E} AND (t.typtype IN ('e','d','r') OR (t.typtype = 'c' AND EXISTS (SELECT 1 FROM pg_class c WHERE c.oid = t.typrelid AND c.relkind = 'c'))) ORDER BY 1`,
    }[n.grupo];
    return (await leer(sql)).map(f => ({ ...comun, tipo: 'objeto', nombre: f[0], detalle: f[1] ?? '', definicion: f[2] ?? '', clave: clave('o', n.conexion, comun.base, comun.esquema, n.grupo, f[0], f[1] ?? '') }));
  }

  return { carpetas, contenido };
}
