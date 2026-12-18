// Bases de datos: PostgreSQL, MySQL/MariaDB y SQLite. Todo es de solo lectura por omisión; escribir se activa a propósito,
// conexión por conexión y solo durante la sesión. Los datos y las claves viajan solo entre el navegador y `solhd` (loopback).
import { api } from '../../api.js';
import { h, ico, almacen, bytes } from '../../dom.js';
// CodeMirror es el del Editor, que viene con el núcleo de SOLH (solh-base) en apps/editor/.
import { CM, extensiones, cargarLenguaje } from '../editor/editor-cm.js';
import { crearDialogos } from '../../dialogos.js';
import { elegirRutas } from '../../dialogo-archivos.js';
import { comillas, literal, tablaSql, destructivas } from './bd/sql.js';
import { csvDe } from './bd/csv.js';
import { crearRenderResultados } from './bd/resultados.js';
import { crearDiagrama } from './bd/diagrama.js';
import { crearExportacionSql } from './bd/exportar.js';
import { crearEditorTabla } from './bd/editor.js';
import { crearConexiones } from './bd/conexiones.js';
import { crearOperaciones } from './bd/operaciones.js';
import { crearExploradorBd } from './bd/explorador.js';
import { cargando } from './bd/cargando.js';
import { errorNodo } from './bd/error-nodo.js';
import { crearCarpetasEsquema } from './bd/carpetas-esquema.js';

const MOTORES = { postgres: { nombre: 'PostgreSQL', puerto: 5432, letra: 'PG' }, mysql: { nombre: 'MySQL / MariaDB', puerto: 3306, letra: 'My' }, sqlite: { nombre: 'SQLite', puerto: 0, letra: 'SQ' }, oracle: { nombre: 'Oracle', puerto: 1521, letra: 'OR' } };
const collator = new Intl.Collator('es', { numeric: true, sensitivity: 'base' });
const numerico = v => v !== null && /^-?\d+(\.\d+)?$/.test(v);
const PAGINA = 500; // filas que se dibujan de una vez



