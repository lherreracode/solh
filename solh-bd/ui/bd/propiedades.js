/** Solapa «Propiedades» de una tabla: ficha arriba y secciones al costado. En PostgreSQL se leen todas; en MySQL y SQLite, las que ese motor ofrece. */
import { cargando } from './cargando.js';
import { iconoTipo } from './tipos.js';

export function crearPropiedades(deps) {
  const { B, h, comillas, literal, tablaSql, filas, leerColumnas, tablaResultado, aplicarSqlEn, aviso, formulario, cerrarPestana, refrescarPadre } = deps;

  return function propiedades(t, c, n) {
    let seccion = 'columnas';
    const op = () => ({ base: n.base || undefined });
    const T = tablaSql(n), qi = x => comillas(c.motor, x), pg = c.motor === 'postgres';
    const E = pg ? literal('postgres', n.esquema) : null, N = literal(c.motor, n.nombre);
    const reg = pg ? `${literal('postgres', `${comillas('postgres', n.esquema)}.${comillas('postgres', n.nombre)}`)}::regclass` : null;
    const leer = sql => filas(c, sql, op());
    const grilla = (cab, datos) => (datos.length ? tablaResultado(cab, datos.map(f => f.map(v => (v === undefined ? null : v))), false, 'propiedades').nodo : h('p', { class: 'ed-vacio', texto: 'No hay nada en esta sección.' }));

    // ---------------------------------------------------------------- columnas
    async function columnas() {
      if (pg) return (await leer(`SELECT a.attname, a.attnum, format_type(a.atttypid, a.atttypmod), CASE a.attidentity WHEN 'a' THEN 'ALWAYS' WHEN 'd' THEN 'BY DEFAULT' ELSE '' END, COALESCE(co.collname, ''), CASE WHEN a.attnotnull THEN 1 ELSE 0 END, pg_get_expr(d.adbin, d.adrelid), col_description(a.attrelid, a.attnum) FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum LEFT JOIN pg_collation co ON co.oid = a.attcollation WHERE a.attrelid = ${reg} AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum`))
        .map(f => ({ nombre: f[0], num: f[1], tipo: f[2], identidad: f[3], cotejo: f[4], noNulo: String(f[5]) === '1', defecto: f[6], comentario: f[7] }));
      return (await leerColumnas(c, n)).map((f, i) => ({ nombre: f[0], num: String(i + 1), tipo: f[1], identidad: '', cotejo: '', noNulo: f[2] !== 'SÍ', defecto: f[3], comentario: '', pk: f[4] === 'PK' }));
    }
    const tablaColumnas = cols => h('div', { class: 'bd-scroll' }, h('table', { class: 'bd-grilla' },
      h('thead', {}, h('tr', {}, ...['Columna', '#', 'Tipo de dato', 'Identidad', 'Cotejamiento', 'No NULL', 'Por defecto', 'Comentario'].map(x => h('th', { texto: x })))),
      h('tbody', {}, ...cols.map(x => h('tr', {}, h('td', {}, iconoTipo(h, x.tipo), x.nombre), h('td', { class: 'num', texto: String(x.num) }), h('td', { texto: x.tipo ?? '' }), h('td', { texto: x.identidad }), h('td', { texto: x.cotejo }),
        h('td', { class: 'bd-marca', texto: x.noNulo ? '[v]' : '[ ]' }), h('td', { texto: x.defecto ?? '', title: x.defecto ?? null }), h('td', { texto: x.comentario ?? '' }))))));

    // ---------------------------------------------------------------- DDL
    async function ddl() {
      if (c.motor === 'mysql') return (await leer(`SHOW CREATE TABLE ${T}`))[0]?.[1] ?? '';
      if (c.motor === 'sqlite') return (await leer(`SELECT sql FROM sqlite_master WHERE name = ${N}`))[0]?.[0] ?? '';
      const cols = await columnas();
      const restr = await leer(`SELECT conname, pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid = ${reg} ORDER BY contype <> 'p', conname`);
      const indices = await leer(`SELECT pg_get_indexdef(x.indexrelid) FROM pg_index x WHERE x.indrelid = ${reg} AND NOT EXISTS (SELECT 1 FROM pg_constraint k WHERE k.conindid = x.indexrelid) ORDER BY 1`);
      const lineas = [...cols.map(x => `  ${qi(x.nombre)} ${x.tipo}${x.identidad ? ` GENERATED ${x.identidad} AS IDENTITY` : ''}${x.defecto != null ? ` DEFAULT ${x.defecto}` : ''}${x.noNulo ? ' NOT NULL' : ''}`),
        ...restr.map(f => `  CONSTRAINT ${qi(f[0])} ${f[1]}`)];
      return `CREATE TABLE ${T} (\n${lineas.join(',\n')}\n);${indices.map(f => `\n${f[0]};`).join('')}`;
    }

    // ---------------------------------------------------------------- secciones: [id, nombre, cabecera, consulta]
    const secciones = {
      postgres: [
        ['restricciones', 'Restricciones', ['Nombre', 'Tipo', 'Definición'], () => leer(`SELECT conname, CASE contype WHEN 'p' THEN 'clave primaria' WHEN 'u' THEN 'única' WHEN 'c' THEN 'verificación' WHEN 'x' THEN 'exclusión' ELSE contype::text END, pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid = ${reg} AND contype <> 'f' ORDER BY 2, 1`)],
        ['foraneas', 'Claves foráneas', ['Nombre', 'Tabla referida', 'Definición'], () => leer(`SELECT conname, confrelid::regclass::text, pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid = ${reg} AND contype = 'f' ORDER BY 1`)],
        ['indices', 'Índices', ['Nombre', 'Definición'], () => leer(`SELECT indexname, indexdef FROM pg_indexes WHERE schemaname = ${E} AND tablename = ${N} ORDER BY 1`)],
        ['dependencias', 'Dependencias', ['Objeto que usa esta tabla', 'Tipo'], () => leer(`SELECT DISTINCT v.oid::regclass::text, CASE v.relkind WHEN 'm' THEN 'vista materializada' ELSE 'vista' END FROM pg_depend d JOIN pg_rewrite r ON r.oid = d.objid JOIN pg_class v ON v.oid = r.ev_class WHERE d.classid = 'pg_rewrite'::regclass AND d.refobjid = ${reg} AND v.oid <> d.refobjid ORDER BY 1`)],
        ['referencias', 'Referencias', ['Tabla que apunta aquí', 'Nombre', 'Definición'], () => leer(`SELECT conrelid::regclass::text, conname, pg_get_constraintdef(oid) FROM pg_constraint WHERE confrelid = ${reg} AND contype = 'f' ORDER BY 1, 2`)],
        ['particiones', 'Particiones', ['Partición', 'Rango', 'Tamaño'], () => leer(`SELECT k.oid::regclass::text, pg_get_expr(k.relpartbound, k.oid), pg_size_pretty(pg_total_relation_size(k.oid)) FROM pg_inherits i JOIN pg_class k ON k.oid = i.inhrelid WHERE i.inhparent = ${reg} ORDER BY 1`)],
        ['disparadores', 'Disparadores', ['Nombre', 'Definición'], () => leer(`SELECT tgname, pg_get_triggerdef(oid) FROM pg_trigger WHERE tgrelid = ${reg} AND NOT tgisinternal ORDER BY 1`)],
        ['reglas', 'Reglas', ['Nombre', 'Definición'], () => leer(`SELECT rulename, definition FROM pg_rules WHERE schemaname = ${E} AND tablename = ${N} ORDER BY 1`)],
        ['politicas', 'Políticas', ['Nombre', 'Orden', 'Roles', 'USING', 'WITH CHECK'], () => leer(`SELECT policyname, cmd, array_to_string(roles, ', '), qual, with_check FROM pg_policies WHERE schemaname = ${E} AND tablename = ${N} ORDER BY 1`)],
        ['estadisticas', 'Estadísticas', ['Dato', 'Valor'], async () => {
          const f = (await leer(`SELECT c.reltuples::bigint, pg_size_pretty(pg_relation_size(c.oid)), pg_size_pretty(pg_indexes_size(c.oid)), pg_size_pretty(pg_total_relation_size(c.oid)), s.n_live_tup, s.n_dead_tup, s.seq_scan, s.idx_scan, s.last_vacuum, s.last_autovacuum, s.last_analyze, s.last_autoanalyze FROM pg_class c LEFT JOIN pg_stat_all_tables s ON s.relid = c.oid WHERE c.oid = ${reg}`))[0] ?? [];
          return ['Filas estimadas', 'Tamaño de los datos', 'Tamaño de los índices', 'Tamaño total', 'Filas vivas', 'Filas muertas', 'Lecturas secuenciales', 'Lecturas por índice', 'Último VACUUM', 'Último autovacuum', 'Último ANALYZE', 'Último autoanalyze'].map((x, i) => [x, f[i] ?? null]);
        }],
        ['permisos', 'Permisos', ['Rol', 'Permisos'], () => leer(`SELECT grantee, string_agg(privilege_type, ', ' ORDER BY privilege_type) FROM information_schema.role_table_grants WHERE table_schema = ${E} AND table_name = ${N} GROUP BY grantee ORDER BY 1`)],
      ],
      mysql: [
        ['foraneas', 'Claves foráneas', ['Nombre', 'Detalle'], () => leer(`SELECT constraint_name, CONCAT(column_name, ' → ', referenced_table_schema, '.', referenced_table_name, '(', referenced_column_name, ')') FROM information_schema.key_column_usage WHERE table_schema = ${literal('mysql', n.base)} AND table_name = ${N} AND referenced_table_name IS NOT NULL`)],
        ['indices', 'Índices', ['Nombre', 'Definición'], () => leer(`SELECT index_name, CONCAT(IF(non_unique = 0, 'ÚNICO ', ''), GROUP_CONCAT(column_name ORDER BY seq_in_index SEPARATOR ', ')) FROM information_schema.statistics WHERE table_schema = ${literal('mysql', n.base)} AND table_name = ${N} GROUP BY index_name, non_unique ORDER BY index_name`)],
      ],
      sqlite: [
        ['foraneas', 'Claves foráneas', ['Nombre', 'Detalle'], async () => (await leer(`PRAGMA foreign_key_list(${qi(n.nombre)})`)).map(f => [`fk_${f[0]}`, `${f[3]} → ${f[2]}(${f[4]})`])],
        ['indices', 'Índices', ['Nombre', 'Definición'], async () => (await leer(`PRAGMA index_list(${qi(n.nombre)})`)).map(f => [f[1], f[2] === '1' ? 'ÚNICO' : ''])],
      ],
    }[c.motor] ?? [];
    const todas = [['columnas', 'Columnas'], ...secciones.map(s => [s[0], s[1]]), ['ddl', 'DDL']];

    // ---------------------------------------------------------------- ficha
    async function ficha() {
      const campo = (etq, valor) => h('label', { class: 'bd-ficha-campo' }, h('span', { texto: etq }), h('input', { class: 'aj-campo', type: 'text', readonly: true, value: valor ?? '' }));
      if (!pg) return h('div', { class: 'bd-ficha' }, campo('Tabla', n.nombre), campo('Base', n.base || c.nombre));
      const f = (await leer(`SELECT c.oid::text, pg_get_userbyid(c.relowner), COALESCE(ts.spcname, 'pg_default'), obj_description(c.oid, 'pg_class'), CASE WHEN c.relrowsecurity THEN 1 ELSE 0 END, CASE WHEN c.relkind = 'p' THEN 1 ELSE 0 END, pg_get_partkeydef(c.oid), array_to_string(c.reloptions, ', ') FROM pg_class c LEFT JOIN pg_tablespace ts ON ts.oid = c.reltablespace WHERE c.oid = ${reg}`))[0] ?? [];
      const w = B.escritura.has(c.id) && !n.vista;
      const coment = h('textarea', { class: 'aj-campo', rows: '2', readonly: !w, spellcheck: 'false' }); coment.value = f[3] ?? '';
      const marca = (etq, si) => h('span', { class: 'bd-ficha-marca', texto: `${String(si) === '1' ? '[v]' : '[ ]'} ${etq}` });
      return h('div', { class: 'bd-ficha' },
        campo('Tabla', n.nombre), campo('Particionada por', f[6]),
        h('label', { class: 'bd-ficha-campo' }, h('span', { texto: 'Comentario' }), coment), campo('ID de objeto', f[0]),
        campo('Tablespace', f[2]), campo('Propietario', f[1]),
        h('div', { class: 'bd-ficha-campo' }, h('span'), h('div', {}, marca('Seguridad por filas', f[4]), marca('Particiones', f[5]),
          w ? h('button', { type: 'button', class: 'aj-boton', texto: 'Guardar comentario', onclick: async () => { if (await aplicarSqlEn(c, n.base, 'Cambiar el comentario', `COMMENT ON TABLE ${T} IS ${coment.value ? literal('postgres', coment.value) : 'NULL'}`)) pintar(); } }) : null)),
        campo('Opciones', f[7]));
    }

    // ---------------------------------------------------------------- cambios (con escritura activa)
    function botones(cols) {
      if (!B.escritura.has(c.id) || n.vista) return null;
      const nombres = cols.map(x => x.nombre);
      const btn = (texto, f, peligro) => h('button', { type: 'button', class: 'aj-boton' + (peligro ? ' peligro' : ''), texto, onclick: () => f() });
      const hecho = async (titulo, sql, o) => { if (await aplicarSqlEn(c, n.base, titulo, sql, o)) pintar(); };
      const tablaCambio = async (titulo, sql, o) => { if (await aplicarSqlEn(c, n.base, titulo, sql, o)) { cerrarPestana(t); await refrescarPadre(n); } };
      const vacio = msg => aviso('Faltan datos', msg);
      const acciones = {
        async agregar() {
          const v = await formulario('Agregar columna', [{ id: 'nombre', etiqueta: 'Nombre' }, { id: 'tipo', etiqueta: 'Tipo', ayuda: 'integer, text, varchar(50)…' }, { id: 'nonulo', etiqueta: 'No acepta NULL', tipo: 'check' }, { id: 'def', etiqueta: 'Valor por defecto (expresión SQL, opcional)', ayuda: "0, 'texto', now()" }]);
          if (!v) return; if (!v.nombre || !v.tipo) return vacio('Indica el nombre y el tipo.');
          await hecho('Agregar una columna', `ALTER TABLE ${T} ADD COLUMN ${qi(v.nombre)} ${v.tipo}${v.nonulo ? ' NOT NULL' : ''}${v.def ? ' DEFAULT ' + v.def : ''}`);
        },
        async renombrar() {
          const v = await formulario('Renombrar columna', [{ id: 'col', etiqueta: 'Columna', tipo: 'select', opciones: nombres }, { id: 'nuevo', etiqueta: 'Nombre nuevo' }]);
          if (!v) return; if (!v.nuevo) return vacio('Indica el nombre nuevo.');
          await hecho('Renombrar una columna', `ALTER TABLE ${T} RENAME COLUMN ${qi(v.col)} TO ${qi(v.nuevo)}`);
        },
        async tipo() {
          if (c.motor === 'sqlite') return aviso('No disponible en SQLite', 'SQLite no permite cambiar el tipo de una columna. Recrea la tabla con una consulta SQL.');
          const v = await formulario('Cambiar el tipo de una columna', [{ id: 'col', etiqueta: 'Columna', tipo: 'select', opciones: nombres }, { id: 'tipo', etiqueta: 'Tipo nuevo' }, ...(c.motor === 'postgres' ? [{ id: 'usando', etiqueta: 'Conversión USING (opcional)', ayuda: 'columna::integer' }] : [])], 'Continuar',
            c.motor === 'mysql' ? 'MySQL/MariaDB reescribe la definición: se conserva NOT NULL, pero se pierde el valor por defecto si lo había.' : '');
          if (!v) return; if (!v.tipo) return vacio('Indica el tipo nuevo.');
          const fila = cols.find(x => x.nombre === v.col);
          const sql = c.motor === 'postgres' ? `ALTER TABLE ${T} ALTER COLUMN ${qi(v.col)} TYPE ${v.tipo}${v.usando ? ' USING ' + v.usando : ''}` : `ALTER TABLE ${T} MODIFY COLUMN ${qi(v.col)} ${v.tipo}${fila?.noNulo ? ' NOT NULL' : ''}`;
          await hecho('Cambiar el tipo de una columna', sql);
        },
        async quitar() {
          const v = await formulario('Eliminar columna', [{ id: 'col', etiqueta: 'Columna', tipo: 'select', opciones: nombres }]);
          if (v) await hecho('Eliminar una columna', `ALTER TABLE ${T} DROP COLUMN ${qi(v.col)}`, { peligro: true });
        },
        async indice() {
          const v = await formulario('Nuevo índice', [{ id: 'nombre', etiqueta: 'Nombre del índice' }, { id: 'cols', etiqueta: 'Columnas (separadas por coma)', ayuda: nombres.slice(0, 2).join(', ') }, { id: 'unico', etiqueta: 'Único', tipo: 'check' }]);
          if (!v) return;
          const lista = v.cols.split(',').map(x => x.trim()).filter(Boolean);
          if (!v.nombre || !lista.length) return vacio('Indica el nombre y al menos una columna.');
          const mala = lista.find(x => !nombres.includes(x)); if (mala) return vacio(`La columna «${mala}» no existe.`);
          await hecho('Crear un índice', `CREATE ${v.unico ? 'UNIQUE ' : ''}INDEX ${qi(v.nombre)} ON ${T} (${lista.map(qi).join(', ')})`);
        },
        async quitarIndice() {
          const opciones = (await secciones.find(s => s[0] === 'indices')[3]()).map(f => f[0]).filter(x => x !== 'PRIMARY');
          if (!opciones.length) return aviso('Sin índices', 'No hay índices que se puedan eliminar.');
          const v = await formulario('Eliminar índice', [{ id: 'nombre', etiqueta: 'Índice', tipo: 'select', opciones }]);
          if (!v) return;
          const sql = c.motor === 'postgres' ? `DROP INDEX ${comillas('postgres', n.esquema)}.${qi(v.nombre)}` : c.motor === 'mysql' ? `DROP INDEX ${qi(v.nombre)} ON ${T}` : `DROP INDEX ${qi(v.nombre)}`;
          await hecho('Eliminar un índice', sql, { peligro: true });
        },
        async renombrarTabla() {
          const v = await formulario('Renombrar tabla', [{ id: 'nuevo', etiqueta: 'Nombre nuevo', valor: n.nombre }]);
          if (!v) return; if (!v.nuevo || v.nuevo === n.nombre) return;
          await tablaCambio('Renombrar la tabla', `ALTER TABLE ${T} RENAME TO ${qi(v.nuevo)}`);
        },
        async quitarTabla() { await tablaCambio('Eliminar la tabla', `DROP TABLE ${T}`, { peligro: true }); },
      };
      return h('div', { class: 'bd-barra' }, ...(seccion === 'columnas' ? [btn('Agregar columna…', acciones.agregar), btn('Renombrar columna…', acciones.renombrar), btn('Cambiar tipo…', acciones.tipo), btn('Eliminar columna…', acciones.quitar, true)]
        : seccion === 'indices' ? [btn('Nuevo índice…', acciones.indice), btn('Eliminar índice…', acciones.quitarIndice, true)] : []), h('span', { class: 'bd-sep' }), btn('Renombrar tabla…', acciones.renombrarTabla), btn('Eliminar tabla…', acciones.quitarTabla, true));
    }

    // ---------------------------------------------------------------- dibujo
    let destino = null, turno = 0;
    async function pintarSeccion(panel, cols) {
      const mio = ++turno, sec = seccion;
      panel.replaceChildren(cargando(h, 'Leyendo…'));
      let cuerpo;
      try {
        if (sec === 'columnas') cuerpo = tablaColumnas(cols);
        else if (sec === 'ddl') cuerpo = h('pre', { class: 'ed-lsp-salida', texto: await ddl() });
        else { const [, , cab, consulta] = secciones.find(s => s[0] === sec); cuerpo = grilla(cab, await consulta()); }
      } catch (e) { cuerpo = h('div', { class: 'bd-error' }, e.message); }
      if (mio === turno) panel.replaceChildren(...[botones(cols), cuerpo].filter(Boolean));
    }
    async function pintar() {
      const [cab, cols] = await Promise.all([ficha(), columnas()]);
      const panel = h('div', { class: 'bd-prop-panel' }), lateral = h('div', { class: 'bd-prop-lat', role: 'tablist' });
      const pintarLateral = () => lateral.replaceChildren(...todas.map(([id, texto]) => h('button', { type: 'button', role: 'tab', 'aria-selected': String(seccion === id), texto, onclick: () => { seccion = id; pintarLateral(); pintarSeccion(panel, cols); } })));
      pintarLateral();
      destino.replaceChildren(h('div', { class: 'bd-prop' }, cab, h('div', { class: 'bd-prop-abajo' }, lateral, panel)));
      await pintarSeccion(panel, cols);
    }
    return { async mostrar(contenedor) { destino = contenedor; await pintar(); } };
  };
}
