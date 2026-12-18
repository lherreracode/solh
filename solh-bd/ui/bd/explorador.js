/** Explorador de esquemas, objetos SQL y vistas de tablas. */
import { cargando } from './cargando.js';
export function crearExploradorBd({ B, h, MOTORES, cuerpo, collator, filas, literal, tablaSql, clave, abrirTabla, activar, crearTabla, exportarVarias, importarSql, importarCsv, refrescarPadre, aviso, modal, exportarTexto, exportarCsv, bytes, confirmar, alternarEscritura, conexion, cargarHijos, pintarArbol, cerrarPestana, ejecutar, aplicarSqlEn, abrirDiagrama }) {
  // ---------------------------------------------------------------- rutinas, disparadores y eventos (solo lectura)
  const SECCIONES_OBJ = { rutinas: 'Rutinas', disparadores: 'Disparadores', eventos: 'Eventos' };
  async function objetosDe(c, n, tipo) {
    const op = { base: n.base || undefined, limite: 5000 };
    if (c.motor === 'postgres') {
      const X = literal('postgres', n.esquema);
      if (tipo === 'rutinas') return (await filas(c, `SELECT p.proname, CASE p.prokind WHEN 'p' THEN 'procedimiento' ELSE 'función' END, pg_get_function_identity_arguments(p.oid), pg_get_functiondef(p.oid) FROM pg_proc p JOIN pg_namespace ns ON ns.oid = p.pronamespace WHERE ns.nspname = ${X} AND p.prokind IN ('f','p') ORDER BY 1`, op)).map(f => ({ nombre: f[0], tipo: f[1], detalle: `(${f[2]})`, definicion: f[3] }));
      if (tipo === 'disparadores') return (await filas(c, `SELECT t.tgname, c.relname, pg_get_triggerdef(t.oid) FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid JOIN pg_namespace ns ON ns.oid = c.relnamespace WHERE NOT t.tgisinternal AND ns.nspname = ${X} ORDER BY 1`, op)).map(f => ({ nombre: f[0], tipo: 'disparador', detalle: `en ${f[1]}`, definicion: f[2] }));
      return [];
    }
    if (c.motor === 'mysql') {
      const X = literal('mysql', n.base);
      if (tipo === 'rutinas') return (await filas(c, `SELECT routine_name, routine_type FROM information_schema.routines WHERE routine_schema = ${X} ORDER BY 1`, op)).map(f => ({ nombre: f[0], tipo: f[1] === 'PROCEDURE' ? 'procedimiento' : 'función', detalle: '', cargar: async () => { const r = await filas(c, `SHOW CREATE ${f[1]} ${tablaSql({ ...n, nombre: f[0] })}`, op); return r[0]?.[2] ?? ''; } }));
      if (tipo === 'disparadores') return (await filas(c, `SELECT trigger_name, event_object_table, action_timing, event_manipulation FROM information_schema.triggers WHERE trigger_schema = ${X} ORDER BY 1`, op)).map(f => ({ nombre: f[0], tipo: 'disparador', detalle: `${f[2]} ${f[3]} en ${f[1]}`, cargar: async () => { const r = await filas(c, `SHOW CREATE TRIGGER ${tablaSql({ ...n, nombre: f[0] })}`, op); return r[0]?.[2] ?? ''; } }));
      return (await filas(c, `SELECT event_name, status, COALESCE(CONCAT('cada ', interval_value, ' ', interval_field), CONCAT('el ', execute_at)) FROM information_schema.events WHERE event_schema = ${X} ORDER BY 1`, op)).map(f => ({ nombre: f[0], tipo: f[1] === 'ENABLED' ? 'activo' : 'desactivado', detalle: f[2] ?? '', cargar: async () => { const r = await filas(c, `SHOW CREATE EVENT ${tablaSql({ ...n, nombre: f[0] })}`, op); return r[0]?.[3] ?? ''; } }));
    }
    if (tipo === 'disparadores') return (await filas(c, "SELECT name, tbl_name, sql FROM sqlite_master WHERE type = 'trigger' ORDER BY name", op)).map(f => ({ nombre: f[0], tipo: 'disparador', detalle: `en ${f[1]}`, definicion: f[2] }));
    return [];
  }
  const OBJ_SOPORTADO = { postgres: ['rutinas', 'disparadores'], mysql: ['rutinas', 'disparadores', 'eventos'], sqlite: ['disparadores'] };

  // ---------------------------------------------------------------- vista de una base (tablas con filas, tamaño y acciones)
  const NOMBRE_RELKIND = { r: 'tabla', p: 'tabla particionada', f: 'tabla foránea', v: 'vista', m: 'vista materializada' };
  async function detalleTablas(c, n) {
    const op = { base: n.base || undefined, limite: 20000 };
    const base = { tipo: 'tabla', motor: c.motor, conexion: c.id, base: n.base ?? '', esquema: n.esquema ?? '' };
    const mk = (nombre, extra) => ({ ...base, nombre, filas: 0, tamano: 0, residuo: 0, exacto: false, motorTabla: '', cotejamiento: '', kind: 'tabla', ...extra, clave: clave('t', c.id, base.base, base.esquema, nombre) });
    if (c.motor === 'postgres') {
      const r = await filas(c, `SELECT c.relname, c.relkind, c.reltuples::bigint, pg_total_relation_size(c.oid) FROM pg_class c JOIN pg_namespace ns ON ns.oid = c.relnamespace WHERE ns.nspname = ${literal('postgres', n.esquema)} AND c.relkind IN ('r','v','m','p','f') ORDER BY 1`, op);
      return r.map(f => mk(f[0], { kind: NOMBRE_RELKIND[f[1]] ?? 'tabla', vista: f[1] === 'v' || f[1] === 'm', relkind: f[1], filas: f[1] === 'v' ? null : Math.max(0, Number(f[2])), estimado: f[1] !== 'v', tamano: Number(f[3]) }));
    }
    if (c.motor === 'mysql') {
      const r = await filas(c, `SELECT table_name, table_type, engine, table_collation, table_rows, COALESCE(data_length + index_length, 0), COALESCE(data_free, 0) FROM information_schema.tables WHERE table_schema = ${literal('mysql', n.base)} ORDER BY 1`, op);
      return r.map(f => mk(f[0], { kind: f[1] === 'VIEW' ? 'vista' : 'tabla', vista: f[1] === 'VIEW', motorTabla: f[2] ?? '', cotejamiento: f[3] ?? '', filas: f[1] === 'VIEW' ? null : Number(f[4]) || 0, estimado: f[1] !== 'VIEW' && !!f[2] && f[2] !== 'MyISAM', tamano: Number(f[5]), residuo: Number(f[6]) }));
    }
    const r = await filas(c, "SELECT name, type FROM sqlite_master WHERE type IN ('table','view') AND name NOT LIKE 'sqlite_%' ORDER BY name", op);
    return r.map(f => mk(f[0], { kind: f[1] === 'view' ? 'vista' : 'tabla', vista: f[1] === 'view', filas: null, estimado: false }));
  }

  async function contarExactas(c, n, tablasLista) {
    const op = { base: n.base || undefined, limite: 20000 };
    for (let i = 0; i < tablasLista.length; i += 40) {
      const lote = tablasLista.slice(i, i + 40);
      const sql = lote.map(t => `SELECT ${literal(c.motor, t.nombre)}, COUNT(*) FROM ${tablaSql(t)}`).join(' UNION ALL ');
      const r = await filas(c, sql, { ...op, tiempo_max: 120 });
      for (const [nombre, k] of r) { const t = lote.find(x => x.nombre === nombre); if (t) { t.filas = Number(k); t.exacto = true; t.estimado = false; } }
    }
  }

  async function abrirVista(n) {
    const clv = clave('v', n.clave);
    const existente = B.pestanas.find(t => t.clave === clv);
    if (existente) { activar(existente); existente.recargar(); return; }
    const c = conexion(n.conexion);
    const nombreVista = n.tipo === 'conexion' ? n.nombre : n.nombre;
    const t = { tipo: 'vista', conexion: c.id, clave: clv, titulo: nombreVista };
    let lista = [], filtro = '', orden = { k: 'nombre', asc: true }, seccion = 'tablas'; const sel = new Set();
    const barraSup = h('div', { class: 'bd-barra' }), barraLote = h('div', { class: 'bd-barra bd-lote', hidden: true }), cont = h('div', { class: 'bd-vb-cont' }), pieVista = h('div', { class: 'bd-vb-pie' });
    const bEsc = h('button', { type: 'button', class: 'aj-boton bd-escritura', onclick: () => alternarEscritura(c) });
    const subtabs = h('div', { class: 'ed-lat-tabs', role: 'tablist' });
    const pintarSubs = () => subtabs.replaceChildren(...[['tablas', 'Tablas'], ...OBJ_SOPORTADO[c.motor].map(k => [k, SECCIONES_OBJ[k]])].map(([id, texto]) => h('button', { type: 'button', role: 'tab', 'aria-selected': String(seccion === id), onclick: () => { seccion = id; pintarSubs(); recargar(); }, texto })));
    t.nodo = h('div', { class: 'bd-tabla' }, barraSup, subtabs, barraLote, cont, pieVista);
    t.pintarBarra = () => { const w = B.escritura.has(c.id); bEsc.textContent = w ? '✎ Escritura activa' : 'Solo lectura'; bEsc.classList.toggle('activa', w); if (t.listo) pintar(); };
    const nodoDe = x => x;
    const sinDatos = texto => h('div', { class: 'ed-vacio' }, h('p', { texto }));
    const visibles = () => {
      const f = filtro.toLowerCase();
      const v = lista.filter(x => !f || x.nombre.toLowerCase().includes(f));
      const k = orden.k, num = ['filas', 'tamano', 'residuo'].includes(k);
      return v.sort((a, b) => { const r = num ? (a[k] ?? -1) - (b[k] ?? -1) : collator.compare(String(a[k] ?? ''), String(b[k] ?? '')); return orden.asc ? r : -r; });
    };
    const sqlVaciar = x => (c.motor === 'sqlite' ? `DELETE FROM ${tablaSql(x)}` : `TRUNCATE TABLE ${tablaSql(x)}`);
    const sqlBorrar = x => `DROP ${x.relkind === 'm' ? 'MATERIALIZED VIEW' : x.vista ? 'VIEW' : 'TABLE'} ${tablaSql(x)}`;
    async function lote(titulo, items, sqlDe, peligro, alOk) {
      if (!items.length) return;
      const sql = items.map(sqlDe).join(';\n');
      if (await aplicarSqlEn(c, n.base, titulo, sql, { peligro })) { await alOk?.(items); await recargar(); }
    }
    const vaciar = items => lote(items.length === 1 ? `Vaciar «${items[0].nombre}»` : `Vaciar ${items.length} tablas`, items.filter(x => !x.vista), sqlVaciar, true);
    const borrar = items => lote(items.length === 1 ? `Eliminar «${items[0].nombre}»` : `Eliminar ${items.length} tablas`, items, sqlBorrar, true, async hechos => {
      for (const x of hechos) { sel.delete(x.nombre); for (const p of [...B.pestanas]) if (p.clave === x.clave) cerrarPestana(p, true); }
      await refrescarPadre(n);
    });
    const enlace = (texto, f, peligro = false, desactivado = false) => h('button', { type: 'button', class: 'bd-lnk' + (peligro ? ' peligro' : ''), texto, disabled: desactivado || null, onclick: e => { e.stopPropagation(); f(); } });

    function pintar() {
      if (seccion !== 'tablas') return;
      const v = visibles(), w = B.escritura.has(c.id);
      const cab = (k, texto, num) => h('th', { class: (num ? 'num ' : '') + 'bd-ord-th', title: 'Ordenar', 'aria-sort': orden.k === k ? (orden.asc ? 'ascending' : 'descending') : null, onclick: () => { orden = orden.k === k ? { k, asc: !orden.asc } : { k, asc: true }; pintar(); } }, texto, orden.k === k ? h('span', { class: 'bd-ord', texto: orden.asc ? ' ▲' : ' ▼' }) : null);
      const todos = h('input', { type: 'checkbox', 'aria-label': 'Seleccionar todas las tablas visibles', checked: v.length > 0 && v.every(x => sel.has(x.nombre)), onchange: e => { for (const x of v) e.target.checked ? sel.add(x.nombre) : sel.delete(x.nombre); pintar(); } });
      const mysql = c.motor === 'mysql';
      const filasDom = v.map(x => h('tr', { class: sel.has(x.nombre) ? 'sel' : '' },
        h('td', { class: 'bd-chk' }, h('input', { type: 'checkbox', 'aria-label': `Seleccionar ${x.nombre}`, checked: sel.has(x.nombre), onchange: e => { e.target.checked ? sel.add(x.nombre) : sel.delete(x.nombre); pintar(); } })),
        h('td', { class: 'dk-nombre' }, h('button', { type: 'button', class: 'bd-lnk bd-nombre', texto: x.nombre, onclick: () => abrirTabla(nodoDe(x)) }), x.vista ? h('small', { class: 'bd-vista-etq', texto: ' vista' }) : null),
        h('td', { class: 'bd-acc-fila' }, enlace('Examinar', () => abrirTabla(nodoDe(x), { vista: 'datos' })), enlace('Estructura', () => abrirTabla(nodoDe(x), { vista: 'estructura' })), enlace('Insertar', () => abrirTabla(nodoDe(x), { insertar: true }), false, x.vista),
          enlace('Vaciar', () => vaciar([x]), true, x.vista), enlace('Eliminar', () => borrar([x]), true)),
        h('td', { class: 'num', title: x.exacto ? 'Cantidad exacta' : x.estimado ? 'Estimación del motor; usa «Contar filas exactas»' : '' }, x.filas == null ? '—' : (x.estimado && !x.exacto ? '~' : '') + x.filas.toLocaleString('es')),
        h('td', { texto: mysql ? x.motorTabla || (x.vista ? 'vista' : '') : x.kind }),
        mysql ? h('td', { texto: x.cotejamiento || '—' }) : null,
        h('td', { class: 'num', texto: x.tamano ? bytes(x.tamano) : '—' }),
        mysql ? h('td', { class: 'num', texto: x.residuo ? bytes(x.residuo) : '—' }) : null));
      cont.replaceChildren(v.length ? h('div', { class: 'dk-scroll' }, h('table', { class: 'bd-grilla dk-tabla' }, h('thead', {}, h('tr', {}, h('th', { class: 'bd-chk' }, todos), cab('nombre', 'Tabla'), h('th', { texto: 'Acción' }), cab('filas', 'Filas', true), cab(mysql ? 'motorTabla' : 'kind', mysql ? 'Tipo' : 'Clase'), mysql ? cab('cotejamiento', 'Cotejamiento') : null, cab('tamano', 'Tamaño', true), mysql ? cab('residuo', 'Residuo a depurar', true) : null)), h('tbody', {}, ...filasDom)))
        : sinDatos(lista.length ? 'Ninguna tabla coincide con el filtro.' : 'No hay tablas en este esquema.'));
      const elegidas = lista.filter(x => sel.has(x.nombre));
      barraLote.hidden = !elegidas.length;
      barraLote.replaceChildren(h('b', { texto: `${elegidas.length} seleccionada${elegidas.length === 1 ? '' : 's'}` }), boton('Vaciar…', () => vaciar(elegidas), 'peligro', !w || elegidas.every(x => x.vista)), boton('Eliminar…', () => borrar(elegidas), 'peligro', !w),
        boton('Quitar la selección', () => { sel.clear(); pintar(); }), ...(w ? [] : [h('small', { class: 'bd-nota', texto: 'Activa la escritura para vaciar o eliminar.' })]));
      const totalFilas = lista.reduce((a, x) => a + (x.filas ?? 0), 0), totalTam = lista.reduce((a, x) => a + (x.tamano ?? 0), 0);
      pieVista.textContent = `${lista.length} tabla${lista.length === 1 ? '' : 's'}${v.length !== lista.length ? ` (${v.length} visibles)` : ''} · ${totalFilas.toLocaleString('es')} filas${lista.some(x => x.estimado && !x.exacto) ? ' (estimadas)' : ''}${totalTam ? ' · ' + bytes(totalTam) : ''}`;
    }
    const boton = (texto, f, clase = '', desactivado = false) => h('button', { type: 'button', class: 'aj-boton ' + clase, texto, disabled: desactivado || null, onclick: f });
    async function pintarObjetos() {
      barraLote.hidden = true; pieVista.textContent = '';
      cont.replaceChildren(cargando(h, 'Leyendo…'));
      const objs = await objetosDe(c, n, seccion);
      pieVista.textContent = `${objs.length} ${SECCIONES_OBJ[seccion].toLowerCase()}`;
      cont.replaceChildren(objs.length ? h('div', { class: 'dk-scroll' }, h('table', { class: 'bd-grilla dk-tabla' }, h('thead', {}, h('tr', {}, h('th', { texto: 'Nombre' }), h('th', { texto: 'Tipo' }), h('th', { texto: 'Detalle' }), h('th', { texto: '' }))),
        h('tbody', {}, ...objs.map(o => h('tr', {}, h('td', { class: 'dk-nombre', texto: o.nombre }), h('td', { texto: o.tipo }), h('td', { texto: o.detalle }), h('td', {}, enlace('Ver definición', async () => {
          let d = o.definicion; try { d ??= await o.cargar(); } catch (e) { d = e.message; }
          await modal({ titulo: `${o.tipo} · ${o.nombre}`, ancho: 760, cuerpoNodo: h('pre', { class: 'ed-lsp-salida bd-sql-prev', texto: d || '(sin definición disponible)' }), botones: [{ texto: 'Copiar', valor: 'c' }, { texto: 'Cerrar', valor: null, principal: true }] }).then(r => { if (r === 'c') navigator.clipboard?.writeText(d); });
        })))))))
        : sinDatos(`No hay ${SECCIONES_OBJ[seccion].toLowerCase()} en ${nombreVista}.`));
    }
    async function recargar() {
      if (seccion !== 'tablas') { try { await pintarObjetos(); } catch (e) { cont.replaceChildren(h('div', { class: 'bd-error' }, e.message)); } return; }
      try { lista = await detalleTablas(c, n); const nombres = new Set(lista.map(x => x.nombre)); for (const k of [...sel]) if (!nombres.has(k)) sel.delete(k); if (c.motor === 'sqlite') await contarExactas(c, n, lista); pintar(); }
      catch (e) { cont.replaceChildren(h('div', { class: 'bd-error' }, e.message)); }
    }
    t.recargar = recargar;
    const campoFiltro = h('input', { class: 'aj-campo dk-filtro', type: 'search', placeholder: 'Que contengan la palabra…', 'aria-label': 'Filtrar tablas', oninput: e => { filtro = e.target.value.trim(); pintar(); } });
    barraSup.replaceChildren(h('b', { class: 'bd-tabla-nombre', texto: nombreVista }), h('span', { class: 'bd-base-etq', texto: MOTORES[c.motor].nombre }), campoFiltro, h('span', { class: 'bd-sep' }),
      boton('Nueva tabla…', async () => { if (await crearTabla(c, n)) { await recargar(); await refrescarPadre(n); } }), boton('Exportar SQL…', () => { const el = lista.filter(x => sel.has(x.nombre)); exportarVarias(c, el.length ? el : visibles(), `${nombreVista}`, nombreVista.replace(/[^\w.-]+/g, '_')); }), boton('Importar SQL…', async () => { await importarSql(c, n.base); await recargar(); }), boton('Actualizar', () => recargar()), boton('Contar filas exactas', async () => { try { await contarExactas(c, n, lista); pintar(); } catch (e) { await aviso('No se pudo contar', e.message); } }), boton('Diagrama', () => abrirDiagrama(n)), bEsc);
    t.pintarBarra();
    t.alMostrar = () => {};
    cuerpo.append(t.nodo); B.pestanas.push(t); activar(t); t.listo = true; pintarSubs();
    cont.replaceChildren(cargando(h, 'Leyendo las tablas…')); await recargar();
  }


  return { objetosDe, detalleTablas, contarExactas, abrirVista };
}
