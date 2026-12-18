/** Pestaña de datos y estructura de una tabla SQL. */
import { cargando } from './cargando.js';
import { crearPropiedades } from './propiedades.js';
export function crearEditorTabla(deps) {
  const { B, conexion, activar, h, ico, MOTORES, alternarEscritura, tablaSql, comillas, literal, aplicarSqlEn, modal, clave, filas, ejecutar, leerColumnas, clavePrimaria, tablaResultado, diagramaTabla, fkDe, aviso, confirmar, formulario, exportarSql, importarCsv, refrescarPadre, cerrarPestana, nuevaConsulta, cuerpo } = deps;
  const propiedades = crearPropiedades(deps);
  async function abrirTabla(n, op = {}) {
    const existente = B.pestanas.find(t => t.clave === n.clave);
    if (existente) { activar(existente); if (op.filtros) existente.filtrar(op.filtros); if (op.vista) existente.ir(op.vista); if (op.insertar) existente.insertar(); return; }
    const c = conexion(n.conexion);
    const t = { tipo: 'tabla', conexion: c.id, clave: n.clave, titulo: n.nombre };
    let vistaActual = op.vista ?? (op.filtros || op.insertar ? 'datos' : 'estructura'), pagina = 0, tam = 100, ultimo = null, filtros = op.filtros ?? [], ordenS = null, fks = null, expresion = '', tipos = null;
    const subtabs = h('div', { class: 'ed-lat-tabs', role: 'tablist' });
    const contenido = h('div', { class: 'bd-tabla-cont' });
    const bEsc = h('button', { type: 'button', class: 'aj-boton bd-escritura', onclick: () => alternarEscritura(c) });
    t.pintarBarra = () => { const w = B.escritura.has(c.id); bEsc.textContent = w ? '✎ Escritura activa' : 'Solo lectura'; bEsc.classList.toggle('activa', w); if (t.listo) cargar(); };
    t.pintarBarra();
    const pintarSub = () => subtabs.replaceChildren(...[['estructura', 'Propiedades'], ['datos', 'Datos'], ['diagrama', 'Diagrama']].map(([id, texto]) => h('button', { type: 'button', role: 'tab', 'aria-selected': String(vistaActual === id), onclick: () => { vistaActual = id; pintarSub(); cargar(); }, texto })));
    t.nodo = h('div', { class: 'bd-tabla' }, h('div', { class: 'bd-barra' }, h('b', { class: 'bd-tabla-nombre', texto: n.nombre }), h('span', { class: 'bd-base-etq', texto: [n.base, n.esquema].filter(Boolean).join(' · ') || MOTORES[c.motor].nombre }), h('span', { class: 'bd-sep' }), bEsc), subtabs, contenido);

    const prop = propiedades(t, c, n);
    async function cargar() {
      contenido.replaceChildren(cargando(h, 'Cargando…'));
      try { if (vistaActual === 'datos') await datos(); else if (vistaActual === 'diagrama') await diagramaTabla(contenido, c, n, abrirTabla); else await prop.mostrar(contenido); } catch (e) { contenido.replaceChildren(h('div', { class: 'bd-error' }, e.message)); }
    }
    const T = tablaSql(n), q = x => comillas(c.motor, x), lit = v => (v === null ? 'NULL' : literal(c.motor, v));
    const dondeClave = (cols, pk, fila) => pk.map(k => `${q(k)} = ${lit(fila[cols.indexOf(k)])}`).join(' AND ');

    /** Muestra la orden, pide confirmación y la ejecuta con la escritura activa. Devuelve true si hay que recargar. */
    const aplicarSql = (titulo, sql, op) => aplicarSqlEn(c, n.base, titulo, sql, op);

    async function editarCelda(cols, pk, fila, i) {
      const actual = fila[i];
      const largo = actual !== null && (actual.length > 80 || actual.includes('\n'));
      const campo = largo ? h('textarea', { class: 'aj-campo ed-campo bd-area', rows: '6', spellcheck: 'false' }) : h('input', { class: 'aj-campo ed-campo', type: 'text', spellcheck: 'false', autocomplete: 'off' });
      campo.value = actual ?? ''; campo.setAttribute('aria-label', `Valor de ${cols[i]}`);
      const nulo = h('input', { type: 'checkbox', checked: actual === null, id: 'bd-nulo' });
      const sinc = () => { campo.disabled = nulo.checked; }; nulo.addEventListener('change', sinc); sinc();
      const r = await modal({ titulo: `Editar ${cols[i]}`, ancho: 520, cuerpoNodo: h('div', {}, campo, h('label', { class: 'ed-check', for: 'bd-nulo' }, nulo, 'NULL')),
        botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Continuar', valor: 'ok', principal: true }], enfocar: () => { setTimeout(() => { campo.focus(); campo.select?.(); }, 0); return campo; } });
      if (r !== 'ok') return;
      const nuevo = nulo.checked ? null : campo.value;
      if (nuevo === actual) return;
      if (await aplicarSql('Modificar un valor', `UPDATE ${T} SET ${q(cols[i])} = ${lit(nuevo)} WHERE ${dondeClave(cols, pk, fila)}`, { esperaUna: true })) await cargar();
    }
    async function borrarFila(cols, pk, fila) {
      if (await aplicarSql('Eliminar una fila', `DELETE FROM ${T} WHERE ${dondeClave(cols, pk, fila)}`, { peligro: true, esperaUna: true })) await cargar();
    }
    async function insertarFila() {
      const cols = await leerColumnas(c, n);
      const filasF = cols.map(([nombre, tipo, nulo, defecto]) => {
        const input = h('input', { class: 'aj-campo ed-campo', type: 'text', 'aria-label': nombre, autocomplete: 'off', spellcheck: 'false' });
        const chkNulo = h('input', { type: 'checkbox', 'aria-label': `${nombre}: NULL` }), chkDef = h('input', { type: 'checkbox', 'aria-label': `${nombre}: valor por defecto` });
        const sinc = () => { input.disabled = chkNulo.checked || chkDef.checked; };
        chkNulo.addEventListener('change', () => { if (chkNulo.checked) chkDef.checked = false; sinc(); });
        chkDef.addEventListener('change', () => { if (chkDef.checked) chkNulo.checked = false; sinc(); });
        if (defecto != null) chkDef.checked = true; else if (nulo === 'SÍ') chkNulo.checked = true;
        sinc();
        return { nombre, input, chkNulo, chkDef, nodo: h('div', { class: 'bd-ins-fila' }, h('span', { class: 'bd-ins-nombre', title: nombre, texto: nombre }), h('small', { texto: tipo }), input,
          h('label', { class: 'ed-check' }, chkNulo, 'NULL'), defecto != null ? h('label', { class: 'ed-check', title: `Por defecto: ${defecto}` }, chkDef, 'Defecto') : h('span')) };
      });
      const r = await modal({ titulo: `Insertar fila en ${n.nombre}`, ancho: 720, cuerpoNodo: h('div', { class: 'bd-ins' }, ...filasF.map(f => f.nodo)),
        botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Continuar', valor: 'ok', principal: true }], enfocar: () => filasF.find(f => !f.input.disabled)?.input ?? filasF[0]?.input });
      if (r !== 'ok') return;
      const usadas = filasF.filter(f => !f.chkDef.checked);
      const sql = usadas.length ? `INSERT INTO ${T} (${usadas.map(f => q(f.nombre)).join(', ')}) VALUES (${usadas.map(f => (f.chkNulo.checked ? 'NULL' : literal(c.motor, f.input.value))).join(', ')})`
        : c.motor === 'mysql' ? `INSERT INTO ${T} () VALUES ()` : `INSERT INTO ${T} DEFAULT VALUES`;
      if (await aplicarSql('Insertar una fila', sql)) await cargar();
    }

    const OPS = [['=', 'es igual a'], ['<>', 'es distinto de'], ['>', 'es mayor que'], ['>=', 'es mayor o igual que'], ['<', 'es menor que'], ['<=', 'es menor o igual que'], ['contiene', 'contiene'], ['empieza', 'empieza con'], ['termina', 'termina con'], ['nulo', 'es NULL'], ['no nulo', 'no es NULL']];
    const escLike = v => v.replace(/[\\%_]/g, m => '\\' + m);
    function condicionSql(f) {
      const col = q(f.col);
      if (f.op === 'nulo') return `${col} IS NULL`;
      if (f.op === 'no nulo') return `${col} IS NOT NULL`;
      if (['contiene', 'empieza', 'termina'].includes(f.op)) {
        const patron = (f.op === 'contiene' || f.op === 'termina' ? '%' : '') + escLike(f.val) + (f.op === 'contiene' || f.op === 'empieza' ? '%' : '');
        return `${c.motor === 'postgres' ? `${col}::text ILIKE` : c.motor === 'mysql' ? `CAST(${col} AS CHAR) LIKE` : `CAST(${col} AS TEXT) LIKE`} ${lit(patron)} ESCAPE ${lit('\\')}`;
      }
      return `${col} ${f.op} ${lit(f.val)}`;
    }
    async function editarFiltros() {
      const cols = (await leerColumnas(c, n)).map(f => f[0]);
      const filasUI = []; const caja = h('div', { class: 'bd-filtros' });
      const nueva = (f = { col: cols[0], op: '=', val: '' }) => {
        const col = h('select', { class: 'aj-select', 'aria-label': 'Columna' }, cols.map(x => h('option', { value: x, texto: x, selected: x === f.col })));
        const op = h('select', { class: 'aj-select', 'aria-label': 'Condición' }, OPS.map(([v, t]) => h('option', { value: v, texto: t, selected: v === f.op })));
        const val = h('input', { class: 'aj-campo', type: 'text', value: f.val, 'aria-label': 'Valor', spellcheck: 'false', autocomplete: 'off' });
        const sinValor = () => { val.hidden = op.value === 'nulo' || op.value === 'no nulo'; }; op.addEventListener('change', sinValor); sinValor();
        const fila = h('div', { class: 'bd-filtro-fila' }, col, op, val, h('button', { type: 'button', class: 'ed-git-btn peligro', 'aria-label': 'Quitar esta condición', title: 'Quitar', onclick: () => { filasUI.splice(filasUI.indexOf(o), 1); fila.remove(); } }, ico('cerrar')));
        const o = { col, op, val, fila }; filasUI.push(o); caja.append(fila);
      };
      (filtros.length ? filtros : [undefined]).forEach(f => nueva(f));
      const r = await modal({ titulo: `Filtrar ${n.nombre}`, ancho: 640, cuerpoNodo: h('div', {}, h('p', { class: 'ed-modal-texto', texto: 'Se muestran las filas que cumplan todas las condiciones.' }), caja, h('button', { type: 'button', class: 'aj-boton', texto: '+ Condición', onclick: () => nueva() })),
        botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Quitar filtros', valor: 'quitar' }, { texto: 'Aplicar', valor: 'ok', principal: true }] });
      if (r === 'quitar') { filtros = []; pagina = 0; cargar(); }
      else if (r === 'ok') { filtros = filasUI.map(o => ({ col: o.col.value, op: o.op.value, val: o.val.value })).filter(f => f.op === 'nulo' || f.op === 'no nulo' || f.val !== ''); pagina = 0; cargar(); }
    }

    async function datos() {
      const condiciones = [...filtros.map(condicionSql), ...(expresion ? [`(${expresion})`] : [])];
      const donde = condiciones.length ? ' WHERE ' + condiciones.join(' AND ') : '';
      try { tipos ??= Object.fromEntries((await leerColumnas(c, n)).map(f => [f[0], f[1]])); } catch { tipos = null; }
      const orde = ordenS ? ` ORDER BY ${q(ordenS.col)} ${ordenS.asc ? 'ASC' : 'DESC'}` : '';
      const r = await ejecutar(c, `SELECT * FROM ${tablaSql(n)}${donde}${orde} LIMIT ${tam} OFFSET ${pagina * tam}`, { escritura: false, limite: tam, base: n.base || undefined });
      const x = r.resultados[0];
      if (x.tipo === 'error') throw new Error(x.mensaje + (x.detalle ? ' — ' + x.detalle : ''));
      ultimo = x;
      const w = B.escritura.has(c.id) && !n.vista;
      let pk = [];
      if (w) { try { pk = await clavePrimaria(c, n); } catch { pk = []; } }
      const editable = w && pk.length > 0 && pk.every(k => x.columnas.includes(k));
      const edicion = editable ? { alEditar: (f, i) => editarCelda(x.columnas, pk, f, i), alBorrar: f => borrarFila(x.columnas, pk, f) } : null;
      let enlaces = null;
      if (!n.vista) {
        try {
          fks ??= await fkDe(c, n);
          enlaces = {};
          for (const [col, d] of Object.entries(fks)) enlaces[col] = { etiqueta: `${d.nodo.nombre}${d.col ? '.' + d.col : ''}`, ir: val => abrirTabla(d.nodo, { filtros: d.col ? [{ col: d.col, op: '=', val }] : [] }) };
        } catch { enlaces = null; }
      }
      const tabla = tablaResultado(x.columnas, x.filas, false, n.nombre, edicion, { col: ordenS?.col, asc: ordenS?.asc, alOrdenar: col => { ordenS = ordenS?.col === col ? { col, asc: !ordenS.asc } : { col, asc: true }; pagina = 0; cargar(); } }, enlaces, tipos);
      const expr = h('input', { class: 'aj-campo bd-expresion', type: 'text', value: expresion, spellcheck: 'false', autocomplete: 'off', 'aria-label': 'Expresión SQL para filtrar', placeholder: 'Expresión SQL para filtrar las filas (Intro)', onkeydown: e => { if (e.key === 'Enter') { expresion = expr.value.trim(); pagina = 0; cargar(); } } });
      const selTam = h('select', { class: 'aj-select', 'aria-label': 'Filas por página', onchange: () => { tam = Number(selTam.value); pagina = 0; cargar(); } }, [50, 100, 500, 1000].map(v => h('option', { value: v, selected: v === tam, texto: `${v} por página` })));
      const nota = editable ? 'Doble clic en una celda para editarla; la × de cada fila la elimina. Cada cambio pide confirmar la orden SQL.'
        : w ? 'Esta tabla no tiene clave primaria, así que no se pueden editar filas desde aquí (usa una consulta SQL).' : '';
      const paginacion = h('div', { class: 'bd-paginacion', 'aria-label': 'Paginación de la tabla' },
        h('button', { type: 'button', class: 'aj-boton', texto: '‹ Anterior', disabled: pagina === 0, onclick: () => { pagina--; cargar(); } }),
        h('span', { class: 'bd-pagina', texto: `Filas ${pagina * tam + 1}–${pagina * tam + x.filas.length}` }),
        h('button', { type: 'button', class: 'aj-boton', texto: 'Siguiente ›', disabled: x.filas.length < tam, onclick: () => { pagina++; cargar(); } }), selTam);
      contenido.replaceChildren(...[h('div', { class: 'bd-barra' },
        h('button', { type: 'button', class: 'aj-boton', texto: 'Actualizar', onclick: () => cargar() }),
        h('div', { class: 'bd-exportaciones' },
          h('button', { type: 'button', class: 'aj-boton bd-boton-icono', title: 'Exportar CSV…', 'aria-label': 'Exportar a CSV', onclick: () => tabla.exportar() }, ico('descargas')),
          h('button', { type: 'button', class: 'aj-boton bd-boton-icono', title: 'Exportar SQL…', 'aria-label': 'Exportar a SQL', onclick: () => exportarSql(c, n) }, ico('codigo'))),
        h('button', { type: 'button', class: 'aj-boton', texto: 'Abrir en consulta SQL', onclick: () => nuevaConsulta(c, `SELECT * FROM ${tablaSql(n)}\nLIMIT 100;`) }),
        h('button', { type: 'button', class: 'aj-boton' + (filtros.length ? ' principal' : ''), texto: filtros.length ? `Filtro (${filtros.length})…` : 'Filtrar…', onclick: () => editarFiltros() }),
        w ? h('button', { type: 'button', class: 'aj-boton', texto: 'Importar CSV…', onclick: async () => { await importarCsv(c, n); cargar(); } }) : null,
        w ? h('button', { type: 'button', class: 'aj-boton principal', texto: 'Insertar fila…', onclick: () => insertarFila() }) : null),
        h('div', { class: 'bd-barra' }, expr),
        filtros.length ? h('div', { class: 'bd-chips' }, ...filtros.map(f => h('code', { class: 'bd-chip', texto: condicionSql(f) })), h('button', { type: 'button', class: 'bd-lnk', texto: 'Quitar filtros', onclick: () => { filtros = []; pagina = 0; cargar(); } })) : null,
        nota ? h('p', { class: 'bd-nota pad', texto: nota }) : null, tabla.nodo, paginacion].filter(Boolean));
    }
    t.alMostrar = () => {};
    cuerpo.append(t.nodo); B.pestanas.push(t); pintarSub(); activar(t); t.listo = true;
    t.ir = v => { vistaActual = v; pintarSub(); cargar(); };
    t.filtrar = f => { filtros = f; pagina = 0; if (vistaActual !== 'datos') { vistaActual = 'datos'; pintarSub(); } cargar(); };
    t.insertar = () => (B.escritura.has(c.id) ? insertarFila() : aviso('Solo lectura', 'Activa la escritura en esta conexión para insertar filas.'));
    cargar().then(() => { if (op.insertar) t.insertar(); });
  }


  // ---------------------------------------------------------------- crear base, esquema y tabla
  return abrirTabla;
}
