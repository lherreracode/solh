// Operaciones del gestor de archivos que corren como trabajos con avance: copiar, mover, borrar, subir, papelera y comprimidos.
// Recibe `P`, el contexto del panel (estado, nodos y funciones de archivos.js), y lo usa siempre como `P.nombre` al momento de
// llamar: así ve los valores actuales aunque cambien.
import { api } from './api.js';
import { h, bytes, tasa } from './dom.js';
import { unir, crearCola, crearPendientes } from './archivos-tipos.js';

export function crearOperaciones(P) {
  async function esperar(id, avance, detalle, datos, modificar, prefijo = '', actual = null) {
    while (true) {
      const r = await api('/api/archivos/estado', { params: { id } });
      if (r.terminado) {
        if (modificar) {
          await P.refrescar();
          if (['papelera', 'vaciar', 'eliminar', 'restaurar'].includes(datos.accion)) await P.cargarLugares();
          P.contenedor.dispatchEvent(new CustomEvent('solh:archivos-cambio', { bubbles: true, detail: P.contenedor }));
        }
        if (r.error) throw new Error(r.error);
        const hechos = r.resultado?.hechos;
        P.S.mensaje = hechos == null ? '' : hechos === 1 ? '1 elemento procesado' : `${hechos} elementos procesados`;
        P.pintarEstado();
        if (r.resultado?.errores?.length) await P.dialogos.aviso('Operación incompleta', r.resultado.errores.join('\n'));
        return r.resultado;
      }
      if (actual && r.actual) { actual.textContent = r.actual; actual.title = r.actual; }
      if (r.total > 0) { avance.max = r.total; avance.value = Math.min(r.bytes, r.total); }
      detalle.textContent = prefijo + (r.total ? `${Math.round(r.bytes / r.total * 100)} % · ${bytes(r.bytes)} de ${bytes(r.total)}`
        : r.bytes ? bytes(r.bytes) : `${r.elementos} elementos examinados`);
      await new Promise(resolver => setTimeout(resolver, 300));
    }
  }

  async function trabajo(titulo, datos, modificar = true) {
    return P.ejecutar(async () => {
      const { id } = await api('/api/archivos/operacion', { metodo: 'POST', texto: JSON.stringify(datos) });
      const avance = h('progress', { 'aria-label': titulo });
      const detalle = h('span', { role: 'status' });
      // Qué se está procesando: al empezar, lo que se pidió; luego, el archivo que va copiando el servidor.
      const nombres = (datos.rutas ?? []).map(r => r.split('/').pop());
      const inicial = nombres.length === 1 ? nombres[0] : nombres.length ? `${nombres.length} elementos` : '';
      const actual = h('span', { class: 'fm-trabajo-actual', texto: inicial, title: inicial });
      const cancelar = h('button', { type: 'button', class: 'boton-chico', texto: 'Cancelar', onclick: async () => {
        cancelar.disabled = true;
        if (!await P.ejecutar(() => P.post('/api/archivos/estado', { id }))) cancelar.disabled = false;
      } });
      const ficha = h('div', { class: 'fm-trabajo' }, h('strong', { texto: titulo }), cancelar, actual, avance, detalle);
      P.transferencias.append(ficha);
      try { return await esperar(id, avance, detalle, datos, modificar, '', actual); }
      finally { ficha.remove(); }
    });
  }

  /** Borra varios elementos con una sola ficha de progreso: la acción «borrar» del servidor admite uno por petición. */
  async function borrarVarios(rutas) {
    return P.ejecutar(async () => {
      const avance = h('progress', { 'aria-label': 'Eliminando' });
      const detalle = h('span', { role: 'status' });
      let idActual = null;
      const cancelar = h('button', { type: 'button', class: 'boton-chico', texto: 'Cancelar', onclick: async () => {
        if (!idActual) return;
        cancelar.disabled = true;
        if (!await P.ejecutar(() => P.post('/api/archivos/estado', { id: idActual }))) cancelar.disabled = false;
      } });
      const ficha = h('div', { class: 'fm-trabajo' }, h('strong', { texto: 'Eliminando' }), cancelar, avance, detalle);
      P.transferencias.append(ficha);
      try {
        for (let i = 0; i < rutas.length; i++) {
          detalle.textContent = `${i + 1} de ${rutas.length}`;
          const { id } = await api('/api/archivos/operacion', { metodo: 'POST', texto: JSON.stringify({ accion: 'borrar', rutas: [rutas[i]] }) });
          idActual = id;
          await esperar(id, avance, detalle, { accion: 'borrar' }, false, `${i + 1}/${rutas.length} · `);
        }
        await P.refrescar();
        P.contenedor.dispatchEvent(new CustomEvent('solh:archivos-cambio', { bubbles: true, detail: P.contenedor }));
        P.S.mensaje = `${rutas.length} elementos eliminados`;
        P.pintarEstado();
        return { hechos: rutas.length };
      } finally { ficha.remove(); }
    });
  }

  async function operarRemoto(conexion, ruta, accion, datos) {
    if (P.signal.aborted || P.remoto !== conexion || P.S.ruta !== ruta || P.S.cargando) return;
    await P.ejecutar(async () => {
      await P.ftp.operar(conexion, ruta, accion, datos);
      if (P.remoto === conexion && P.S.ruta === ruta && !P.S.cargando) await P.refrescar();
    });
  }

  async function crear(tipo) {
    const conexion = P.remoto;
    if (tipo !== 'carpeta' && P.soloLocal()) return;
    const carpeta = P.S.ruta;
    const nombre = await P.dialogos.pedirTexto(tipo === 'carpeta' ? 'Nueva carpeta' : 'Nuevo archivo', 'Nombre');
    if (!nombre?.trim() || !carpeta) return;
    if (conexion) return operarRemoto(conexion, carpeta, 'crear', { nombre });
    await P.ejecutar(async () => {
      if (nombre.includes('/') || nombre === '.' || nombre === '..') throw new Error('Usa un nombre sin barras.');
      await P.post('/api/archivos/crear', { ruta: unir(carpeta, nombre), tipo });
      await P.refrescar();
    });
  }

  async function renombrar() {
    const [entrada, otra] = P.seleccion();
    if (!entrada || otra || P.enPapelera()) return;
    const conexion = P.remoto;
    const carpeta = P.S.ruta;
    const ruta = unir(carpeta, entrada.nombre);
    const nuevo = await P.dialogos.pedirTexto('Renombrar', 'Nombre nuevo', entrada.nombre);
    if (nuevo?.trim() && nuevo !== entrada.nombre) {
      if (conexion) return operarRemoto(conexion, carpeta, 'renombrar', { nombre: entrada.nombre, nuevo });
      await P.ejecutar(async () => { await P.post('/api/archivos/renombrar', { ruta, nuevo }); await P.refrescar(); });
    }
  }

  async function borrarRemoto(...entradas) {
    const conexion = P.remoto;
    const ruta = P.S.ruta;
    if (!entradas.length) return;
    const [una] = entradas;
    const carpetas = entradas.some(e => e.tipo === 'carpeta');
    const etiqueta = entradas.length === 1 ? `«${una.nombre}»` : `${entradas.length} elementos`;
    const mensaje = `¿Eliminar ${etiqueta} del servidor?${carpetas ? ' Las carpetas se borran con todo su contenido.' : ''} Esta acción no se puede deshacer.`;
    if (!await P.dialogos.confirmar('Eliminar del servidor', mensaje, [
      { texto: 'Cancelar', valor: null, principal: true },
      { texto: 'Eliminar', valor: true, peligro: true },
    ])) return;
    if (P.signal.aborted || P.remoto !== conexion || P.S.ruta !== ruta || P.S.cargando) return;
    await P.ejecutar(async () => {
      try {
        for (const e of entradas) await P.ftp.operar(conexion, ruta, 'borrar', { nombre: e.nombre, carpeta: e.tipo === 'carpeta' });
      } finally {
        // Also after a failure: part of the selection may already be gone.
        if (P.remoto === conexion && P.S.ruta === ruta && !P.S.cargando) await P.refrescar();
      }
    });
  }

  function guardarSeleccion(cortar) {
    if (P.soloLocal()) return;
    const rutas = P.rutasSeleccion();
    if (!rutas.length || (cortar && P.enPapelera())) return;
    P.portapapeles.datos = { rutas, cortar, local: P.S.ruta,
      carpetas: P.seleccion().filter(e => e.tipo === 'carpeta').map(e => unir(P.S.ruta, e.nombre)),
      subibles: P.seleccion().every(e => (e.tipo === 'archivo' || e.tipo === 'carpeta') && !e.enlace) };
    P.S.mensaje = `${rutas.length} elementos ${cortar ? 'para mover' : 'para copiar'}`;
    P.pintarEstado();
  }

  async function politicaColision(coincidencias) {
    const listado = coincidencias.slice(0, 8).join(', ');
    const resto = coincidencias.length > 8 ? ` y ${coincidencias.length - 8} más` : '';
    return P.dialogos.modal({
      titulo: 'Hay nombres repetidos', clase: 'fm-opciones', icono: 'archivo', ancho: 480,
      cuerpoNodo: h('p', { class: 'ed-modal-texto', texto: `Ya existen en el destino: ${listado}${resto}.` }),
      botones: [
        { texto: 'Conservar ambos', descripcion: 'Los nuevos se guardan con otro nombre.', icono: 'mas', valor: 'conservar', principal: true },
        { texto: 'Omitir', descripcion: 'Los repetidos se dejan como están.', icono: 'siguiente', valor: 'omitir' },
        { texto: 'Reemplazar', descripcion: 'Los del destino se pierden.', icono: 'actualizar', valor: 'reemplazar', peligro: true },
        { texto: 'Cancelar', valor: null },
      ],
    });
  }

  async function transferir(rutas, destino, cortar) {
    if (P.soloLocal()) return;
    if (!rutas?.length || !destino || P.enPapelera()) return null;
    const previa = await P.ejecutar(() => api('/api/archivos/conflictos', {
      metodo: 'POST', texto: JSON.stringify({ rutas, destino, mover: cortar }),
    }));
    if (!previa) return null;
    const colision = previa.coincidencias.length ? await politicaColision(previa.coincidencias) : 'omitir';
    if (!colision) return null;
    return trabajo(cortar ? 'Moviendo elementos' : 'Copiando elementos',
      { accion: cortar ? 'mover' : 'copiar', rutas, destino, conservar: colision === 'conservar', reemplazar: colision === 'reemplazar' });
  }

  /** Consulta a solhd cuántos bytes lleva la subida `id` y los muestra en la barra y en `detalle` («1,9 GB de 2,6 GB · 3,5 MB/s ·
   *  quedan 3 min»). Devuelve la función que deja de consultar. */
  function seguirSubida(id, barra, detalle) {
    let vivo = true, temporizador = 0, previa = null, velocidad = null;
    barra.removeAttribute('value'); detalle.textContent = 'Conectando…';
    const restante = s => (s < 60 ? 'menos de 1 min' : s < 3600 ? `${Math.round(s / 60)} min` : `${Math.floor(s / 3600)} h ${Math.round(s % 3600 / 60)} min`);
    const consultar = async () => {
      if (!vivo || P.signal.aborted) return;
      try {
        const r = await api('/api/archivos/ftp/progreso', { metodo: 'POST', params: { id } });
        if (vivo && r?.total != null) {
          const ahora = performance.now();
          if (previa && ahora > previa.t && r.enviados >= previa.enviados) {
            const v = (r.enviados - previa.enviados) / ((ahora - previa.t) / 1000);
            velocidad = velocidad == null ? v : velocidad * 0.7 + v * 0.3; // suavizada para que no salte
          }
          previa = { t: ahora, enviados: r.enviados };
          const partes = [r.total > 0 ? `${bytes(r.enviados)} de ${bytes(r.total)}` : bytes(r.enviados)];
          if (velocidad != null) partes.push(tasa(velocidad));
          if (velocidad > 0 && r.total > r.enviados) partes.push(`quedan ${restante((r.total - r.enviados) / velocidad)}`);
          detalle.textContent = partes.join(' · ');
          if (r.total > 0) { barra.max = r.total; barra.value = Math.min(r.enviados, r.total); }
        }
      } catch { /* una consulta perdida no corta la subida */ }
      if (vivo) temporizador = setTimeout(consultar, 800);
    };
    temporizador = setTimeout(consultar, 300);
    return () => { vivo = false; clearTimeout(temporizador); };
  }

  /** Un archivo que se sube ya existe en el servidor: ¿reemplazarlo u omitirlo? `quedan` es cuántos repetidos siguen después de este. */
  function preguntarReemplazo(nombre, quedan) {
    return P.dialogos.modal({
      titulo: 'El archivo ya existe en el servidor', clase: 'fm-opciones', icono: 'archivo', ancho: 480,
      cuerpoNodo: h('p', { class: 'ed-modal-texto' }, 'Ya hay un archivo ', h('strong', { texto: `«${nombre}»` }), ' en esta carpeta del servidor. ¿Quieres reemplazarlo con el tuyo?'),
      botones: [
        { texto: 'Reemplazar', descripcion: 'Tu archivo pisa al del servidor.', icono: 'actualizar', valor: 'reemplazar', principal: true, peligro: true },
        ...(quedan ? [{ texto: 'Reemplazar todos', descripcion: 'También los repetidos que sigan.', icono: 'actualizar', valor: 'reemplazar-todos', peligro: true }] : []),
        { texto: 'Omitir', descripcion: 'El del servidor queda como está.', icono: 'siguiente', valor: 'omitir' },
        ...(quedan ? [{ texto: 'Omitir todos', descripcion: 'Tampoco se preguntará por los siguientes.', icono: 'siguiente', valor: 'omitir-todos' }] : []),
        { texto: 'Cancelar la subida', valor: null },
      ],
    });
  }

  /** Una carpeta que se sube ya existe en el servidor: combinarla (reemplazando o no los archivos repetidos) u omitirla. */
  function preguntarCombinar(nombre) {
    return P.dialogos.modal({
      titulo: 'La carpeta ya existe en el servidor', clase: 'fm-opciones', icono: 'carpeta', ancho: 480,
      cuerpoNodo: h('p', { class: 'ed-modal-texto' }, 'Ya hay una carpeta ', h('strong', { texto: `«${nombre}»` }), ' en el servidor. ¿Qué quieres hacer?'),
      botones: [
        { texto: 'Combinar sin reemplazar', descripcion: 'Solo se suben los archivos nuevos.', icono: 'carpeta-mas', valor: 'omitir' },
        { texto: 'Combinar y reemplazar', descripcion: 'Los archivos repetidos se reemplazan por los tuyos.', icono: 'actualizar', valor: 'reemplazar', principal: true, peligro: true },
        { texto: 'Omitir la carpeta', descripcion: 'No se sube nada de esta carpeta.', icono: 'siguiente', valor: 'omitir-carpeta' },
        { texto: 'Cancelar la subida', valor: null },
      ],
    });
  }

  const encolar = crearCola();
  const pendientes = crearPendientes();
  /** Copia al servidor lo elegido en una carpeta local: archivos y carpetas enteras (las carpetas se crean en el servidor con todo
   *  su contenido; los enlaces de adentro se saltean y se informan). Si un archivo ya existe en el servidor, pregunta por cada uno si
   *  reemplazarlo u omitirlo; si una carpeta ya existe, si combinarla (reemplazando o no los archivos repetidos) u omitirla. */
  async function subirArchivos(datos) {
    if (P.S.cargando || !P.S.ruta) return;
    if (datos.cortar || !datos.subibles) {
      await P.dialogos.aviso('Copiar al servidor', datos.cortar
        ? 'Al servidor solo se puede copiar: usá Copiar en lugar de Cortar.'
        : 'Los enlaces no se pueden subir. Elegí archivos o carpetas de tu carpeta personal.');
      return;
    }
    const conexion = P.remoto;
    const destino = P.S.ruta;
    const esCarpeta = new Set(datos.carpetas ?? []);
    const elementos = datos.rutas.map(r => ({ nombre: r.split('/').pop(), carpeta: esCarpeta.has(r) }));
    const actual = h('span', { class: 'fm-trabajo-actual', role: 'status' });
    const detalle = h('span', { class: 'fm-trabajo-detalle' });
    const avance = h('progress', { 'aria-label': 'Avance de la subida' }); // sin valor = indeterminada hasta el primer dato
    let cancelada = false, idActual = null, soltar = () => {};
    const cancelar = h('button', { type: 'button', class: 'boton-chico', texto: 'Cancelar', onclick: async () => {
      cancelada = cancelar.disabled = true;
      if (!idActual) { soltar(); ficha.remove(); return; } // still waiting in the queue: nothing to stop on the server
      if (!await P.ejecutar(() => api('/api/archivos/ftp/cancelar', { metodo: 'POST', params: { id: idActual } }))) cancelada = cancelar.disabled = false;
    } });
    const ficha = h('div', { class: 'fm-trabajo' }, h('strong', { texto: 'Copiando al servidor' }), cancelar, actual, avance, detalle);
    const errores = [], omitidos = [];
    let archivos = 0, carpetas = 0, salteados = 0;
    const reemplazar = new Set();
    const combinar = new Map(); // carpeta → 'reemplazar' | 'omitir'
    // Qué archivos ya están en el servidor: se pregunta por cada uno antes de empezar. Si no se puede listar, el servidor igual se niega a pisarlos.
    const enServidor = new Map(); // nombre → es carpeta
    try { for (const e of (await P.ftp.listar(conexion, destino, P.signal)).entradas) enServidor.set(e.nombre, e.tipo === 'carpeta'); } catch { /* sigue sin preguntar */ }
    for (const [nombre, carpeta] of pendientes.en(conexion, destino)) enServidor.set(nombre, carpeta);
    const saltear = new Set();
    for (const { nombre } of elementos.filter(e => e.carpeta && enServidor.get(e.nombre) === true)) {
      const r = await preguntarCombinar(nombre);
      if (!r || P.signal.aborted) return;
      if (r === 'omitir-carpeta') saltear.add(nombre); else combinar.set(nombre, r);
    }
    const repetidos = elementos.filter(e => !e.carpeta && enServidor.get(e.nombre) === false);
    let paraTodos = null;
    for (const [k, { nombre }] of repetidos.entries()) {
      const r = paraTodos ?? await preguntarReemplazo(nombre, repetidos.length - k - 1);
      if (!r || P.signal.aborted) return;
      if (r.endsWith('-todos')) paraTodos = r;
      if (r.startsWith('reemplazar')) reemplazar.add(nombre);
    }
    const omitir = new Set(repetidos.map(e => e.nombre).filter(n => !reemplazar.has(n)));
    salteados = omitir.size + saltear.size;
    const subir = elementos.filter(e => e.carpeta ? !saltear.has(e.nombre) : !omitir.has(e.nombre));
    actual.textContent = `En espera: ${subir.map(e => e.nombre).join(', ')}`;
    avance.value = 0;
    P.transferencias.append(ficha);
    soltar = pendientes.anotar(conexion, destino, subir);
    await encolar(async () => {
      if (cancelada || P.signal.aborted) return;
      avance.removeAttribute('value');
      try {
        for (const [i, { nombre, carpeta }] of subir.entries()) {
          if (P.signal.aborted) return;
          if (cancelada) break;
          actual.textContent = (carpeta ? `${nombre}/ (carpeta completa)` : nombre) + (subir.length > 1 ? ` · ${i + 1} de ${subir.length}` : '');
          const id = typeof crypto.randomUUID === 'function' ? crypto.randomUUID() : `s${Date.now().toString(36)}${Math.random().toString(36).slice(2, 12)}`;
          idActual = id;
          const seguir = seguirSubida(id, avance, detalle);
          try {
            const r = await P.ftp.operar(conexion, destino, carpeta ? 'subir_carpeta' : 'subir',
              { local: datos.local, nombre, progreso: id, ...(reemplazar.has(nombre) ? { reemplazar: true } : {}), ...(combinar.has(nombre) ? { combinar: combinar.get(nombre) } : {}) });
            if (carpeta) {
              archivos += r.archivos ?? 0; carpetas += r.carpetas ?? 0; salteados += r.repetidos ?? 0;
              for (const o of r.omitidos ?? []) omitidos.push(`${nombre}/${o}`);
              for (const e of r.errores ?? []) errores.push(`${nombre}/${e}`);
            } else archivos++;
          } catch (e) { if (!cancelada) errores.push(`${nombre}: ${e.message}`); }
          finally { seguir(); }
        }
        if (P.signal.aborted) return;
        if (P.remoto === conexion && P.S.ruta === destino && !P.S.cargando) await P.refrescar();
        const partes = [archivos === 1 ? '1 archivo' : `${archivos} archivos`];
        if (carpetas) partes.push(carpetas === 1 ? '1 carpeta' : `${carpetas} carpetas`);
        P.S.mensaje = `${partes.join(' y ')} copiados al servidor${salteados ? ` (${salteados === 1 ? '1 omitido' : `${salteados} omitidos`} porque ya existían)` : ''}`;
        if (cancelada) P.S.mensaje = `Subida cancelada · ${P.S.mensaje}`;
        P.pintarEstado();
      } finally { soltar(); ficha.remove(); }
    });
    const enumerar = (titulo, v) => v.length ? `${titulo}:\n${v.slice(0, 30).join('\n')}${v.length > 30 ? `\n… y ${v.length - 30} más` : ''}` : '';
    if (errores.length || omitidos.length) {
      await P.dialogos.aviso(errores.length ? 'No se pudo copiar todo' : 'Copia terminada con elementos salteados',
        [enumerar('Con errores', errores), enumerar('Salteados (enlaces u otros que no se pueden subir)', omitidos)].filter(Boolean).join('\n\n'));
    }
  }

  let bajando = false;
  /** Descarga a la carpeta local `destino` lo elegido en un servidor. Si algún nombre ya existe, pregunta como al copiar: omitir, conservar ambos o reemplazar. */
  async function bajarArchivos({ conexion, ruta, elementos }, destino) {
    if (!elementos.length || !destino) return;
    if (bajando) { await P.dialogos.aviso('Descargar', 'Espera a que termine la descarga en curso.'); return; }
    const local = await P.ejecutar(() => api('/api/archivos/lista', { params: { ruta: destino } }));
    if (!local) return;
    const existentes = new Set(local.entradas.map(e => e.nombre));
    const repetidos = elementos.filter(e => existentes.has(e.nombre)).map(e => e.nombre);
    const colision = repetidos.length ? await politicaColision(repetidos) : 'omitir';
    if (!colision) return;
    if (colision === 'omitir') elementos = elementos.filter(e => !existentes.has(e.nombre));
    if (!elementos.length) return;
    const actual = h('span', { class: 'fm-trabajo-actual', role: 'status' });
    const detalle = h('span', { class: 'fm-trabajo-detalle' });
    const avance = h('progress', { 'aria-label': 'Avance de la descarga' });
    const ficha = h('div', { class: 'fm-trabajo' }, h('strong', { texto: 'Descargando del servidor' }), actual, avance, detalle);
    const errores = [];
    let archivos = 0, carpetas = 0;
    bajando = true;
    P.transferencias.append(ficha);
    try {
      for (const [i, { nombre, carpeta }] of elementos.entries()) {
        if (P.signal.aborted) return;
        actual.textContent = (carpeta ? `${nombre}/ (carpeta completa)` : nombre) + (elementos.length > 1 ? ` · ${i + 1} de ${elementos.length}` : '');
        const id = typeof crypto.randomUUID === 'function' ? crypto.randomUUID() : `b${Date.now().toString(36)}${Math.random().toString(36).slice(2, 12)}`;
        const seguir = seguirSubida(id, avance, detalle);
        try {
          const r = await P.ftp.operar(conexion, ruta, carpeta ? 'bajar_carpeta' : 'bajar',
            { local: destino, nombre, progreso: id, ...(existentes.has(nombre) ? { colision } : {}) });
          if (carpeta) {
            archivos += r.archivos ?? 0; carpetas += r.carpetas ?? 0;
            for (const e of r.errores ?? []) errores.push(`${nombre}/${e}`);
          } else archivos++;
        } catch (e) { errores.push(`${nombre}: ${e.message}`); }
        finally { seguir(); }
      }
      if (P.signal.aborted) return;
      if (!P.remoto && !P.S.cargando) await P.refrescar();
      const partes = [archivos === 1 ? '1 archivo' : `${archivos} archivos`];
      if (carpetas) partes.push(carpetas === 1 ? '1 carpeta' : `${carpetas} carpetas`);
      P.S.mensaje = `Descarga: ${partes.join(' y ')}`;
      P.pintarEstado();
    } finally {
      ficha.remove();
      bajando = false;
    }
    if (errores.length) await P.dialogos.aviso('No se pudo descargar todo', `${errores.slice(0, 30).join('\n')}${errores.length > 30 ? `\n… y ${errores.length - 30} más` : ''}`);
  }

  async function pegar() {
    const datos = P.portapapeles.datos;
    if (!datos) return;
    if (P.remoto) return subirArchivos(datos);
    const r = await transferir(datos.rutas, P.S.ruta, datos.cortar);
    if (r && datos.cortar && P.portapapeles.datos === datos) {
      P.portapapeles.datos = r.pendientes?.length ? { rutas: r.pendientes, cortar: true } : null;
    }
  }

  async function descartar(inicial) {
    if (P.remoto) return borrarRemoto(...P.seleccion()); // a server has no trash
    const rutas = P.rutasSeleccion();
    if (!rutas.length) return;
    const unico = rutas.length === 1;
    const etiqueta = unico ? `«${rutas[0].split('/').pop()}»` : `${rutas.length} elementos`;
    const accion = await P.dialogos.modal({
      titulo: unico ? 'Eliminar elemento' : 'Eliminar elementos',
      clase: 'fm-opciones', icono: 'papelera', ancho: 440,
      cuerpoNodo: h('p', { class: 'ed-modal-texto' }, '¿Qué quieres hacer con ', h('strong', { texto: etiqueta }), '?'),
      botones: [
        { texto: 'A la papelera', descripcion: 'Puedes recuperar la selección después.', icono: 'papelera',
          valor: 'papelera', principal: inicial !== 'eliminar' },
        { texto: 'Eliminar para siempre', descripcion: 'Esta acción no se puede deshacer.', icono: 'cerrar',
          valor: 'eliminar', peligro: true, principal: inicial === 'eliminar' },
        { texto: 'Cancelar', valor: null },
      ],
    });
    if (!accion) return;
    if (accion === 'papelera') {
      if (P.enPapelera()) { await P.dialogos.aviso('Ya está en la papelera', rutas.length === 1 ? 'Ese elemento ya está en la papelera.' : 'Esos elementos ya están en la papelera.'); return; }
      await trabajo('Enviando a la papelera', { accion: 'papelera', rutas });
      return;
    }
    if (!await P.confirmar('Eliminar definitivamente', `Se eliminarán ${etiqueta} de forma permanente. Esta acción no se puede deshacer.`, 'Eliminar')) return;
    if (P.enPapelera()) await trabajo('Eliminando', { accion: 'eliminar', rutas });
    else await borrarVarios(rutas);
  }

  async function restaurar() {
    if (P.soloLocal()) return;
    const rutas = P.rutasSeleccion();
    if (!rutas.length) return;
    if (await P.confirmar('Restaurar', 'Los elementos vuelven a su carpeta original. Si hay un nombre repetido, se conservarán ambos.', 'Restaurar')) {
      await trabajo('Restaurando', { accion: 'restaurar', rutas, conservar: true });
    }
  }

  async function vaciar() {
    if (P.soloLocal()) return;
    if (await P.confirmar('Vaciar la papelera', 'Se eliminará definitivamente todo el contenido de la papelera.', 'Vaciar')) {
      await trabajo('Vaciando la papelera', { accion: 'vaciar' });
    }
  }

  async function comprimir() {
    if (P.soloLocal()) return;
    const elegidos = P.seleccion();
    const rutas = P.rutasSeleccion();
    const destino = P.S.ruta;
    if (!rutas.length) return;
    const sugerido = elegidos.length === 1 ? elegidos[0].nombre + '.zip' : 'Archivo.zip';
    const nombre = await P.dialogos.pedirTexto('Comprimir selección', 'Nombre del archivo (.zip o .tar.gz)', sugerido, 'Comprimir');
    if (nombre?.trim()) await trabajo('Comprimiendo', { accion: 'comprimir', rutas, destino, nombre, conservar: true });
  }

  /** Vuelca el contenido del archivo comprimido en la carpeta que se está viendo, sin crear una subcarpeta. */
  async function descomprimirAqui(ruta) {
    if (P.soloLocal()) return;
    await trabajo('Descomprimiendo aquí', { accion: 'extraer-aqui', rutas: [ruta], destino: P.S.ruta });
  }
  return { esperar, trabajo, borrarVarios, operarRemoto, crear, renombrar, borrarRemoto, guardarSeleccion, politicaColision, transferir, seguirSubida, subirArchivos, bajarArchivos, pegar, descartar, restaurar, vaciar, comprimir, descomprimirAqui };
}
