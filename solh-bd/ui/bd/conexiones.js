/** Gestión de conexiones, credenciales efímeras y confirmaciones de escritura. */
export function crearConexiones({ B, api, h, MOTORES, modal, confirmar, aviso, pintarLateral, pintarArbol, pintarInicio, cerrarPestana, formulario, exportarTexto, decir, conElegir }) {
  async function cargarConexiones() {
    try { B.conexiones = (await api('/api/bd/conexiones')).conexiones; } catch (e) { B.conexiones = []; B.errorCarga = e.message; }
    pintarLateral(); pintarArbol(); pintarInicio();
  }
  async function pedirClave(c) {
    const campo = h('input', { class: 'aj-campo ed-campo', type: 'password', 'aria-label': `Contraseña de ${c.nombre}`, autocomplete: 'off' });
    const r = await modal({ titulo: `Contraseña de «${c.nombre}»`, cuerpoNodo: h('div', {}, h('p', { class: 'ed-modal-texto', texto: `${c.usuario || 'usuario'}@${c.host}. Se recuerda solo mientras SOLH esté encendido.` }), campo),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Entrar sin contraseña', valor: 'sin' }, { texto: 'Conectar', valor: 'ok', principal: true }], enfocar: () => campo });
    if (r === null) return false;
    await api('/api/bd/clave', { metodo: 'POST', params: { id: c.id }, texto: r === 'ok' ? campo.value : '' });
    c.clave = 'memoria';
    return true;
  }

  /** Ejecuta SQL en una conexión. Pide la contraseña si hace falta y la vuelve a pedir si el servidor la rechaza. */
  async function ejecutar(c, sql, op = {}) {
    if (c.motor !== 'sqlite' && c.clave === 'no' && !(await pedirClave(c))) throw new Error('Cancelado.');
    const pedido = { conexion: c.id, sql, escritura: B.escritura.has(c.id) && op.escritura !== false, ...op };
    const r = await api('/api/bd/ejecutar', { metodo: 'POST', texto: JSON.stringify(pedido) });
    const e = r.resultados[0];
    if (e?.tipo === 'error' && e.mensaje === 'No se pudo conectar.' && /password|contraseñ|access denied|authentication/i.test(e.detalle) && c.motor !== 'sqlite' && !op.reintento) {
      if (await pedirClave(c)) return ejecutar(c, sql, { ...op, reintento: true });
    }
    return r;
  }
  /** Para el explorador: devuelve las filas de la primera consulta o lanza el error. */
  async function filas(c, sql, op = {}) {
    const r = await ejecutar(c, sql, { escritura: false, limite: 5000, ...op });
    const x = r.resultados[0];
    if (!x) return [];
    if (x.tipo === 'error') throw new Error(x.mensaje + (x.detalle ? ' — ' + x.detalle : ''));
    return x.filas ?? [];
  }

  async function formularioConexion(existente) {
    const c0 = existente ?? { motor: 'postgres', puerto: 5432, ssl: 'no', host: '127.0.0.1', historial: false, guardar_clave: false };
    const f = {};
    const campo = (clave, etiqueta, tipo = 'text', valor = c0[clave] ?? '', { elegir, ...extra } = {}) => {
      const i = h('input', { class: 'aj-campo ed-campo', type: tipo, value: String(valor), 'aria-label': etiqueta, autocomplete: 'off', spellcheck: 'false', ...extra });
      f[clave] = i;
      return h('label', { class: 'bd-campo' }, h('span', { texto: etiqueta }), elegir ? conElegir(i, elegir) : i);
    };
    const motor = h('select', { class: 'aj-select ed-campo', 'aria-label': 'Motor' }, Object.entries(MOTORES).map(([id, m]) => h('option', { value: id, selected: id === c0.motor, texto: m.nombre })));
    const ssl = h('select', { class: 'aj-select ed-campo', 'aria-label': 'Conexión segura' }, [['no', 'Sin cifrar'], ['preferir', 'Cifrar si se puede (no verifica el certificado)'], ['exigir', 'Cifrar y verificar el certificado']].map(([v, t]) => h('option', { value: v, selected: v === c0.ssl, texto: t })));
    const caCampo = campo('ca', 'Certificado de CA propia (ruta .pem, opcional)', 'text', c0.ca ?? '', { placeholder: '/home/usuario/ca.pem', elegir: { modo: 'abrir', titulo: 'Certificado de CA', filtros: [{ descripcion: 'Certificados', extensiones: ['.pem', '.crt'] }] } });
    const guardarClave = h('input', { type: 'checkbox', checked: !!c0.guardar_clave, id: 'bd-gc' });
    const historial = h('input', { type: 'checkbox', checked: !!c0.historial, id: 'bd-hist' });
    const msj = h('p', { class: 'aj-msg', role: 'status' });
    const baseCampo = campo('base', 'Base de datos (opcional)');
    const red = h('div', { class: 'bd-form-red' }, campo('host', 'Servidor'), campo('puerto', 'Puerto', 'number', c0.puerto ?? 5432), campo('usuario', 'Usuario'), baseCampo,
      h('label', { class: 'bd-campo ancho' }, h('span', { texto: 'Conexión segura' }), ssl), caCampo);
    caCampo.classList.add('ancho');
    const actualizarCa = () => { caCampo.hidden = ssl.value !== 'exigir' || motor.value === 'oracle'; };
    // En una conexión nueva la seguridad sigue al servidor escrito, hasta que se la elija a mano.
    let sslElegido = !!existente;
    ssl.addEventListener('change', () => { sslElegido = true; actualizarCa(); });
    f.host.addEventListener('input', () => {
      if (sslElegido) return;
      ssl.value = /^(localhost|127(\.\d{1,3}){3}|::1)$/i.test(f.host.value.trim()) ? 'no' : 'exigir';
      actualizarCa();
    });
    const sq = h('div', { class: 'bd-form-sqlite' }, campo('archivo', 'Archivo SQLite (ruta completa)', 'text', c0.archivo ?? '', { placeholder: '/home/usuario/datos.db', elegir: { modo: 'abrir', titulo: 'Archivo SQLite', filtros: [{ descripcion: 'Bases SQLite', extensiones: ['.db', '.sqlite', '.sqlite3', '.db3'] }] } }));
    const claveInput = campo('clave', existente ? 'Contraseña (déjala vacía para no cambiarla)' : 'Contraseña', 'password', '');
    const clavesBloque = h('div', {}, claveInput, h('label', { class: 'ed-check', for: 'bd-gc' }, guardarClave, 'Guardar la contraseña en este equipo'),
      h('p', { class: 'bd-nota', texto: 'Si la guardas, queda cifrada en este equipo. Si no, SOLH la pide al conectar y la olvida al apagar.' }));
    const actualizar = () => {
      const m = motor.value;
      const oracle = m === 'oracle';
      red.hidden = m === 'sqlite'; sq.hidden = m !== 'sqlite'; clavesBloque.hidden = m === 'sqlite';
      if (!existente || existente.motor !== m) f.puerto.value = MOTORES[m].puerto || '';
      const etiqueta = oracle ? 'Nombre del servicio Oracle' : 'Base de datos (opcional)';
      baseCampo.firstElementChild.textContent = etiqueta;
      f.base.setAttribute('aria-label', etiqueta);
      ssl.querySelector('option[value="preferir"]').disabled = oracle;
      if (oracle && ssl.value === 'preferir') ssl.value = 'no';
      actualizarCa();
    };
    motor.addEventListener('change', actualizar);
    const leer = () => ({ id: existente?.id ?? '', nombre: f.nombre.value.trim(), motor: motor.value, host: f.host.value.trim(), puerto: Number(f.puerto.value) || undefined, usuario: f.usuario.value.trim(),
      base: f.base.value.trim(), archivo: f.archivo.value.trim(), ssl: ssl.value, ca: motor.value === 'oracle' ? '' : f.ca.value.trim(), carpeta: f.carpeta.value.trim(), guardar_clave: guardarClave.checked, historial: historial.checked, clave: f.clave.value });
    const probar = h('button', { type: 'button', class: 'aj-boton', texto: 'Probar conexión', onclick: async () => {
      decir(msj, 'Probando…');
      try { const r = await api('/api/bd/probar', { metodo: 'POST', texto: JSON.stringify(leer()) }); decir(msj, `Conectado (${r.ms} ms). ${r.version}`, 'ok'); }
      catch (e) { decir(msj, e.message, 'error'); }
    } });
    const cuerpoNodo = h('div', { class: 'bd-form' }, campo('nombre', 'Nombre de la conexión'), campo('carpeta', 'Carpeta (opcional, para agrupar)'),
      h('label', { class: 'bd-campo' }, h('span', { texto: 'Motor' }), motor), red, sq, clavesBloque,
      h('label', { class: 'ed-check', for: 'bd-hist' }, historial, 'Guardar el historial de consultas (en este equipo)'), h('div', { class: 'bd-form-prueba' }, probar, msj));
    actualizar();
    const r = await modal({ titulo: existente ? 'Editar conexión' : 'Nueva conexión', cuerpoNodo, ancho: 560, enfocar: () => f.nombre,
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Guardar', valor: 'ok', principal: true }] });
    if (r !== 'ok') return;
    try {
      const datos = leer();
      const g = await api('/api/bd/conexion', { metodo: 'POST', texto: JSON.stringify(datos) });
      await cargarConexiones();
      B.seleccion = g.id;
    } catch (e) { await aviso('No se pudo guardar', e.message); await formularioConexion(existente); }
  }


  const formatoCopia = titulo => confirmar(titulo, 'Elige el formato del archivo.', [
    { texto: 'Cancelar', valor: null }, { texto: 'DBeaver (.dbp)', valor: 'dbeaver' },
    { texto: 'SOLH cifrado (.json)', valor: 'solh', principal: true },
  ]);

  async function importarDbeaver() {
    const archivo = h('input', { type: 'file', accept: '.dbp', 'aria-label': 'Proyecto de DBeaver' });
    const estado = h('p', { class: 'ed-modal-texto', role: 'status' });
    const aceptar = await modal({
      titulo: 'Importar proyecto de DBeaver',
      cuerpoNodo: h('div', {}, h('p', { class: 'ed-modal-texto', texto: 'Las conexiones se añaden a las que ya tenés. Las contraseñas disponibles se guardan cifradas en SOLH.' }), archivo, estado),
      botones: [{ texto: 'Cancelar', valor: null }, { texto: 'Importar', valor: true, principal: true,
        validar: () => {
          const elegido = archivo.files[0];
          if (elegido?.size > 0 && elegido.size <= 12 * 1024 * 1024) return true;
          estado.textContent = 'Elegí un archivo .dbp de hasta 12 MiB.';
          return false;
        } }],
    });
    if (!aceptar) return;
    const datos = await new Promise((resolver, rechazar) => {
      const lector = new FileReader();
      lector.onload = () => resolver(lector.result.split(',', 2)[1]);
      lector.onerror = () => rechazar(new Error('No se pudo leer el archivo .dbp.'));
      lector.readAsDataURL(archivo.files[0]);
    });
    const r = await api('/api/bd/dbeaver/importar', { metodo: 'POST', texto: datos });
    await cargarConexiones();
    const omitidas = r.omitidas.map(c => `• ${c.nombre || 'Conexión sin nombre'}: ${c.motivo}`).join('\n');
    await aviso('Importación lista', `${r.importadas} conexiones importadas y ${r.claves} contraseñas guardadas.${omitidas ? '\n\nConexiones omitidas:\n' + omitidas : ''}`);
  }

  async function exportarDbeaver() {
    const v = await formulario('Exportar proyecto de DBeaver', [
      { id: 'ruta', etiqueta: 'Ruta del archivo .dbp', valor: `${B.casa}/conexiones-dbeaver.dbp`, elegir: { modo: 'guardar', titulo: 'Exportar a DBeaver', filtros: [{ descripcion: 'Proyecto de DBeaver', extensiones: ['.dbp'] }] } },
      { id: 'claves', etiqueta: 'Incluir las contraseñas disponibles', tipo: 'check', valor: true },
    ], 'Guardar archivo', 'El .dbp se puede importar en DBeaver. El formato usa una clave pública de DBeaver, así que guardá el respaldo en un lugar privado.');
    if (!v) return;
    const r = await api('/api/bd/dbeaver/exportar', { metodo: 'POST', json: { ruta: v.ruta, incluir_claves: v.claves } });
    await aviso('Proyecto exportado', `Se guardaron ${r.cantidad} conexiones en ${r.ruta}.`);
  }

  async function exportarConexiones() {
    if (!B.conexiones.length) { await aviso('Sin conexiones', 'Todavía no hay conexiones para exportar.'); return; }
    const formato = await formatoCopia('Exportar conexiones');
    if (formato === 'dbeaver') {
      try { await exportarDbeaver(); } catch (e) { await aviso('No se pudo exportar', e.message); }
      return;
    }
    if (formato !== 'solh') return;
    const v = await formulario('Exportar conexiones', [
      { id: 'clave', etiqueta: 'Contraseña del archivo (mínimo 8 caracteres)', ayuda: 'Cifra el archivo; no se guarda en ningún lado' }, { id: 'clave2', etiqueta: 'Repite la contraseña' },
      { id: 'claves', etiqueta: 'Incluir las contraseñas de las bases de datos', tipo: 'check' }], 'Continuar', 'El archivo se cifra con Argon2id y ChaCha20-Poly1305. Sin la contraseña del archivo no se puede leer.');
    if (!v) return;
    if (v.clave !== v.clave2) { await aviso('Las contraseñas no coinciden', 'Escribe la misma contraseña dos veces.'); return exportarConexiones(); }
    try {
      const r = await api('/api/bd/exportar', { metodo: 'POST', texto: JSON.stringify({ clave: v.clave, incluir_claves: v.claves }) });
      await exportarTexto({ texto: r.archivo, nombre: 'conexiones-solh.json', titulo: 'Guardar las conexiones', resumen: `${r.cantidad} ${r.cantidad === 1 ? 'conexión cifrada' : 'conexiones cifradas'}` });
    } catch (e) { await aviso('No se pudo exportar', e.message); }
  }
  async function importarConexiones() {
    const formato = await formatoCopia('Importar conexiones');
    if (formato === 'dbeaver') {
      try { await importarDbeaver(); } catch (e) { await aviso('No se pudo importar', e.message); }
      return;
    }
    if (formato !== 'solh') return;
    const v = await formulario('Importar conexiones', [{ id: 'ruta', etiqueta: 'Archivo (ruta completa)', valor: `${B.casa}/conexiones-solh.json`, elegir: { modo: 'abrir', titulo: 'Importar conexiones', filtros: [{ descripcion: 'Conexiones de SOLH', extensiones: ['.json'] }] } }, { id: 'clave', etiqueta: 'Contraseña del archivo' }], 'Importar', 'Las conexiones se suman a las que ya tienes; si un nombre se repite, se le agrega un número.');
    if (!v) return;
    try {
      const f = await api('/api/editor/leer', { params: { ruta: v.ruta } });
      if (typeof f.contenido !== 'string') throw new Error('Ese archivo no es de texto.');
      const r = await api('/api/bd/importar', { metodo: 'POST', texto: JSON.stringify({ archivo: f.contenido, clave: v.clave }) });
      await cargarConexiones();
      await aviso('Importación lista', `${r.importadas} ${r.importadas === 1 ? 'conexión importada' : 'conexiones importadas'}${r.omitidas ? `; ${r.omitidas} no se pudieron importar` : ''}.`);
    } catch (e) { await aviso('No se pudo importar', e.message); }
  }

  async function borrarConexion(c) {
    const r = await confirmar('Eliminar conexión', `Se olvidará la conexión «${c.nombre}» (la base de datos no se toca).`, [{ texto: 'Cancelar', valor: null }, { texto: 'Eliminar', valor: 'ok', peligro: true, principal: true }]);
    if (r !== 'ok') return;
    try { await api('/api/bd/borrar', { metodo: 'POST', params: { id: c.id } }); } catch (e) { await aviso('No se pudo eliminar', e.message); return; }
    for (const t of [...B.pestanas]) if (t.conexion === c.id) cerrarPestana(t, true);
    B.escritura.delete(c.id);
    await cargarConexiones();
  }

  async function alternarEscritura(c) {
    if (c.motor === 'oracle') return;
    if (B.escritura.has(c.id)) { B.escritura.delete(c.id); decirTodos(); return; }
    const r = await confirmar('Activar escritura', `Con la escritura activa, las consultas sobre «${c.nombre}» podrán modificar datos y estructura. Se desactiva al apagar SOLH. Las órdenes que borran sin condición piden otra confirmación.`,
      [{ texto: 'Cancelar', valor: null }, { texto: 'Activar escritura', valor: 'ok', peligro: true, principal: true }]);
    if (r === 'ok') { B.escritura.add(c.id); decirTodos(); }
  }
  const decirTodos = () => { pintarArbol(); for (const t of B.pestanas) t.pintarBarra?.(); };


  return { cargarConexiones, pedirClave, ejecutar, filas, formularioConexion, exportarConexiones, importarConexiones, borrarConexion, alternarEscritura, decirTodos };
}
