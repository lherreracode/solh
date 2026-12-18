/** Construcción y exportación de scripts SQL para tablas y relaciones. */
export function crearExportacionSql({ MOTORES, filas, comillas, literal, tablaSql, leerColumnas, clave, ejecutar, formulario, aviso, esperando, exportarTexto }) {
  async function ddlTabla(c, n) {
    const op = { base: n.base || undefined };
    if (c.motor === 'mysql') return (await filas(c, `SHOW CREATE TABLE ${tablaSql(n)}`, op))[0]?.[1] ?? '';
    if (c.motor === 'sqlite') return (await filas(c, `SELECT sql FROM sqlite_master WHERE name = ${literal('sqlite', n.nombre)}`, op))[0]?.[0] ?? '';
    if (n.vista) {
      const d = (await filas(c, `SELECT pg_get_viewdef(${literal('postgres', tablaSql(n))}::regclass, true)`, op))[0]?.[0] ?? '';
      return `CREATE ${n.relkind === 'm' ? 'MATERIALIZED VIEW' : 'VIEW'} ${comillas('postgres', n.nombre)} AS\n${d.trim().replace(/;$/, '')}`;
    }
    const cols = await leerColumnas(c, n);
    const pk = cols.filter(f => f[4] === 'PK').map(f => comillas('postgres', f[0]));
    const lineas = cols.map(f => {
      if (f[3]?.startsWith('nextval(')) return `  ${comillas('postgres', f[0])} ${f[1] === 'bigint' ? 'bigserial' : f[1] === 'smallint' ? 'smallserial' : 'serial'}`;
      return `  ${comillas('postgres', f[0])} ${f[1]}${f[2] === 'NO' ? ' NOT NULL' : ''}${f[3] != null ? ' DEFAULT ' + f[3] : ''}`;
    });
    if (pk.length) lineas.push(`  PRIMARY KEY (${pk.join(', ')})`);
    return `CREATE TABLE ${comillas('postgres', n.nombre)} (\n${lineas.join(',\n')}\n)`;
  }

  /** Claves foráneas de una columna de la tabla: { columna: { tabla, col } }. Solo las de una columna. */
  async function fkDe(c, n) {
    const op = { base: n.base || undefined };
    const mk = (base, esquema, nombre) => ({ tipo: 'tabla', motor: c.motor, conexion: c.id, base, esquema, nombre, vista: false, tamano: 0, filas: 0, clave: clave('t', c.id, base, esquema, nombre) });
    const salida = {};
    if (c.motor === 'postgres') {
      const r = await filas(c, `SELECT a.attname, rns.nspname, rt.relname, ra.attname FROM pg_constraint k JOIN pg_class t ON t.oid = k.conrelid JOIN pg_namespace ns ON ns.oid = t.relnamespace JOIN pg_class rt ON rt.oid = k.confrelid JOIN pg_namespace rns ON rns.oid = rt.relnamespace JOIN pg_attribute a ON a.attrelid = k.conrelid AND a.attnum = k.conkey[1] JOIN pg_attribute ra ON ra.attrelid = k.confrelid AND ra.attnum = k.confkey[1] WHERE k.contype = 'f' AND array_length(k.conkey, 1) = 1 AND ns.nspname = ${literal('postgres', n.esquema)} AND t.relname = ${literal('postgres', n.nombre)}`, op);
      for (const [col, esq, tab, rc] of r) salida[col] = { nodo: mk(n.base, esq, tab), col: rc };
    } else if (c.motor === 'mysql') {
      const X = `table_schema = ${literal('mysql', n.base)} AND table_name = ${literal('mysql', n.nombre)}`;
      const r = await filas(c, `SELECT column_name, referenced_table_schema, referenced_table_name, referenced_column_name FROM information_schema.key_column_usage WHERE ${X} AND referenced_table_name IS NOT NULL AND constraint_name IN (SELECT constraint_name FROM information_schema.key_column_usage WHERE ${X} GROUP BY constraint_name HAVING COUNT(*) = 1)`, op);
      for (const [col, esq, tab, rc] of r) salida[col] = { nodo: mk(esq, '', tab), col: rc };
    } else {
      const r = await filas(c, `PRAGMA foreign_key_list(${comillas('sqlite', n.nombre)})`, op);
      const porId = new Map(); for (const f of r) porId.set(f[0], (porId.get(f[0]) ?? 0) + 1);
      for (const f of r) if (porId.get(f[0]) === 1) salida[f[3]] = { nodo: mk('', '', f[2]), col: f[4] || null };
    }
    return salida;
  }

  /** Texto SQL de una tabla: estructura y/o datos (hasta 20 000 filas). */
  async function* bloquesTabla(c, n, { est, dat }) {
    const q = x => comillas(c.motor, x);
    if (est) yield (await ddlTabla(c, n)).trim().replace(/;?$/, ';') + '\n\n';
    if (dat && !n.vista) {
      const r = await ejecutar(c, `SELECT * FROM ${tablaSql(n)}`, { escritura: false, limite: 20000, base: n.base || undefined });
      const x = r.resultados[0];
      if (x.tipo === 'error') throw new Error(`${n.nombre}: ${x.mensaje}${x.detalle ? ' — ' + x.detalle : ''}`);
      const tipos = new Map((await leerColumnas(c, n)).map(f => [f[0], String(f[1] ?? '')]));
      const numeros = x.columnas.map(k => /int|serial|numeric|decimal|real|double|float|number/i.test(tipos.get(k) ?? ''));
      const lv = (val, i) => (val === null ? 'NULL' : numeros[i] && /^-?\d+(\.\d+)?$/.test(val) ? val : literal(c.motor, val));
      const cab = `INSERT INTO ${q(n.nombre)} (${x.columnas.map(q).join(', ')}) VALUES\n`;
      for (let i = 0; i < x.filas.length; i += 100) yield cab + x.filas.slice(i, i + 100).map(f => '  (' + f.map(lv).join(', ') + ')').join(',\n') + ';\n';
      if (x.truncado || x.filas.length >= 20000) yield `\n-- Atención: ${n.nombre} tiene más filas; solo se exportaron las primeras 20 000.\n`;
      yield '\n';
    }
  }
  const cabeceraSql = (c, nombre) => `-- SOLH · ${MOTORES[c.motor].nombre} · ${nombre} · ${new Date().toISOString().slice(0, 19).replace('T', ' ')}\n\n`;
  const notaPg = c => (c.motor === 'postgres' ? 'En PostgreSQL la estructura se reconstruye desde las columnas y la clave primaria (sin índices ni claves foráneas).' : '');
  async function exportarSql(c, n) { return exportarVarias(c, [n], [n.base, n.esquema, n.nombre].filter(Boolean).join('.'), n.nombre); }
  /** Exporta una o varias tablas en un solo script, en el orden dado (las vistas van al final, para que sus tablas ya existan). */
  async function exportarVarias(c, lista, titulo, archivo) {
    if (!lista.length) { await aviso('Nada que exportar', 'No hay tablas.'); return; }
    const v = await formulario(lista.length === 1 ? `Exportar ${lista[0].nombre} como SQL` : `Exportar ${lista.length} tablas como SQL`, [{ id: 'est', etiqueta: 'Incluir la estructura (CREATE …)', tipo: 'check', valor: true }, { id: 'dat', etiqueta: 'Incluir los datos (INSERT, hasta 20 000 filas por tabla)', tipo: 'check', valor: true }], 'Continuar', notaPg(c));
    if (!v) return;
    if (!v.est && !v.dat) { await aviso('Nada que exportar', 'Marca al menos una opción.'); return; }
    async function* bloques() {
      const espera = esperando('Generando el script…', 'Exportando…');
      try {
        yield cabeceraSql(c, titulo);
        const ordenadas = [...lista.filter(x => !x.vista), ...lista.filter(x => x.vista)];
        for (const [i, n] of ordenadas.entries()) {
          espera.texto(`${n.nombre} (${i + 1} de ${ordenadas.length})…`);
          yield* bloquesTabla(c, n, v);
        }
      } finally { espera.cerrar(); }
    }
    await exportarTexto({ bloques, nombre: `${archivo}.sql`, titulo: 'Exportar como SQL', resumen: `Script SQL de ${lista.length} tabla${lista.length === 1 ? '' : 's'}` });
  }

  return { ddlTabla, fkDe, exportarSql, exportarVarias };
}
