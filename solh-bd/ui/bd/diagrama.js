/** Diagrama SVG de tablas y claves foráneas para el explorador de BD. */
import { cargando } from './cargando.js';
import { claseTipo, SIGNO } from './tipos.js';
export function crearDiagrama({ h, B, conexion, activar, cuerpo, exportarTexto, abrirTabla, collator, clave, literal, filas }) {
  const SVGNS = 'http://www.w3.org/2000/svg';
  const sv = (tag, attrs = {}, ...hijos) => { const e = document.createElementNS(SVGNS, tag); for (const [k, v] of Object.entries(attrs)) if (v != null) e.setAttribute(k, v); e.append(...hijos.flat().filter(x => x != null)); return e; };
  const COL = { caja: '#17202d', borde: '#3a4f69', cab: '#233a57', texto: '#dbe6f3', suave: '#8fa3b8', pk: '#f0b429', rel: '#5aa0ff' };

  // Llave de clave primaria dibujada con trazos: no depende de que haya una fuente de emoji (tampoco en el SVG exportado).
  const llave = (y, x = 6) => sv('path', { d: 'M7.5 4a3.5 3.5 0 1 0 0 7a3.5 3.5 0 1 0 0-7 M11 7.5h8 M16 7.5v3 M19 7.5v3.5', transform: `translate(${x} ${y})`, fill: 'none', stroke: COL.pk, 'stroke-width': '1.5', 'stroke-linecap': 'round' });

  // Icono del tipo de columna: texto corto, un reloj o una casilla.
  const iconoSvg = (tipo, x, y) => {
    const c = claseTipo(tipo), trazo = d => sv('path', { d, transform: `translate(${x + 2} ${y + 1})`, fill: 'none', stroke: COL.rel, 'stroke-width': '1.3' });
    if (c === 'fecha') return trazo('M6 0a6 6 0 1 0 0 12a6 6 0 1 0 0-12 M6 3v3h3');
    if (c === 'bool') return trazo('M0 0h12v12H0z M3 6l2.5 2.5L9 3');
    return sv('text', { x: String(x), y: String(y + 11), fill: COL.rel, 'font-size': '8' }, SIGNO[c]);
  };

  async function datosEsquema(c, n) {
    const op = { base: n.base || undefined, limite: 20000 };
    const X = c.motor === 'postgres' ? literal('postgres', n.esquema) : c.motor === 'mysql' ? literal('mysql', n.base) : '';
    let cols, pks = [], fks;
    if (c.motor === 'sqlite') {
      const r = await filas(c, `SELECT m.name, p.name, p.type, p.pk FROM sqlite_master m, pragma_table_info(m.name) p WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%' ORDER BY m.name, p.cid`, op);
      cols = r.map(f => [f[0], f[1], f[2]]); pks = r.filter(f => f[3] !== '0').map(f => [f[0], f[1]]);
      fks = (await filas(c, `SELECT m.name, f."from", f."table", f."to" FROM sqlite_master m, pragma_foreign_key_list(m.name) f WHERE m.type = 'table'`, op));
    } else {
      cols = await filas(c, `SELECT table_name, column_name, data_type FROM information_schema.columns WHERE table_schema = ${X} AND table_name IN (SELECT table_name FROM information_schema.tables WHERE table_schema = ${X} AND table_type = 'BASE TABLE') ORDER BY table_name, ordinal_position`, op);
      pks = await filas(c, `SELECT kcu.table_name, kcu.column_name FROM information_schema.table_constraints tc JOIN information_schema.key_column_usage kcu ON kcu.constraint_name = tc.constraint_name AND kcu.table_schema = tc.table_schema AND kcu.table_name = tc.table_name WHERE tc.constraint_type = 'PRIMARY KEY' AND tc.table_schema = ${X}`, op);
      fks = c.motor === 'postgres'
        ? await filas(c, `SELECT t.relname, (SELECT string_agg(a.attname, ',' ORDER BY k.o) FROM unnest(c.conkey) WITH ORDINALITY k(n, o) JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.n), rt.relname, (SELECT string_agg(a.attname, ',' ORDER BY k.o) FROM unnest(c.confkey) WITH ORDINALITY k(n, o) JOIN pg_attribute a ON a.attrelid = c.confrelid AND a.attnum = k.n) FROM pg_constraint c JOIN pg_class t ON t.oid = c.conrelid JOIN pg_namespace ns ON ns.oid = t.relnamespace JOIN pg_class rt ON rt.oid = c.confrelid WHERE c.contype = 'f' AND ns.nspname = ${X}`, op)
        : await filas(c, `SELECT table_name, GROUP_CONCAT(column_name ORDER BY ordinal_position), referenced_table_name, GROUP_CONCAT(referenced_column_name ORDER BY ordinal_position) FROM information_schema.key_column_usage WHERE table_schema = ${X} AND referenced_table_name IS NOT NULL GROUP BY constraint_name, table_name, referenced_table_name`, op);
    }
    return { cols, pks, fks };
  }

  function relaciones(tablas, fks) {
    const rel = [];
    for (const [de, dc, a, ac] of fks) {
      if (!tablas.has(de) || !tablas.has(a)) continue;
      const aCols = ac ? ac.split(',') : tablas.get(a).cols.filter(x => x.pk).map(x => x.n).slice(0, 1);
      rel.push({ de, dCols: dc.split(','), a, aCols });
    }
    return rel;
  }

  // Diagrama de una tabla: ella al centro, a la izquierda las que la referencian y a la derecha las que ella referencia.
  async function deTabla(destino, c, n, abrir) {
    const { cols, pks, fks } = await datosEsquema(c, n);
    const todas = new Map();
    for (const [tn, cn, tipo] of cols) { if (!todas.has(tn)) todas.set(tn, { nombre: tn, cols: [] }); todas.get(tn).cols.push({ n: cn, tipo, pk: false }); }
    for (const [tn, cn] of pks) { const col = todas.get(tn)?.cols.find(x => x.n === cn); if (col) col.pk = true; }
    const centro = todas.get(n.nombre);
    if (!centro) { destino.replaceChildren(h('p', { class: 'ed-vacio', texto: 'No hay diagrama para este objeto.' })); return; }
    const rel = relaciones(todas, fks).filter(r => r.de === n.nombre || r.a === n.nombre);
    const salen = [...new Set(rel.filter(r => r.de === n.nombre && r.a !== n.nombre).map(r => r.a))];
    const entran = [...new Set(rel.filter(r => r.a === n.nombre && r.de !== n.nombre).map(r => r.de))].filter(x => !salen.includes(x));
    const tablas = new Map([n.nombre, ...salen, ...entran].map(k => [k, todas.get(k)]));
    const W = 230, RH = 20, CAB = 30;
    for (const tb of tablas.values()) { tb.vis = tb.cols; tb.h = CAB + tb.cols.length * RH + 6; }
    const columna = (nombres, x) => { let y = 20; for (const k of nombres) { const tb = tablas.get(k); tb.x = x; tb.y = y; y += tb.h + 40; } };
    const xc = entran.length ? 20 + W + 110 : 20;
    columna(entran, 20); columna([n.nombre], xc); columna(salen, xc + W + 110);
    const svg = sv('svg', { xmlns: SVGNS, 'font-family': 'ui-sans-serif, system-ui, sans-serif', 'font-size': '12' });
    const capaRel = sv('g'), capaCajas = sv('g'); svg.append(capaRel, capaCajas);
    const ancla = (tb, col) => { const i = tb.vis.findIndex(x => x.n === col); return tb.y + (i >= 0 ? CAB + i * RH + RH / 2 : CAB / 2); };
    for (const r of rel) {
      const A = tablas.get(r.de), Z = tablas.get(r.a), ya = ancla(A, r.dCols[0]), yz = ancla(Z, r.aCols[0]);
      const derecha = A.x < Z.x, xa = derecha || A === Z ? A.x + W : A.x, xz = A === Z ? Z.x + W : derecha ? Z.x : Z.x + W, k = A === Z ? 60 : derecha ? 55 : -55;
      capaRel.append(sv('g', {}, sv('title', {}, `${r.de}(${r.dCols.join(', ')}) → ${r.a}(${r.aCols.join(', ')})`),
        sv('path', { d: `M${xa} ${ya} C${xa + k} ${ya} ${xz + (A === Z ? k : -k)} ${yz} ${xz} ${yz}`, fill: 'none', stroke: COL.rel, 'stroke-width': '1.5' }),
        sv('circle', { cx: String(xa), cy: String(ya), r: '4', fill: COL.rel }), sv('path', { d: `M${xz - 5} ${yz}l5 -5l5 5l-5 5z`, fill: COL.caja, stroke: COL.rel })));
    }
    for (const tb of tablas.values()) {
      const g = sv('g', { transform: `translate(${tb.x} ${tb.y})`, style: 'cursor:pointer' });
      g.append(sv('rect', { width: W, height: tb.h, rx: '8', fill: COL.caja, stroke: tb === centro ? '#f08a3c' : COL.borde, 'stroke-width': tb === centro ? '2' : '1' }),
        sv('path', { d: `M0 ${CAB} V8 a8 8 0 0 1 8 -8 H${W - 8} a8 8 0 0 1 8 8 V${CAB}z`, fill: tb === centro ? '#b85a1e' : COL.cab }),
        sv('text', { x: '10', y: String(CAB / 2 + 4), fill: COL.texto, 'font-weight': '700' }, tb.nombre.length > 28 ? tb.nombre.slice(0, 27) + '…' : tb.nombre),
        ...tb.cols.map((col, i) => sv('g', {}, iconoSvg(col.tipo, 8, CAB + i * RH + 3), sv('text', { x: '32', y: String(CAB + i * RH + 14), fill: col.pk ? COL.pk : COL.texto, 'font-weight': col.pk ? '700' : null }, col.n.length > 26 ? col.n.slice(0, 25) + '…' : col.n), col.pk ? llave(CAB + i * RH + 2, W - 32) : null)));
      if (tb !== centro) g.addEventListener('dblclick', () => abrir({ tipo: 'tabla', motor: c.motor, conexion: c.id, base: n.base ?? '', esquema: n.esquema ?? '', nombre: tb.nombre, vista: false, tamano: 0, filas: 0, clave: clave('t', c.id, n.base ?? '', n.esquema ?? '', tb.nombre) }));
      capaCajas.append(g);
    }
    const ancho = Math.max(...[...tablas.values()].map(x => x.x + W)) + 80, alto = Math.max(...[...tablas.values()].map(x => x.y + x.h)) + 40;
    svg.setAttribute('viewBox', `0 0 ${ancho} ${alto}`); svg.setAttribute('width', String(ancho)); svg.setAttribute('height', String(alto));
    destino.replaceChildren(h('div', { class: 'bd-diagrama-lienzo' }, svg));
  }

  async function abrirDiagrama(n) {
    const clv = clave('d', n.clave);
    const existente = B.pestanas.find(t => t.clave === clv);
    if (existente) { activar(existente); return; }
    const c = conexion(n.conexion);
    const t = { tipo: 'diagrama', conexion: c.id, clave: clv, titulo: `Relaciones · ${n.nombre}` };
    const lienzo = h('div', { class: 'bd-diagrama-lienzo' }, cargando(h, 'Leyendo el esquema…'));
    let zoom = 1, svg = null, ajustar = () => {};
    const bZ = (texto, titulo, f) => h('button', { type: 'button', class: 'aj-boton', texto, title: titulo, 'aria-label': titulo, onclick: f });
    const info = h('span', { class: 'bd-base-etq' });
    t.nodo = h('div', { class: 'bd-tabla bd-diagrama' }, h('div', { class: 'bd-barra' }, h('b', { class: 'bd-tabla-nombre', texto: 'Relaciones' }), info, h('span', { class: 'bd-sep' }),
      bZ('−', 'Alejar', () => { zoom = Math.max(.25, zoom / 1.25); ajustar(); }), bZ('+', 'Acercar', () => { zoom = Math.min(3, zoom * 1.25); ajustar(); }), bZ('100%', 'Tamaño real', () => { zoom = 1; ajustar(); }),
      bZ('Exportar SVG…', 'Exportar el diagrama como SVG', () => { if (svg) exportarTexto({ texto: '<?xml version="1.0" encoding="UTF-8"?>\n' + svg.outerHTML, nombre: 'relaciones.svg', titulo: 'Exportar el diagrama', resumen: 'Imagen SVG' }); })), lienzo);
    t.alMostrar = () => {};
    cuerpo.append(t.nodo); B.pestanas.push(t); activar(t);
    try {
      const { cols, pks, fks } = await datosEsquema(c, n);
      const tablas = new Map();
      for (const [tn, cn, tipo] of cols) { if (!tablas.has(tn)) tablas.set(tn, { nombre: tn, cols: [] }); tablas.get(tn).cols.push({ n: cn, tipo, pk: false }); }
      for (const [tn, cn] of pks) tablas.get(tn)?.cols.find(x => x.n === cn) && (tablas.get(tn).cols.find(x => x.n === cn).pk = true);
      const rel = relaciones(tablas, fks);
      if (!tablas.size) { lienzo.replaceChildren(h('p', { class: 'ed-vacio', texto: 'No hay tablas en este esquema.' })); return; }
      info.textContent = `${tablas.size} tabla${tablas.size === 1 ? '' : 's'} · ${rel.length} ${rel.length === 1 ? 'relación' : 'relaciones'} · arrastra las tablas; doble clic en el título abre la tabla`;
      // ---- distribución: las más conectadas primero, en cuadrícula
      const W = 230, RH = 20, CAB = 30, MAXF = 14;
      const grado = new Map([...tablas.keys()].map(k => [k, 0])); for (const r of rel) { grado.set(r.de, grado.get(r.de) + 1); grado.set(r.a, grado.get(r.a) + 1); }
      const orden = [...tablas.values()].sort((a, b) => grado.get(b.nombre) - grado.get(a.nombre) || collator.compare(a.nombre, b.nombre));
      const ncol = Math.max(1, Math.ceil(Math.sqrt(orden.length * 1.3)));
      let y0 = 20;
      for (let i = 0; i < orden.length; i += ncol) {
        const fila = orden.slice(i, i + ncol); let alto = 0;
        fila.forEach((tb, k) => { tb.vis = tb.cols.slice(0, MAXF); tb.h = CAB + tb.vis.length * RH + (tb.cols.length > MAXF ? RH : 0) + 6; tb.x = 20 + k * (W + 110); tb.y = y0; alto = Math.max(alto, tb.h); });
        y0 += alto + 70;
      }
      svg = sv('svg', { xmlns: SVGNS, 'font-family': 'ui-sans-serif, system-ui, sans-serif', 'font-size': '12' });
      const capaRel = sv('g'), capaCajas = sv('g');
      svg.append(sv('defs', {}, sv('marker', { id: 'bd-flecha', viewBox: '0 0 10 10', refX: '9', refY: '5', markerWidth: '8', markerHeight: '8', orient: 'auto-start-reverse' }, sv('path', { d: 'M0 0L10 5L0 10z', fill: COL.rel }))), capaRel, capaCajas);
      const ancla = (tb, col) => { const i = tb.vis.findIndex(x => x.n === col); return tb.y + (i >= 0 ? CAB + i * RH + RH / 2 : CAB / 2); };
      function dibujarRel() {
        capaRel.replaceChildren(...rel.map(r => {
          const A = tablas.get(r.de), Z = tablas.get(r.a);
          const ya = ancla(A, r.dCols[0]), yz = ancla(Z, r.aCols[0]);
          let xa, xz, ca, cz;
          if (A === Z) { xa = A.x + W; xz = A.x + W; ca = 60; cz = 60; }
          else if (A.x + W + 30 <= Z.x) { xa = A.x + W; xz = Z.x; ca = cz = Math.max(40, (Z.x - A.x - W) / 2); }
          else if (Z.x + W + 30 <= A.x) { xa = A.x; xz = Z.x + W; ca = cz = -Math.max(40, (A.x - Z.x - W) / 2); }
          else { xa = A.x + W; xz = Z.x + W; ca = cz = 50; }
          const d = `M${xa} ${ya} C${xa + ca} ${ya} ${xz + cz} ${yz} ${xz} ${yz}`;
          const linea = sv('path', { d, fill: 'none', stroke: COL.rel, 'stroke-width': '1.5', 'stroke-opacity': '.8', 'marker-end': 'url(#bd-flecha)' });
          const g = sv('g', { class: 'bd-rel' }, sv('title', {}, `${r.de}(${r.dCols.join(', ')}) → ${r.a}(${r.aCols.join(', ')})`), linea, sv('path', { d, fill: 'none', stroke: 'transparent', 'stroke-width': '10' }));
          return g;
        }));
      }
      function medir() {
        const ancho = Math.max(...orden.map(x => x.x + W)) + 40, alto = Math.max(...orden.map(x => x.y + x.h)) + 40;
        svg.setAttribute('viewBox', `0 0 ${ancho} ${alto}`); svg.setAttribute('width', String(ancho * zoom)); svg.setAttribute('height', String(alto * zoom));
      }
      ajustar = medir;
      const cajas = new Map();
      for (const tb of orden) {
        const g = sv('g', { style: 'cursor:grab' });
        const nodoTabla = { tipo: 'tabla', motor: c.motor, conexion: c.id, base: n.base ?? '', esquema: n.esquema ?? '', nombre: tb.nombre, vista: false, tamano: 0, filas: 0, clave: clave('t', c.id, n.base ?? '', n.esquema ?? '', tb.nombre) };
        g.append(sv('rect', { width: W, height: tb.h, rx: '8', fill: COL.caja, stroke: COL.borde }), sv('path', { d: `M0 ${CAB} V8 a8 8 0 0 1 8 -8 H${W - 8} a8 8 0 0 1 8 8 V${CAB}z`, fill: COL.cab }),
          sv('text', { x: '10', y: String(CAB / 2 + 4), fill: COL.texto, 'font-weight': '700' }, tb.nombre.length > 28 ? tb.nombre.slice(0, 27) + '…' : tb.nombre),
          ...tb.vis.map((col, i) => sv('g', {}, col.pk ? llave(CAB + i * RH + 2) : null, sv('text', { x: col.pk ? '29' : '10', y: String(CAB + i * RH + 14), fill: col.pk ? COL.pk : COL.texto }, (col.n.length > 20 ? col.n.slice(0, 19) + '…' : col.n)),
            sv('text', { x: String(W - 10), y: String(CAB + i * RH + 14), 'text-anchor': 'end', fill: COL.suave, 'font-size': '10.5' }, (col.tipo ?? '').slice(0, 16)))),
          tb.cols.length > MAXF ? sv('text', { x: '10', y: String(CAB + MAXF * RH + 14), fill: COL.suave }, `… y ${tb.cols.length - MAXF} más`) : null);
        const mover = () => g.setAttribute('transform', `translate(${tb.x} ${tb.y})`); mover();
        g.addEventListener('dblclick', () => abrirTabla(nodoTabla));
        g.addEventListener('pointerdown', e => {
          if (e.button !== 0) return;
          e.preventDefault(); g.setPointerCapture(e.pointerId); g.style.cursor = 'grabbing';
          const px = e.clientX, py = e.clientY, x0 = tb.x, y0b = tb.y;
          const mueve = ev => { tb.x = Math.max(0, x0 + (ev.clientX - px) / zoom); tb.y = Math.max(0, y0b + (ev.clientY - py) / zoom); mover(); dibujarRel(); medir(); };
          const suelta = () => { g.style.cursor = 'grab'; g.removeEventListener('pointermove', mueve); g.removeEventListener('pointerup', suelta); g.removeEventListener('pointercancel', suelta); };
          g.addEventListener('pointermove', mueve); g.addEventListener('pointerup', suelta); g.addEventListener('pointercancel', suelta);
        });
        cajas.set(tb.nombre, g); capaCajas.append(g);
      }
      dibujarRel(); medir();
      lienzo.replaceChildren(svg);
      t.relaciones = rel.length; t.tablas = tablas.size;
    } catch (e) { lienzo.replaceChildren(h('div', { class: 'bd-error' }, e.message)); }
  }


  abrirDiagrama.deTabla = deTabla;
  return abrirDiagrama;
}