export async function montar(contenedor) {
  const B = { conexiones: [], nodos: new Map(), abiertos: new Set(), carpetasCerradas: new Set(), carpetasVistas: new Set(), pestanas: [], activa: null, escritura: new Set(), seleccion: null, casa: '/', ejec: 0 };

  const arbol = h('div', { class: 'bd-arbol', role: 'tree', 'aria-label': 'Conexiones y tablas' });
  const filtroArbol = h('input', { class: 'aj-campo bd-filtro-arbol', type: 'search', placeholder: 'Filtrar tablas…', 'aria-label': 'Filtrar tablas del explorador', oninput: e => { B.filtro = e.target.value.trim().toLowerCase(); pintarArbol(); } });
  const cab = h('div', { class: 'bd-lat-cab' });
  const pie = h('div', { class: 'bd-lat-pie' }, h('button', { type: 'button', class: 'aj-boton', texto: 'Exportar…', title: 'Guardar conexiones en un respaldo de SOLH o de DBeaver', onclick: () => exportarConexiones() }),
    h('button', { type: 'button', class: 'aj-boton', texto: 'Importar…', title: 'Importar conexiones desde un respaldo de SOLH o de DBeaver', onclick: () => importarConexiones() }));
  const lateral = h('aside', { class: 'bd-lateral' }, cab, h('div', { class: 'bd-filtro-caja' }, filtroArbol), arbol, pie);
  const tabs = h('div', { class: 'ed-tabs bd-tabs', role: 'tablist', 'aria-label': 'Consultas y tablas abiertas' });
  const cuerpo = h('div', { class: 'bd-cuerpo' });
  const principal = h('section', { class: 'bd-principal' }, tabs, cuerpo);
  const raiz = h('div', { class: 'bd' }, lateral, principal);
  contenedor.replaceChildren(raiz);
  const { modal, confirmar, aviso, pedirTexto } = crearDialogos(raiz, () => arbol);

  const decir = (nodo, texto, clase = '') => { nodo.className = nodo.className.replace(/\b(ok|error)\b/g, '').trim() + (clase ? ' ' + clase : ''); nodo.textContent = texto; };

  // ---------------------------------------------------------------- conexiones
  const conexion = id => B.conexiones.find(c => c.id === id);

  // ---------------------------------------------------------------- explorador
  const clave = (...p) => p.join('\u0001');
  function nodoConexion(c) { return { tipo: 'conexion', motor: c.motor, conexion: c.id, nombre: c.nombre, clave: clave('c', c.id) }; }

  async function cargarHijos(n) {
    const c = conexion(n.conexion);
    const e = B.nodos.get(n.clave) ?? {};
    if (e.hijos || e.cargando) return;
    B.nodos.set(n.clave, { cargando: true }); pintarArbol();
    try {
      let hijos = [];
      if (n.tipo === 'conexion' && c.motor === 'sqlite') hijos = await tablas(c, n, '');
      else if (n.tipo === 'conexion' && c.motor === 'oracle') {
        const sql = "SELECT DISTINCT OWNER FROM ALL_OBJECTS WHERE OBJECT_TYPE IN ('TABLE', 'VIEW') ORDER BY OWNER";
        hijos = (await filas(c, sql)).map(([esquema]) => ({ tipo: 'esquema', motor: c.motor, conexion: c.id,
          esquema, nombre: esquema, clave: clave('s', c.id, esquema) }));
      } else if (n.tipo === 'conexion' && c.base && (c.motor === 'postgres' || c.motor === 'mysql')) {
        // La conexión ya dice a qué base va (como en DBeaver): se muestra esa base y no las demás del servidor.
        hijos = c.motor === 'postgres' ? await esquemasDe(c, c.base) : await tablas(c, { base: c.base }, c.base);
      } else if (n.tipo === 'conexion') {
        const sql = c.motor === 'postgres' ? 'SELECT datname FROM pg_database WHERE NOT datistemplate AND datallowconn ORDER BY 1' : 'SELECT schema_name FROM information_schema.schemata ORDER BY 1';
        hijos = (await filas(c, sql)).map(f => ({ tipo: 'base', motor: c.motor, conexion: c.id, base: f[0], nombre: f[0], clave: clave('b', c.id, f[0]) }));
      } else if (n.tipo === 'base' && c.motor === 'postgres') hijos = await esquemasDe(c, n.base);
      else if (n.tipo === 'esquema' && c.motor === 'postgres') hijos = esquema.carpetas(n);
      else if (n.tipo === 'carpeta-bd') hijos = await esquema.contenido(n);
      else if (n.tipo === 'base' || n.tipo === 'esquema') hijos = await tablas(c, n, n.base);
      B.nodos.set(n.clave, { hijos });
    } catch (err) { B.nodos.set(n.clave, { error: err.message }); }
    pintarArbol();
  }
  async function esquemasDe(c, base) {
    const sql = "SELECT schema_name FROM information_schema.schemata WHERE schema_name NOT LIKE 'pg\\_%' AND schema_name <> 'information_schema' ORDER BY 1";
    return (await filas(c, sql, { base })).map(f => ({ tipo: 'esquema', motor: c.motor, conexion: c.id, base, esquema: f[0], nombre: f[0], clave: clave('s', c.id, base, f[0]) }));
  }
  async function tablas(c, n, base) {
    let sql;
    if (c.motor === 'postgres') sql = `SELECT c.relname, CASE c.relkind WHEN 'v' THEN 'vista' WHEN 'm' THEN 'vista' ELSE 'tabla' END, pg_total_relation_size(c.oid), c.reltuples::bigint FROM pg_class c JOIN pg_namespace ns ON ns.oid = c.relnamespace WHERE ns.nspname = ${literal('postgres', n.esquema)} AND c.relkind IN ('r','v','m','p','f') ORDER BY 1`;
    else if (c.motor === 'mysql') sql = `SELECT table_name, CASE table_type WHEN 'VIEW' THEN 'vista' ELSE 'tabla' END, COALESCE(data_length + index_length, 0), table_rows FROM information_schema.tables WHERE table_schema = ${literal('mysql', n.base)} ORDER BY 1`;
    else if (c.motor === 'oracle') sql = `SELECT OBJECT_NAME, CASE OBJECT_TYPE WHEN 'VIEW' THEN 'vista' ELSE 'tabla' END, 0, 0 FROM ALL_OBJECTS WHERE OWNER = ${literal('oracle', n.esquema)} AND OBJECT_TYPE IN ('TABLE', 'VIEW') ORDER BY OBJECT_NAME`;
    else sql = "SELECT name, type, 0, 0 FROM sqlite_master WHERE type IN ('table','view') AND name NOT LIKE 'sqlite_%' ORDER BY name";
    return (await filas(c, sql, { base: base || undefined })).map(f => ({ tipo: 'tabla', motor: c.motor, conexion: c.id, base: n.base ?? '', esquema: n.esquema ?? '', nombre: f[0], vista: f[1] === 'vista' || f[1] === 'view', tamano: Number(f[2]) || 0, filas: Number(f[3]) || 0, clave: clave('t', c.id, n.base ?? '', n.esquema ?? '', f[0]) }));
  }

  const esquema = crearCarpetasEsquema({ filas: (...a) => filas(...a), literal, clave });

  function pintarLateral() {
    cab.replaceChildren(h('span', { class: 'bd-titulo', texto: 'Conexiones' }),
      h('button', { type: 'button', class: 'fm-btn', title: 'Nueva conexión', 'aria-label': 'Nueva conexión', onclick: () => formularioConexion() }, ico('mas')),
      h('button', { type: 'button', class: 'fm-btn', title: 'Actualizar', 'aria-label': 'Actualizar el explorador', onclick: () => { B.nodos = new Map(); cargarConexiones(); } }, ico('actualizar')));
  }

  function pintarArbol(carpetaEnfocada) {
    if (!B.conexiones.length) {
      arbol.replaceChildren(h('div', { class: 'ed-vacio' }, h('p', { texto: B.errorCarga ?? 'Todavía no hay conexiones.' }), h('button', { type: 'button', class: 'aj-boton principal', texto: 'Nueva conexión…', onclick: () => formularioConexion() })));
      return;
    }
    const filasDom = [];
    const grupos = new Map();
    for (const c of B.conexiones) { const g = c.carpeta || ''; if (!grupos.has(g)) grupos.set(g, []); grupos.get(g).push(c); }
    // Las carpetas nuevas empiezan cerradas; las que el usuario abrió o cerró conservan su estado.
    for (const g of grupos.keys()) if (g && !B.carpetasVistas.has(g)) { B.carpetasCerradas.add(g); B.carpetasVistas.add(g); }
    const dibujar = (n, nivel) => {
      const abierto = B.abiertos.has(n.clave), e = B.nodos.get(n.clave) ?? {};
      const hoja = n.tipo === 'tabla' || n.tipo === 'objeto';
      const c = conexion(n.conexion);
      const fila = h('div', { class: 'ed-nodo bd-nodo' + (B.seleccion === n.clave || (n.tipo === 'conexion' && B.seleccion === n.conexion) ? ' activa' : ''), role: 'treeitem', 'data-clave': n.clave, 'aria-level': String(nivel + 1), 'aria-expanded': hoja ? null : String(abierto), tabindex: '-1', title: n.tipo === 'objeto' ? `${n.nombre} ${n.detalle}` : n.tipo === 'tabla' ? `${n.nombre}${n.filas ? ` · ~${n.filas.toLocaleString('es')} filas` : ''}${n.tamano ? ` · ${bytes(n.tamano)}` : ''}` : n.nombre },
        hoja ? h('span', { class: 'ed-chev-hueco' }) : ico('chevron', 'ed-chev' + (abierto ? ' abierto' : '')),
        n.tipo === 'conexion' ? h('span', { class: 'bd-motor ' + n.motor, title: MOTORES[n.motor].nombre, texto: MOTORES[n.motor].letra }) : n.tipo === 'carpeta-bd' ? ico('carpeta', 't-carpeta') : ico(n.tipo === 'tabla' ? 'tabla' : n.tipo === 'objeto' ? 'archivo' : 'db', n.tipo === 'tabla' ? (n.vista ? 't-codigo' : 't-archivo') : n.tipo === 'objeto' ? 't-archivo' : 't-carpeta'),
        h('span', { class: 'ed-nodo-nombre', texto: n.nombre + (n.tipo === 'tabla' && n.vista ? ' (vista)' : '') }),
        n.tipo === 'conexion' && B.escritura.has(n.conexion) ? h('span', { class: 'bd-etq escritura', title: 'Escritura activa en esta sesión', texto: 'escritura' }) : null,
        null);
      fila.style.paddingLeft = (8 + nivel * 14) + 'px';
      if (n.tipo === 'base' && n.motor === 'postgres') fila.append(h('span', { class: 'bd-acciones' }, h('button', { type: 'button', class: 'ed-git-btn', title: 'Nuevo esquema', 'aria-label': `Nuevo esquema en ${n.nombre}`, onclick: ev => { ev.stopPropagation(); crearEsquema(n); } }, ico('mas'))));
      const tieneDiagrama = (n.tipo === 'esquema' && n.motor !== 'oracle') || (n.tipo === 'base' && n.motor === 'mysql') || (n.tipo === 'conexion' && n.motor === 'sqlite');
      if (tieneDiagrama && n.tipo !== 'conexion') {
        fila.append(h('span', { class: 'bd-acciones' }, h('button', { type: 'button', class: 'ed-git-btn', title: 'Ver las tablas', 'aria-label': `Ver las tablas de ${n.nombre}`, onclick: ev => { ev.stopPropagation(); abrirVista(n); } }, ico('tabla')), h('button', { type: 'button', class: 'ed-git-btn', title: 'Diagrama de relaciones', 'aria-label': `Diagrama de relaciones de ${n.nombre}`, onclick: ev => { ev.stopPropagation(); abrirDiagrama(n); } }, ico('rama'))));
      }
      if (n.tipo === 'conexion') {
        fila.append(h('span', { class: 'bd-acciones' },
          ['postgres', 'mysql'].includes(n.motor) ? h('button', { type: 'button', class: 'ed-git-btn', title: 'Nueva base de datos', 'aria-label': `Nueva base de datos en ${n.nombre}`, onclick: ev => { ev.stopPropagation(); crearBase(c); } }, ico('mas')) : null,
          n.motor === 'sqlite' ? h('button', { type: 'button', class: 'ed-git-btn', title: 'Ver las tablas', 'aria-label': `Ver las tablas de ${n.nombre}`, onclick: ev => { ev.stopPropagation(); abrirVista(n); } }, ico('tabla')) : null,
          tieneDiagrama ? h('button', { type: 'button', class: 'ed-git-btn', title: 'Diagrama de relaciones', 'aria-label': `Diagrama de relaciones de ${n.nombre}`, onclick: ev => { ev.stopPropagation(); abrirDiagrama(n); } }, ico('rama')) : null,
          h('button', { type: 'button', class: 'ed-git-btn', title: 'Nueva consulta SQL', 'aria-label': `Nueva consulta en ${n.nombre}`, onclick: ev => { ev.stopPropagation(); nuevaConsulta(c); } }, ico('play')),
          n.motor !== 'oracle' && h('button', { type: 'button', class: 'ed-git-btn', title: B.escritura.has(n.conexion) ? 'Volver a solo lectura' : 'Activar escritura', 'aria-label': 'Alternar escritura', onclick: ev => { ev.stopPropagation(); alternarEscritura(c); } }, '✎'),
          h('button', { type: 'button', class: 'ed-git-btn', title: 'Editar la conexión', 'aria-label': `Editar ${n.nombre}`, onclick: ev => { ev.stopPropagation(); formularioConexion(c); } }, ico('settings')),
          h('button', { type: 'button', class: 'ed-git-btn peligro', title: 'Eliminar la conexión', 'aria-label': `Eliminar ${n.nombre}`, onclick: ev => { ev.stopPropagation(); borrarConexion(c); } }, ico('cerrar'))));
      }
      filasDom.push(fila);
      if (abierto && !hoja) {
        if (e.cargando) filasDom.push(h('div', { class: 'bd-espera-nodo', role: 'status', style: `padding-left:${28 + nivel * 14}px` }, h('span', { class: 'bd-espera-giro', 'aria-hidden': 'true' }), n.tipo === 'conexion' ? 'Conectando…' : 'Cargando…'));
        if (e.error) {
          const tarjeta = errorNodo(h, e.error, () => { B.nodos.delete(n.clave); cargarHijos(n); });
          tarjeta.style.marginLeft = (28 + nivel * 14) + 'px';
          filasDom.push(tarjeta);
        }
        const visibles = (e.hijos ?? []).filter(x => (x.tipo !== 'tabla' && x.tipo !== 'objeto') || !B.filtro || x.nombre.toLowerCase().includes(B.filtro));
        for (const hijo of visibles) dibujar(hijo, nivel + 1);
        if (e.hijos && B.filtro && e.hijos.length && !visibles.length) filasDom.push(h('div', { class: 'bd-vacio-nodo', texto: 'Nada coincide con el filtro' }));
        else if (e.hijos && !e.hijos.length) filasDom.push(h('div', { class: 'bd-vacio-nodo', texto: 'Vacío' }));
      }
    };
    for (const [g, lista] of [...grupos].sort((a, b) => collator.compare(a[0], b[0]))) {
      if (g) {
        const abierta = !B.carpetasCerradas.has(g);
        filasDom.push(h('div', { class: 'ed-nodo bd-nodo bd-carpeta', role: 'treeitem', 'data-carpeta': g,
          'aria-level': '1', 'aria-expanded': String(abierta), tabindex: '-1', title: g },
          ico('chevron', 'ed-chev' + (abierta ? ' abierto' : '')), ico('carpeta', 't-carpeta'),
          h('span', { class: 'ed-nodo-nombre', texto: g })));
        if (!abierta) continue;
      }
      for (const c of lista) dibujar(nodoConexion(c), g ? 1 : 0);
    }
    arbol.replaceChildren(...filasDom);
    const carpeta = carpetaEnfocada == null ? null : filasDom.find(f => f.dataset.carpeta === carpetaEnfocada);
    (carpeta ?? arbol.querySelector('.ed-nodo.activa') ?? arbol.querySelector('.ed-nodo'))?.setAttribute('tabindex', '0');
    carpeta?.focus();
  }

  /** Tras renombrar o borrar una tabla: vuelve a leer la lista del nodo que la contenía. */
  async function refrescarPadre(n) {
    const clv = n.motor === 'postgres' ? clave('s', n.conexion, n.base, n.esquema) : n.motor === 'mysql' ? clave('b', n.conexion, n.base) : clave('c', n.conexion);
    const padre = buscarNodo(clv); if (!padre) return;
    B.nodos.delete(clv); await cargarHijos(padre);
    if (n.motor !== 'postgres') return;
    // Las tablas están dentro de las carpetas del esquema: se vuelven a leer las que estaban cargadas.
    for (const g of esquema.carpetas(padre)) {
      if (!B.nodos.delete(g.clave)) continue;
      if (B.abiertos.has(g.clave)) await cargarHijos(g);
    }
    pintarArbol();
  }

  const buscarNodo = clv => {
    for (const c of B.conexiones) { const r = ((n) => { if (n.clave === clv) return n; for (const h2 of B.nodos.get(n.clave)?.hijos ?? []) { const x = r(h2); if (x) return x; } return null; }); const x = r(nodoConexion(c)); if (x) return x; }
    return null;
  };
  async function activarNodo(clv) {
    const n = buscarNodo(clv); if (!n) return;
    B.seleccion = clv;
    if (n.tipo === 'tabla') {
      if (n.motor === 'oracle') await nuevaConsulta(conexion(n.conexion), `SELECT * FROM ${tablaSql(n)}`);
      else abrirTabla(n);
      pintarArbol();
      return;
    }
    if (n.tipo === 'objeto') {
      pintarArbol();
      await modal({ titulo: `${n.nombre} ${n.detalle}`, ancho: 760, cuerpoNodo: h('pre', { class: 'ed-lsp-salida bd-sql-prev', texto: n.definicion || '(sin definición disponible)' }), botones: [{ texto: 'Cerrar', valor: null, principal: true }] });
      return;
    }
    if ((n.tipo === 'esquema' && n.motor !== 'oracle') || (n.tipo === 'base' && n.motor === 'mysql')) abrirVista(n);
    if (B.abiertos.has(clv)) B.abiertos.delete(clv); else { B.abiertos.add(clv); await cargarHijos(n); }
    pintarArbol();
  }
  function activarFila(f) {
    const g = f.dataset.carpeta;
    if (g === undefined) { activarNodo(f.dataset.clave); return; }
    if (!B.carpetasCerradas.delete(g)) B.carpetasCerradas.add(g);
    pintarArbol(g);
  }
  arbol.addEventListener('click', e => { const f = e.target.closest('.bd-nodo'); if (f) { f.focus(); activarFila(f); } });
  arbol.addEventListener('keydown', e => {
    const f = e.target.closest('.bd-nodo'); if (!f) return;
    const todos = [...arbol.querySelectorAll('.bd-nodo')], i = todos.indexOf(f);
    const ir = j => { const x = todos[Math.max(0, Math.min(todos.length - 1, j))]; todos.forEach(y => { y.tabIndex = -1; }); x.tabIndex = 0; x.focus(); };
    if (e.key === 'ArrowDown') { e.preventDefault(); ir(i + 1); } else if (e.key === 'ArrowUp') { e.preventDefault(); ir(i - 1); }
    else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); activarFila(f); }
    else if (e.key === 'ArrowRight' && f.getAttribute('aria-expanded') === 'false') { e.preventDefault(); activarFila(f); }
    else if (e.key === 'ArrowLeft' && f.getAttribute('aria-expanded') === 'true') { e.preventDefault(); activarFila(f); }
  });

  // ---------------------------------------------------------------- pestañas
  function pintarTabs() {
    tabs.replaceChildren(...B.pestanas.map(t => {
      const b = h('div', { class: 'ed-tab' + (t === B.activa ? ' activa' : ''), role: 'tab', 'aria-selected': String(t === B.activa), tabindex: t === B.activa ? '0' : '-1', title: t.titulo },
        ico(t.tipo === 'consulta' ? 'play' : 'tabla', t.tipo === 'consulta' ? 't-codigo' : 't-archivo'), h('span', { class: 'ed-tab-nombre', texto: t.titulo }),
        h('button', { type: 'button', class: 'ed-tab-x', 'aria-label': `Cerrar ${t.titulo}`, tabindex: '-1', onclick: e => { e.stopPropagation(); cerrarPestana(t); } }, ico('cerrar')));
      b.addEventListener('click', () => activar(t));
      b.addEventListener('auxclick', e => { if (e.button === 1) { e.preventDefault(); cerrarPestana(t); } });
      return b;
    }));
  }
  function activar(t) {
    B.activa = t;
    for (const x of B.pestanas) x.nodo.hidden = x !== t;
    pintarTabs(); pintarInicio();
    t?.alMostrar?.();
  }
  function cerrarPestana(t, forzar) {
    const i = B.pestanas.indexOf(t); if (i < 0) return;
    t.cancelar?.(); t.vista?.destroy?.(); t.nodo.remove(); B.pestanas.splice(i, 1);
    activar(B.activa === t ? (B.pestanas[Math.min(i, B.pestanas.length - 1)] ?? null) : B.activa);
  }
  function pintarInicio() {
    const previo = cuerpo.querySelector('.bd-inicio');
    if (B.activa) { previo?.remove(); return; }
    if (previo) return;
    cuerpo.append(h('div', { class: 'bd-inicio' }, ico('db', 'ed-inicio-ico'), h('h2', { texto: 'Bases de datos' }),
      h('p', { class: 'aj-sub', texto: 'PostgreSQL, MySQL/MariaDB, SQLite y Oracle. Las conexiones Oracle son de solo lectura.' }),
      h('div', { class: 'ed-inicio-botones' }, h('button', { type: 'button', class: 'aj-boton principal', texto: 'Nueva conexión…', onclick: () => formularioConexion() }))));
  }

  // ---------------------------------------------------------------- resultados

  /** Entrega un texto: lo guarda en un archivo de la carpeta personal o lo copia al portapapeles. */
  async function exportarTexto({ texto, bloques, nombre, titulo, resumen, ok = 'Guardar archivo' }) {
    const campo = h('input', { class: 'aj-campo ed-campo', type: 'text', value: `${B.casa}/${nombre}`, 'aria-label': 'Ruta del archivo' });
    const r = await modal({ titulo, cuerpoNodo: h('div', {}, h('p', { class: 'ed-modal-texto', texto: `${resumen}${bloques ? '' : ` (${bytes(texto.length)})`}. Se guarda en tu carpeta personal.` }), conElegir(campo, { modo: 'guardar', titulo: 'Guardar archivo', raiz: B.casa })),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Copiar al portapapeles', valor: 'copiar' }, { texto: ok, valor: 'guardar', principal: true }], enfocar: () => campo });
    if (r === 'copiar') {
      try {
        if (bloques) {
          const partes = [];
          for await (const bloque of bloques()) partes.push(bloque);
          texto = partes.join('');
        }
        await navigator.clipboard.writeText(texto);
        await aviso('Listo', 'El texto está en el portapapeles.');
      } catch (e) { await aviso('No se pudo copiar', e.message); }
      return false;
    }
    if (r !== 'guardar') return false;
    const ruta = campo.value.trim();
    let directorio, temporal;
    try {
      if (bloques) {
        directorio = await navigator.storage.getDirectory();
        temporal = `exportacion-sql-${crypto.randomUUID()}.tmp`;
        const archivo = await directorio.getFileHandle(temporal, { create: true });
        const escritura = await archivo.createWritable();
        try {
          for await (const bloque of bloques()) await escritura.write(bloque);
          await escritura.close();
        } catch (e) {
          await escritura.abort().catch(() => {});
          throw e;
        }
        texto = await archivo.getFile();
      }
      let g = await api('/api/editor/guardar', { metodo: 'POST', texto, params: { ruta, version: '' } });
      if (g.conflicto) { const o = await confirmar('El archivo ya existe', 'Sobrescribirlo reemplaza su contenido.', [{ texto: 'Cancelar', valor: null }, { texto: 'Sobrescribir', valor: 'ok', peligro: true, principal: true }]); if (o !== 'ok') return false; await api('/api/editor/guardar', { metodo: 'POST', texto, params: { ruta, version: '', forzar: '1' } }); }
      await aviso('Exportado', `Guardado en ${ruta}.`);
      return true;
    } catch (e) { await aviso('No se pudo guardar', e.message); return false; }
    finally { if (temporal) await directorio.removeEntry(temporal).catch(() => {}); }
  }
  const exportarCsv = (cols, filasDatos, nombre) => { const csv = csvDe(cols, filasDatos); return exportarTexto({ texto: csv, nombre: nombre + '.csv', titulo: 'Exportar a CSV', resumen: `${filasDatos.length} filas` }); };

  const { tablaResultado, pintarRespuesta } = crearRenderResultados({ h, ico, collator, numerico, pagina: PAGINA, exportarCsv });

  // ---------------------------------------------------------------- consulta SQL
  async function nuevaConsulta(c, textoInicial = '') {
    const sqlLang = await cargarLenguaje('consulta.sql');
    const id = ++B.ejec;
    const t = { tipo: 'consulta', conexion: c.id, titulo: `${c.nombre} · SQL ${id}`, base: undefined };
    const selLimite = h('select', { class: 'aj-select', 'aria-label': 'Límite de filas' }, [100, 1000, 5000, 20000].map(n => h('option', { value: n, selected: n === 1000, texto: `${n.toLocaleString('es')} filas` })));
    const bEjecutar = h('button', { type: 'button', class: 'aj-boton principal bd-ejecutar', title: 'Ejecutar (Ctrl+Intro). Con texto seleccionado, ejecuta solo la selección.', onclick: () => correr() }, ico('play'), 'Ejecutar');
    const bCancelar = h('button', { type: 'button', class: 'aj-boton peligro', hidden: true, onclick: () => cancelar() }, ico('stop'), 'Cancelar');
    const bEsc = h('button', { type: 'button', class: 'aj-boton bd-escritura', disabled: c.motor === 'oracle', onclick: () => alternarEscritura(c) });
    const bHist = h('button', { type: 'button', class: 'aj-boton', texto: 'Historial', hidden: !c.historial, onclick: () => historial() });
    const etiquetaBase = h('span', { class: 'bd-base-etq' });
    const barra = h('div', { class: 'bd-barra' }, bEjecutar, bCancelar, selLimite, bEsc, bHist, h('span', { class: 'bd-sep' }), etiquetaBase);
    const resultados = h('div', { class: 'bd-resultados', role: 'region', 'aria-live': 'polite' }, h('p', { class: 'ed-vacio', texto: 'Los resultados aparecen aquí. Ctrl+Intro ejecuta.' }));
    const host = h('div', { class: 'bd-editor' });
    t.nodo = h('div', { class: 'bd-consulta' }, barra, host, resultados);
    t.pintarBarra = () => {
      const w = B.escritura.has(c.id);
      bEsc.textContent = w ? '✎ Escritura activa' : 'Solo lectura'; bEsc.classList.toggle('activa', w); bEsc.title = w ? 'Volver a solo lectura' : 'Activar escritura (pide confirmación)';
      etiquetaBase.textContent = (t.base ? `${t.base} · ` : c.base ? `${c.base} · ` : '') + MOTORES[c.motor].nombre;
    };
    t.pintarBarra();
    let activo = null;
    const cancelar = () => { if (activo) api('/api/bd/cancelar', { metodo: 'POST', params: { ejec: activo } }).catch(() => {}); };
    t.cancelar = cancelar;
    async function correr() {
      if (activo) return;
      const sel = t.vista.state.selection.main;
      const sql = (sel.empty ? t.vista.state.doc.toString() : t.vista.state.sliceDoc(sel.from, sel.to)).trim();
      if (!sql) { decir(resultados.firstChild?.classList ? resultados.firstChild : resultados, 'Escribe una consulta.'); return; }
      if (B.escritura.has(c.id)) {
        const peligro = destructivas(sql);
        if (peligro.length) { const r = await confirmar('Orden destructiva', `Vas a ejecutar ${peligro.length === 1 ? 'una orden que borra' : `${peligro.length} órdenes que borran`} sin condición o la estructura:\n\n${peligro.map(p => '• ' + p.slice(0, 90)).join('\n')}`, [{ texto: 'Cancelar', valor: null }, { texto: 'Ejecutar', valor: 'ok', peligro: true, principal: true }]); if (r !== 'ok') return; }
      }
      activo = `e${Date.now().toString(36)}${id}`;
      bEjecutar.disabled = true; bCancelar.hidden = false;
      resultados.replaceChildren(cargando(h, 'Ejecutando…'));
      try {
        const r = await ejecutar(c, sql, { limite: Number(selLimite.value), ejec: activo, base: t.base });
        pintarRespuesta(resultados, r, t.titulo.replace(/[^\w-]+/g, '_'));
        guardarHistorial(c, sql);
      } catch (e) { resultados.replaceChildren(h('div', { class: 'bd-error' }, e.message)); }
      activo = null; bEjecutar.disabled = false; bCancelar.hidden = true;
    }
    t.correr = correr;
    function historial() {
      const lista = leerHistorial(c);
      const items = lista.length ? lista.map(s => h('button', { type: 'button', class: 'bd-hist-item', title: s, onclick: () => { cerrar(null); t.vista.dispatch({ changes: { from: 0, to: t.vista.state.doc.length, insert: s } }); t.vista.focus(); } }, s.replace(/\s+/g, ' ').slice(0, 140))) : [h('p', { class: 'ed-vacio', texto: 'Todavía no hay consultas guardadas.' })];
      let cerrar;
      modal({ titulo: `Historial de ${c.nombre}`, cuerpoNodo: h('div', { class: 'bd-hist' }, ...items, h('button', { type: 'button', class: 'aj-boton peligro', texto: 'Borrar el historial', onclick: () => { almacen.guardar('bd.hist.' + c.id, '[]'); cerrar(null); } })), botones: [{ texto: 'Cerrar', valor: null }], ancho: 640 });
      cerrar = () => raiz.querySelectorAll('.ed-velo').forEach(v => v.remove());
    }
    t.vista = new CM.EditorView({ parent: host, state: CM.EditorState.create({ doc: textoInicial, extensions: [
      ...extensiones({ soloLectura: false, lenguaje: sqlLang, compDiff: new CM.Compartment(), compLsp: new CM.Compartment(), gancho: () => {}, guardar: () => {}, cerrar: () => {} }),
      CM.Prec.highest(CM.keymap.of([{ key: 'Mod-Enter', run: () => { correr(); return true; }, preventDefault: true }, { key: 'Mod-w', run: () => { cerrarPestana(t); return true; }, preventDefault: true }])),
    ] }) });
    t.alMostrar = () => { t.vista.requestMeasure(); t.vista.focus(); };
    cuerpo.append(t.nodo); B.pestanas.push(t); activar(t);
  }

  // historial opcional por conexión
  const leerHistorial = c => { try { return JSON.parse(almacen.leer('bd.hist.' + c.id, '[]')); } catch { return []; } };
  function guardarHistorial(c, sql) {
    if (!c.historial) return;
    const l = leerHistorial(c).filter(x => x !== sql); l.unshift(sql);
    almacen.guardar('bd.hist.' + c.id, JSON.stringify(l.slice(0, 50)));
  }

  /** Muestra la orden, pide confirmación y la ejecuta con la escritura activa. Devuelve true si hubo éxito. */
  async function aplicarSqlEn(c, base, titulo, sql, { peligro = false, esperaUna = false } = {}) {
    if (!B.escritura.has(c.id)) { await aviso('Solo lectura', 'Activa la escritura en esta conexión para modificar datos.'); return false; }
    const r = await modal({ titulo, ancho: 600, cuerpoNodo: h('div', {}, h('p', { class: 'ed-modal-texto', texto: `Se ejecutará en «${c.nombre}»${base ? ' · ' + base : ''}. Revisa la orden:` }), h('pre', { class: 'ed-lsp-salida bd-sql-prev', texto: sql })),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Ejecutar', valor: 'ok', principal: true, peligro }] });
    if (r !== 'ok') return false;
    try {
      const res = await ejecutar(c, sql, { escritura: true, limite: 10, base: base || undefined });
      const e = res.resultados.find(x => x.tipo === 'error');
      if (e) { await aviso('La base rechazó la orden', e.mensaje + (e.detalle ? '\n' + e.detalle : '')); return false; }
      if (esperaUna && res.resultados[0]?.afectadas !== 1) await aviso('Sin cambios', 'No se modificó ninguna fila: pudo haber cambiado o borrarse desde otro lado. Se recarga la tabla.');
      return true;
    } catch (e) { await aviso('No se pudo ejecutar', e.message); return false; }
  }


  // ---------------------------------------------------------------- tabla (datos y estructura)
  /** Campo de ruta con «Elegir…»: abre el selector de SOLH (`elegirRutas`) en la carpeta del valor actual y pone ahí lo elegido. */
  function conElegir(campo, opciones) {
    const elegir = h('button', { type: 'button', class: 'aj-boton', texto: 'Elegir…', onclick: async () => {
      const actual = campo.value.trim();
      const barra = actual.lastIndexOf('/');
      const carpeta = opciones.modo === 'carpeta' ? actual : actual.slice(0, barra) || '/';
      const nombre = opciones.modo === 'guardar' && barra >= 0 ? actual.slice(barra + 1) : '';
      const [ruta] = await elegirRutas({ ...opciones, nombre, inicial: actual.startsWith('/') ? carpeta : '' }) ?? [];
      if (ruta) campo.value = ruta;
      campo.focus();
    } });
    return h('div', { class: 'bd-ruta' }, campo, elegir);
  }

  async function formulario(titulo, campos, ok = 'Continuar', nota = '') {
    const refs = {};
    const filasF = campos.map(f => {
      let el;
      if (f.tipo === 'select') el = h('select', { class: 'aj-select ed-campo', 'aria-label': f.etiqueta }, f.opciones.map(o => h('option', { value: o, texto: o, selected: o === f.valor })));
      else if (f.tipo === 'check') el = h('input', { type: 'checkbox', checked: !!f.valor });
      else el = h('input', { class: 'aj-campo ed-campo', type: 'text', value: f.valor ?? '', 'aria-label': f.etiqueta, spellcheck: 'false', autocomplete: 'off', placeholder: f.ayuda ?? '' });
      refs[f.id] = el;
      return f.tipo === 'check' ? h('label', { class: 'ed-check' }, el, f.etiqueta) : h('label', { class: 'bd-campo' }, h('span', { texto: f.etiqueta }), f.elegir ? conElegir(el, f.elegir) : el);
    });
    const r = await modal({ titulo, ancho: 520, cuerpoNodo: h('div', { class: 'bd-form' }, nota ? h('p', { class: 'bd-nota', texto: nota }) : null, ...filasF),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: ok, valor: 'ok', principal: true }], enfocar: () => Object.values(refs)[0] });
    if (r !== 'ok') return null;
    return Object.fromEntries(Object.entries(refs).map(([k, el]) => [k, el.type === 'checkbox' ? el.checked : el.value.trim()]));
  }

  const { cargarConexiones, pedirClave, ejecutar, filas, formularioConexion, exportarConexiones, importarConexiones, borrarConexion, alternarEscritura, decirTodos } = crearConexiones({ B, api, h, MOTORES, modal, confirmar, aviso, pintarLateral, pintarArbol, pintarInicio, cerrarPestana, formulario, exportarTexto, decir, conElegir });

  async function leerColumnas(c, n) {
    const op = { base: n.base || undefined };
    const q = comillas(c.motor, n.nombre);
    let cols;
    if (c.motor === 'postgres') {
      const reg = literal('postgres', `${comillas('postgres', n.esquema)}.${comillas('postgres', n.nombre)}`);
      cols = await filas(c, `SELECT a.attname, format_type(a.atttypid, a.atttypmod), CASE WHEN a.attnotnull THEN 'NO' ELSE 'SÍ' END, pg_get_expr(d.adbin, d.adrelid), CASE WHEN pk.k IS NOT NULL THEN 'PK' ELSE '' END FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum LEFT JOIN (SELECT unnest(conkey) AS k FROM pg_constraint WHERE conrelid = ${reg}::regclass AND contype = 'p') pk ON pk.k = a.attnum WHERE a.attrelid = ${reg}::regclass AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum`, op);
    } else if (c.motor === 'mysql') {
      const e = `table_schema = ${literal('mysql', n.base)} AND table_name = ${literal('mysql', n.nombre)}`;
      cols = await filas(c, `SELECT column_name, column_type, CASE is_nullable WHEN 'YES' THEN 'SÍ' ELSE 'NO' END, COALESCE(column_default, CASE WHEN extra LIKE '%auto_increment%' THEN 'auto_increment' END), CASE column_key WHEN 'PRI' THEN 'PK' ELSE '' END FROM information_schema.columns WHERE ${e} ORDER BY ordinal_position`, op);
    } else {
      cols = (await filas(c, `PRAGMA table_info(${q})`, op)).map(f => [f[1], f[2], f[3] === '1' ? 'NO' : 'SÍ', f[4], f[5] !== '0' ? 'PK' : '']);
    }
    return cols;
  }
  const clavePrimaria = async (c, n) => (await leerColumnas(c, n)).filter(f => f[4] === 'PK').map(f => f[0]);

  /** Aviso de trabajo en curso sobre toda la ventana; devuelve `{ texto(nuevo), cerrar() }`. */
  function esperando(texto, titulo = 'Importando…') {
    const t = h('p', { class: 'ed-modal-texto', texto }), v = h('div', { class: 'ed-velo' }, h('div', { class: 'ed-modal' }, h('h3', { texto: titulo }), t));
    raiz.append(v);
    return { texto: x => { t.textContent = x; }, cerrar: () => v.remove() };
  }

  const { ddlTabla, fkDe, exportarSql, exportarVarias } = crearExportacionSql({ MOTORES, filas, comillas, literal, tablaSql, leerColumnas, clave, ejecutar, formulario, aviso, esperando, exportarTexto });

  const { crearBase, crearEsquema, crearTabla, importarSql, importarCsv } = crearOperaciones({ B, MOTORES, api, h, ico, bytes, aviso, formulario, modal, confirmar, comillas, tablaSql, literal, aplicarSqlEn, cargarHijos, nodoConexion, pintarArbol, conexion, ejecutar, filas, leerColumnas, tablaResultado, raiz, esperando, clave });

  const abrirTabla = crearEditorTabla({ diagramaTabla: (...a) => abrirDiagrama.deTabla(...a), B, conexion, activar, h, ico, MOTORES, alternarEscritura, tablaSql, comillas, literal, aplicarSqlEn, modal, clave, filas, ejecutar, leerColumnas, clavePrimaria, tablaResultado, fkDe, aviso, confirmar, formulario, exportarSql, importarCsv, refrescarPadre, cerrarPestana, nuevaConsulta, cuerpo });

  const { objetosDe, detalleTablas, contarExactas, abrirVista } = crearExploradorBd({ B, h, MOTORES, cuerpo, collator, filas, literal, tablaSql, clave, abrirTabla, activar, crearTabla, exportarVarias, importarSql, importarCsv, refrescarPadre, aviso, modal, exportarTexto, exportarCsv, bytes, confirmar, alternarEscritura, conexion, cargarHijos, pintarArbol, cerrarPestana, ejecutar, aplicarSqlEn, abrirDiagrama: (...a) => abrirDiagrama(...a) });

  const abrirDiagrama = crearDiagrama({ h, B, conexion, activar, cuerpo, exportarTexto, abrirTabla, collator, clave, literal, filas });

  // ---------------------------------------------------------------- arranque
  raiz.addEventListener('keydown', e => {
    if (e.defaultPrevented) return;
    if ((e.ctrlKey || e.metaKey) && e.key === 'Enter' && B.activa?.correr) { e.preventDefault(); B.activa.correr(); }
    else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'w' && B.activa) { e.preventDefault(); cerrarPestana(B.activa); }
  });
  window.solhBd = { pendientes: () => B.pestanas.filter(t => t.tipo === 'consulta').length };
  try { B.casa = (await api('/api/archivos/lugares'))[0]?.ruta ?? '/'; } catch { /* sin lugares */ }
  pintarLateral(); pintarInicio();
  await cargarConexiones();
  return { mostrar() { if (B.activa?.alMostrar) B.activa.alMostrar(); else arbol.querySelector('.bd-nodo, button')?.focus(); } };
}
