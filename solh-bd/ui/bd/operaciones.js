import { parsearCsv, detectarSeparador } from './csv.js';

/** Creación de bases, esquemas y tablas, e importación de SQL/CSV. */
export function crearOperaciones({ B, MOTORES, api, h, ico, bytes, aviso, formulario, modal, confirmar, comillas, tablaSql, literal, aplicarSqlEn, cargarHijos, nodoConexion, pintarArbol, conexion, ejecutar, filas, leerColumnas, tablaResultado, raiz, esperando, clave }) {
  const TIPOS = {
    postgres: ['integer', 'bigint', 'smallint', 'serial', 'bigserial', 'numeric(12,2)', 'real', 'double precision', 'boolean', 'text', 'varchar(255)', 'char(1)', 'date', 'time', 'timestamp', 'timestamptz', 'uuid', 'jsonb', 'bytea'],
    mysql: ['int', 'bigint', 'smallint', 'tinyint(1)', 'decimal(12,2)', 'float', 'double', 'varchar(255)', 'char(1)', 'text', 'longtext', 'date', 'time', 'datetime', 'timestamp', 'json', 'blob'],
    sqlite: ['INTEGER', 'REAL', 'TEXT', 'BLOB', 'NUMERIC', 'BOOLEAN', 'DATE', 'DATETIME'],
  };
  async function crearBase(c) {
    const v = await formulario('Nueva base de datos', [{ id: 'nombre', etiqueta: 'Nombre' }, ...(c.motor === 'mysql' ? [{ id: 'cot', etiqueta: 'Cotejamiento (opcional)', ayuda: 'utf8mb4_general_ci' }] : [])]);
    if (!v) return;
    if (!v.nombre) { await aviso('Falta el nombre', 'Escribe el nombre de la base.'); return crearBase(c); }
    const q = x => comillas(c.motor, x);
    const sql = `CREATE DATABASE ${q(v.nombre)}${v.cot ? (c.motor === 'mysql' ? ` COLLATE ${v.cot.replace(/[^\w]/g, '')}` : '') : ''}`;
    if (await aplicarSqlEn(c, '', 'Crear la base de datos', sql)) { B.nodos.delete(clave('c', c.id)); await cargarHijos(nodoConexion(c)); pintarArbol(); }
  }
  async function crearEsquema(n) {
    const c = conexion(n.conexion);
    const v = await formulario('Nuevo esquema', [{ id: 'nombre', etiqueta: 'Nombre' }]);
    if (!v || !v.nombre) return;
    if (await aplicarSqlEn(c, n.base, 'Crear el esquema', `CREATE SCHEMA ${comillas('postgres', v.nombre)}`)) { B.nodos.delete(n.clave); await cargarHijos(n); pintarArbol(); }
  }
  /** Formulario de columnas → CREATE TABLE. Devuelve true si se creó. */
  async function crearTabla(c, n) {
    const q = x => comillas(c.motor, x);
    const filasUI = []; const caja = h('div', { class: 'bd-cols' });
    const lista = h('datalist', { id: 'bd-tipos' }, TIPOS[c.motor].map(t => h('option', { value: t })));
    const nombre = h('input', { class: 'aj-campo ed-campo', type: 'text', 'aria-label': 'Nombre de la tabla', spellcheck: 'false', autocomplete: 'off' });
    const nueva = (f = {}) => {
      const i = (et, extra = {}) => h('input', { class: 'aj-campo', type: 'text', 'aria-label': et, spellcheck: 'false', autocomplete: 'off', ...extra });
      const nom = i('Columna', { value: f.nom ?? '' }), tipo = i('Tipo', { list: 'bd-tipos', value: f.tipo ?? TIPOS[c.motor][0] }), def = i('Por defecto', { placeholder: 'expresión SQL', value: f.def ?? '' });
      const chk = (et, v) => h('input', { type: 'checkbox', 'aria-label': et, checked: !!v });
      const pk = chk('Clave primaria', f.pk), auto = chk('Autoincremental', f.auto), nn = chk('No acepta NULL', f.nn);
      const fila = h('div', { class: 'bd-col-fila' }, nom, tipo, h('label', { class: 'ed-check', title: 'Clave primaria' }, pk, 'PK'), h('label', { class: 'ed-check', title: 'Autoincremental' }, auto, 'Auto'), h('label', { class: 'ed-check', title: 'No acepta NULL' }, nn, 'NOT NULL'), def,
        h('button', { type: 'button', class: 'ed-git-btn peligro', 'aria-label': 'Quitar esta columna', title: 'Quitar', onclick: () => { filasUI.splice(filasUI.indexOf(o), 1); fila.remove(); } }, ico('cerrar')));
      const o = { nom, tipo, pk, auto, nn, def }; filasUI.push(o); caja.append(fila);
    };
    nueva({ nom: 'id', tipo: c.motor === 'postgres' ? 'serial' : TIPOS[c.motor][0], pk: true, auto: c.motor !== 'postgres', nn: true }); nueva();
    const cuerpoNodo = h('div', { class: 'bd-form' }, h('label', { class: 'bd-campo' }, h('span', { texto: 'Nombre de la tabla' }), nombre), lista, caja, h('button', { type: 'button', class: 'aj-boton', texto: '+ Columna', onclick: () => nueva() }),
      c.motor === 'sqlite' ? h('p', { class: 'bd-nota', texto: 'En SQLite «Auto» solo vale para una clave primaria INTEGER.' }) : null);
    const r = await modal({ titulo: 'Nueva tabla', ancho: 820, cuerpoNodo, enfocar: () => nombre, botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Continuar', valor: 'ok', principal: true }] });
    if (r !== 'ok') return false;
    const cols = filasUI.map(o => ({ nom: o.nom.value.trim(), tipo: o.tipo.value.trim(), pk: o.pk.checked, auto: o.auto.checked, nn: o.nn.checked, def: o.def.value.trim() })).filter(x => x.nom);
    if (!nombre.value.trim() || !cols.length || cols.some(x => !x.tipo)) { await aviso('Faltan datos', 'Indica el nombre de la tabla y, para cada columna, su nombre y su tipo.'); return false; }
    if (new Set(cols.map(x => x.nom.toLowerCase())).size !== cols.length) { await aviso('Columnas repetidas', 'Dos columnas tienen el mismo nombre.'); return false; }
    const pks = cols.filter(x => x.pk);
    const lineas = cols.map(x => {
      let d = `  ${q(x.nom)} ${x.tipo}`;
      if (c.motor === 'sqlite' && x.pk && x.auto && pks.length === 1) return d + ' PRIMARY KEY AUTOINCREMENT';
      if (x.nn || x.pk) d += ' NOT NULL';
      if (c.motor === 'mysql' && x.auto) d += ' AUTO_INCREMENT';
      if (x.def) d += ' DEFAULT ' + x.def;
      return d;
    });
    const inline = c.motor === 'sqlite' && pks.length === 1 && pks[0].auto;
    if (pks.length && !inline) lineas.push(`  PRIMARY KEY (${pks.map(x => q(x.nom)).join(', ')})`);
    const nuevaN = { ...n, nombre: nombre.value.trim() };
    return aplicarSqlEn(c, n.base, 'Crear la tabla', `CREATE TABLE ${tablaSql(nuevaN)} (\n${lineas.join(',\n')}\n)`);
  }

  // ---------------------------------------------------------------- importar SQL y CSV
  /** Lee un archivo de texto de la carpeta personal (hasta 10 MB). */
  async function leerArchivo(ruta) {
    const f = await api('/api/editor/leer', { params: { ruta } });
    if (typeof f.contenido !== 'string') throw new Error('Ese archivo no es de texto.');
    return f.contenido;
  }
  const resumenErrores = res => { const e = res.resultados.find(x => x.tipo === 'error'); return e ? `${e.mensaje}${e.detalle ? ' — ' + e.detalle : ''}${e.sentencia ? `\n\nEn: ${e.sentencia}` : ''}` : null; };

  async function importarSql(c, base) {
    if (!B.escritura.has(c.id)) { await aviso('Solo lectura', 'Activa la escritura en esta conexión para importar.'); return false; }
    const v = await formulario('Importar un script SQL', [{ id: 'ruta', etiqueta: 'Archivo .sql (ruta completa)', valor: `${B.casa}/` },
      ...(c.motor === 'mysql' ? [] : [{ id: 'tx', etiqueta: 'Todo o nada: en una transacción (si algo falla, no queda nada)', tipo: 'check', valor: true }])], 'Continuar',
      c.motor === 'mysql' ? 'En MySQL/MariaDB las órdenes de estructura (CREATE, DROP…) no se pueden deshacer: si el script falla a mitad, lo ejecutado antes queda.' : '');
    if (!v) return false;
    let texto;
    try { texto = await leerArchivo(v.ruta); } catch (e) { await aviso('No se pudo leer el archivo', e.message); return false; }
    const r = await modal({ titulo: 'Confirmar la importación', ancho: 640, cuerpoNodo: h('div', {}, h('p', { class: 'ed-modal-texto', texto: `Se ejecutará en «${c.nombre}»${base ? ' · ' + base : ''}: ${bytes(texto.length)}, ${texto.split('\n').length.toLocaleString('es')} líneas. Comienzo del script:` }), h('pre', { class: 'ed-lsp-salida bd-sql-prev', texto: texto.slice(0, 700) + (texto.length > 700 ? '\n…' : '') })),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Ejecutar el script', valor: 'ok', principal: true, peligro: true }] });
    if (r !== 'ok') return false;
    const espera = esperando('Ejecutando el script…');
    try {
      const sql = v.tx ? `BEGIN;\n${texto}\n;COMMIT;` : texto;
      const res = await ejecutar(c, sql, { escritura: true, limite: 1, base: base || undefined, tiempo_max: 600 });
      espera.cerrar();
      const err = resumenErrores(res);
      if (err) { await aviso('El script falló', err + (v.tx ? '\n\nNo se aplicó ningún cambio.' : '\n\nLo anterior a este punto ya se ejecutó.')); return false; }
      await aviso('Importación lista', `${res.resultados.length} resultado${res.resultados.length === 1 ? '' : 's'} en ${(res.ms / 1000).toFixed(1)} s.`);
      return true;
    } catch (e) { espera.cerrar(); await aviso('No se pudo ejecutar', e.message); return false; }
  }


  async function importarCsv(c, n) {
    if (!B.escritura.has(c.id)) { await aviso('Solo lectura', 'Activa la escritura en esta conexión para importar.'); return false; }
    const v = await formulario(`Importar CSV en ${n.nombre}`, [{ id: 'ruta', etiqueta: 'Archivo .csv (ruta completa)', valor: `${B.casa}/` }, { id: 'sep', etiqueta: 'Separador', tipo: 'select', opciones: ['detectar', 'coma ,', 'punto y coma ;', 'tabulador'], valor: 'detectar' },
      { id: 'enc', etiqueta: 'La primera fila son los nombres de las columnas', tipo: 'check', valor: true }, { id: 'nulos', etiqueta: 'Los campos vacíos se guardan como NULL', tipo: 'check', valor: true }], 'Continuar');
    if (!v) return false;
    let datos, cols;
    try {
      const texto = await leerArchivo(v.ruta);
      const sep = { 'coma ,': ',', 'punto y coma ;': ';', tabulador: '\t' }[v.sep] ?? detectarSeparador(texto);
      datos = parsearCsv(texto, sep);
      cols = (await leerColumnas(c, n)).map(f => f[0]);
    } catch (e) { await aviso('No se pudo leer el archivo', e.message); return false; }
    if (!datos.length) { await aviso('Archivo vacío', 'No hay filas para importar.'); return false; }
    let destino;
    if (v.enc) {
      const enc = datos.shift();
      destino = enc.map(x => cols.find(k => k.toLowerCase() === x.trim().toLowerCase()) ?? null);
      if (!destino.some(Boolean)) { await aviso('Las columnas no coinciden', `Ningún encabezado del archivo (${enc.slice(0, 6).join(', ')}) coincide con las columnas de la tabla (${cols.slice(0, 8).join(', ')}).`); return false; }
    } else destino = datos[0].map((_, i) => cols[i] ?? null);
    const ancho = destino.length, malas = datos.filter(f => f.length !== ancho).length;
    if (!datos.length) { await aviso('Sin datos', 'El archivo solo tiene la fila de encabezados.'); return false; }
    const ignoradas = destino.map((d, i) => (d ? null : i + 1)).filter(Boolean);
    const vista = h('div', {}, h('p', { class: 'ed-modal-texto', texto: `${datos.length.toLocaleString('es')} filas hacia «${n.nombre}». Columnas: ${destino.filter(Boolean).join(', ')}.${ignoradas.length ? `\nSe ignoran las columnas ${ignoradas.join(', ')} del archivo (no existen en la tabla).` : ''}${malas ? `\n${malas} fila(s) no tienen ${ancho} campos: se completan con NULL o se recortan.` : ''}` }),
      tablaResultado(destino.map((d, i) => d ?? `(ignorada ${i + 1})`), datos.slice(0, 5).map(f => destino.map((_, i) => f[i] ?? null)), false, 'vista').nodo);
    const ok = await modal({ titulo: 'Confirmar la importación', ancho: 720, cuerpoNodo: vista, botones: [{ texto: 'Cancelar', valor: null }, { texto: `Importar ${datos.length.toLocaleString('es')} filas`, valor: 'ok', principal: true, peligro: true }] });
    if (ok !== 'ok') return false;
    const usadas = destino.map((d, i) => ({ d, i })).filter(x => x.d);
    const cab = `INSERT INTO ${tablaSql(n)} (${usadas.map(x => comillas(c.motor, x.d)).join(', ')}) VALUES\n`;
    const val = (f, i) => { const x = f[i]; return x === undefined || (v.nulos && x === '') ? 'NULL' : literal(c.motor, x); };
    const espera = esperando('Preparando…');
    let hechas = 0;
    try {
      for (let i = 0; i < datos.length;) {
        let lote = '', cuantas = 0;
        while (i < datos.length && lote.length < 1_500_000) {
          const grupo = datos.slice(i, i + 200); i += grupo.length; cuantas += grupo.length;
          lote += cab + grupo.map(f => '(' + usadas.map(x => val(f, x.i)).join(', ') + ')').join(',\n') + ';\n';
        }
        espera.texto(`${hechas.toLocaleString('es')} de ${datos.length.toLocaleString('es')} filas…`);
        const res = await ejecutar(c, `BEGIN;\n${lote}COMMIT;`, { escritura: true, limite: 1, base: n.base || undefined, tiempo_max: 300 });
        const err = resumenErrores(res);
        if (err) { espera.cerrar(); await aviso('La importación se detuvo', `${err}\n\nSe importaron ${hechas.toLocaleString('es')} filas antes de este error (este bloque no se aplicó).`); return hechas > 0; }
        hechas += cuantas;
      }
      espera.cerrar(); await aviso('Importación lista', `${hechas.toLocaleString('es')} filas importadas en «${n.nombre}».`); return true;
    } catch (e) { espera.cerrar(); await aviso('No se pudo importar', e.message); return hechas > 0; }
  }


  return { crearBase, crearEsquema, crearTabla, importarSql, importarCsv };
}
