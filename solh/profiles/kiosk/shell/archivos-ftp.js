import { api } from './api.js';
import { almacen, bytes, h, ico } from './dom.js';
import { extension, ICONO_LUGAR, ordenar, unir } from './archivos-tipos.js';
import { escribirFileZilla, leerFileZilla, maximoXml } from './ftp-filezilla.js';

const clavePerfiles = 'fm.ftp';
const cambioPerfiles = 'solh:conexiones-ftp';
const nombreProtocolo = p => p === 'ftp-auto' ? 'FTP (TLS si disponible)' : p.toUpperCase();

function perfiles() {
  try {
    const lista = JSON.parse(almacen.leer(clavePerfiles, '[]'));
    if (Array.isArray(lista)) return lista.filter(p => p?.id && ['ftp', 'ftp-auto', 'ftps', 'sftp'].includes(p.protocolo) && typeof p.servidor === 'string');
  } catch { /* Sin perfiles guardados. */ }
  return [];
}

function guardar(perfil) {
  const otros = perfiles().filter(p => p.id !== perfil.id);
  if (!perfil.quitar) otros.push(perfil);
  almacen.guardar(clavePerfiles, JSON.stringify(otros));
  document.dispatchEvent(new Event(cambioPerfiles));
}

const cancelar = { texto: 'Cancelar', valor: null };
const campo = (atributos = {}) => h('input', { class: 'aj-campo', ...atributos });
const etiqueta = (texto, control) => h('label', {}, h('span', { texto }), control);
/** Casilla «Guardar la contraseña» (marcada por omisión). La contraseña la guarda cifrada solhd; la interfaz solo la solicita al exportar. */
const casillaGuardar = () => {
  const casilla = h('input', { type: 'checkbox', checked: true });
  return { casilla, nodo: h('label', { class: 'fm-ftp-guardar' }, casilla, h('span', { texto: 'Guardar la contraseña (no la vuelve a pedir)' })) };
};

/** Selector local con el mismo diálogo y los mismos lugares que Archivos. */
async function elegirXml(dialogos, vida) {
  let carpeta;
  let elegido;
  let pendiente;
  let botonImportar;
  const control = new AbortController();
  const signal = AbortSignal.any([vida, control.signal]);
  const lugares = h('nav', { class: 'fm-importar-lugares', 'aria-label': 'Lugares' });
  const lista = h('ul', { class: 'fm-importar-lista', 'aria-label': 'Carpetas y archivos XML' });
  const estado = h('p', { class: 'fm-ftp-ayuda', role: 'status' });
  const ruta = campo({ 'aria-label': 'Ruta de la carpeta', spellcheck: 'false',
    onkeydown: e => {
      if (e.key !== 'Enter') return;
      e.preventDefault();
      e.stopPropagation();
      if (ruta.value.trim()) cargar(ruta.value.trim());
    },
  });
  const subir = h('button', { class: 'aj-boton fm-importar-subir', type: 'button', disabled: true,
    title: 'Subir a la carpeta superior', 'aria-label': 'Subir a la carpeta superior',
    onclick: () => cargar(carpeta.padre, true),
  }, ico('subir'));

  function seleccionar(archivo, fila) {
    elegido = archivo;
    lista.querySelector('[aria-pressed="true"]')?.setAttribute('aria-pressed', 'false');
    fila?.setAttribute('aria-pressed', 'true');
    botonImportar.disabled = !archivo || archivo.tamano > maximoXml;
    estado.classList.toggle('fm-ftp-error', !!archivo && archivo.tamano > maximoXml);
    if (!archivo) estado.textContent = '';
    else estado.textContent = botonImportar.disabled ? 'El archivo supera 1 MB.' : `Seleccionado: ${archivo.nombre}`;
  }

  async function cargar(destino, enfocarLista = false) {
    if (enfocarLista) ruta.focus();
    pendiente?.abort();
    const lectura = pendiente = new AbortController();
    seleccionar(null);
    subir.disabled = true;
    lista.replaceChildren();
    estado.textContent = 'Cargando carpeta…';
    try {
      const d = await api('/api/archivos/lista', { params: { ruta: destino },
        signal: AbortSignal.any([signal, lectura.signal]) });
      if (signal.aborted || lectura.signal.aborted) return;
      carpeta = d;
      ruta.value = d.ruta;
      subir.disabled = !d.padre;
      for (const acceso of lugares.children) acceso.setAttribute('aria-current', String(acceso.title === d.ruta));
      const entradas = ordenar(d.entradas.filter(e => !e.roto &&
        (e.tipo === 'carpeta' || (e.tipo === 'archivo' && extension(e.nombre) === 'xml'))),
      { campo: 'nombre', asc: true });
      for (const entrada of entradas) {
        const esCarpeta = entrada.tipo === 'carpeta';
        const destino = unir(d.ruta, entrada.nombre);
        const fila = h('button', { class: 'fm-importar-fila', type: 'button', title: entrada.nombre,
          'aria-pressed': esCarpeta ? null : 'false',
          onclick: () => {
            if (esCarpeta) cargar(destino, true);
            else seleccionar({ ...entrada, ruta: destino }, fila);
          },
        }, ico(esCarpeta ? 'carpeta' : 'codigo', esCarpeta ? 't-carpeta' : 't-codigo'),
        h('span', { texto: entrada.nombre }), !esCarpeta && h('small', { texto: bytes(entrada.tamano) }));
        lista.append(h('li', {}, fila));
      }
      if (!entradas.length) estado.textContent = 'No hay carpetas ni archivos XML en esta ubicación.';
      else estado.textContent = d.truncado ? 'Se muestran los primeros resultados de la carpeta.' : '';
      if (enfocarLista && document.activeElement === ruta) lista.querySelector('button')?.focus();
    } catch (e) {
      if (signal.aborted || lectura.signal.aborted) return;
      subir.disabled = !carpeta?.padre;
      estado.classList.add('fm-ftp-error');
      estado.textContent = e.message;
    }
  }

  async function iniciar() {
    const [accesos, unidades] = await Promise.all([
      api('/api/archivos/lugares', { signal }).catch(() => []),
      api('/api/archivos/unidades', { signal }).catch(() => null),
    ]);
    if (signal.aborted) return;
    const montadas = (unidades?.blockdevices ?? []).filter(u => u.mountpoint && u.mountpoint !== '/' && u.type !== 'loop')
      .map(u => ({ nombre: u.label || u.path.split('/').pop(), ruta: u.mountpoint }));
    lugares.replaceChildren(...accesos.concat(montadas).map(l => h('button', {
      class: 'fm-lugar', type: 'button', title: l.ruta, onclick: () => cargar(l.ruta),
    }, ico(ICONO_LUGAR[l.id] ?? 'disk'), h('span', { texto: l.nombre }))));
    if (!pendiente) await cargar(accesos.find(l => l.id === 'descargas')?.ruta ?? accesos[0]?.ruta ?? '/');
  }

  const ok = await dialogos.modal({
    titulo: 'Importar conexiones de FileZilla', icono: 'subir', ancho: 720,
    cuerpoNodo: h('div', { class: 'fm-importar' },
      h('p', { class: 'fm-ftp-ayuda', texto: 'Seleccioná el archivo XML exportado desde el Gestor de sitios de FileZilla.' }),
      h('div', { class: 'fm-importar-barra' }, subir, ruta),
      h('div', { class: 'fm-importar-explorador' }, lugares, lista), estado),
    botones: [cancelar, { texto: 'Importar', valor: 'ok', principal: true,
      validar: () => !!elegido && elegido.tamano <= maximoXml }],
    enfocar: () => {
      botonImportar = ruta.closest('[role="dialog"]').querySelector('[data-valor="ok"]');
      botonImportar.disabled = true;
      estado.textContent = 'Cargando ubicaciones…';
      iniciar();
      return ruta;
    },
  });
  control.abort();
  return ok === 'ok' ? elegido : null;
}

export function crearFtp(dialogos, repintar, vida, conexiones, navegar, activo, volver, arbol) {
  let desplegado = false;
  document.addEventListener(cambioPerfiles, () => {
    if (activo() && !conexiones.has(activo())) volver();
    else repintar();
  }, { signal: vida });

  /** Conecta con `clave` (`undefined` = la guardada en solhd). `recordar`: true guarda la contraseña, false la olvida, null no toca nada. */
  async function conectar(perfil, clave, recordar = null) {
    const conexion = { perfil, clave };
    if (!await navegar(conexion, perfil.ruta)) return false;
    conexiones.set(perfil.id, conexion);
    desplegado = true;
    if (recordar !== null) {
      const p = { ...conexion.perfil };
      delete p.claveGuardada; delete p.sinClave;
      try {
        if (recordar && clave) {
          await api('/api/archivos/ftp/clave', { metodo: 'POST', params: { id: p.id }, texto: clave });
          p.claveGuardada = true;
          conexion.clave = undefined; // en adelante la pone solhd
        } else {
          await api('/api/archivos/ftp/olvidar', { metodo: 'POST', params: { id: p.id } });
          if (recordar) p.sinClave = true; // servidor sin contraseña o SFTP con clave SSH: conectar directo
        }
      } catch (e) {
        dialogos.aviso('Guardar la contraseña', `Se conectó, pero no se pudo guardar la contraseña: ${e.message}`);
      }
      conexion.perfil = p;
    }
    guardar(conexion.perfil);
    return true;
  }

  async function listar(conexion, ruta, signal) {
    let { perfil } = conexion;
    const consultar = () => api('/api/archivos/ftp/listar', { metodo: 'POST',
      json: { ...perfil, clave: conexion.clave, ruta }, signal });
    let r = await consultar();
    if (r.huella_servidor && !signal.aborted) {
      // FTPS: the certificate is not valid for this name or not from a known authority (shared hosting, IP address, self-signed); the fingerprint the
      // user accepts is the only certificate taken from then on.
      const aceptar = await dialogos.confirmar(perfil.protocolo === 'sftp' ? 'Verificar servidor SFTP' : 'Verificar el certificado del servidor',
        perfil.protocolo === 'sftp'
          ? `Compará esta huella con la que te dio el administrador de ${perfil.servidor}: ${r.huella_servidor}`
          : `El certificado de ${perfil.servidor} no es válido para ese nombre o no lo emitió una autoridad reconocida. Si confías en este servidor, compara esta huella con la que te dio tu proveedor: ${r.huella_servidor}`,
        [cancelar, { texto: 'Confiar y conectar', valor: 'ok', principal: true }]);
      signal.throwIfAborted();
      if (aceptar !== 'ok') throw new Error('Conexión cancelada.');
      perfil = { ...perfil, huella: r.huella_servidor };
      r = await consultar();
    }
    if (!Array.isArray(r.filas)) throw new Error('El servidor no devolvió la lista de archivos.');
    // Servidor ya conocido por known_hosts: se fija su huella para poder modificar archivos.
    if (perfil.protocolo === 'sftp' && !perfil.huella && typeof r.huella === 'string') perfil = { ...perfil, huella: r.huella };
    conexion.perfil = perfil;
    return {
      ruta: r.ruta,
      padre: r.ruta !== '/' && r.ruta.startsWith('/') ? r.ruta.replace(/\/+$/, '').replace(/\/[^/]+$/, '') || '/' : null,
      truncado: r.truncada,
      entradas: r.filas.map(f => ({
        nombre: f.nombre, tipo: f.carpeta ? 'carpeta' : 'archivo',
        tamano: f.tamano, modificado: null, oculto: f.nombre.startsWith('.'),
      })),
    };
  }

  async function operar(conexion, ruta, accion, datos) {
    const r = await api(`/api/archivos/ftp/${accion}`, { metodo: 'POST',
      json: { ...conexion.perfil, clave: conexion.clave, ruta, ...datos }, signal: vida });
    if (r?.ok !== true) throw new Error('El servidor no confirmó la operación.');
    return r;
  }

  /** Sin `existente`, agrega y conecta. Con él, edita ese perfil y lo guarda (sin conectar). */
  async function agregar(existente = null) {
    const editando = existente?.id ? existente : null;
    const protocolo = h('select', { class: 'aj-select' }, ['FTP', 'SFTP'].map(p =>
      h('option', { value: p.toLowerCase(), texto: p })));
    const nombre = campo({ maxlength: 80, placeholder: 'Servidor de trabajo' });
    const servidor = campo({ maxlength: 253, placeholder: 'servidor.ejemplo.com', spellcheck: 'false' });
    const puerto = campo({ type: 'number', min: 1, max: 65535, placeholder: '21' });
    const usuario = campo({ maxlength: 128, autocomplete: 'username' });
    const clave = campo({ type: 'password', maxlength: 512, autocomplete: 'off' });
    const ruta = campo({ maxlength: 512, placeholder: '/' });
    const recordar = casillaGuardar();
    const ayuda = h('p', { class: 'fm-ftp-ayuda' });
    const error = h('p', { class: 'fm-ftp-error', role: 'alert' });
    const actualizar = () => {
      puerto.placeholder = protocolo.value === 'sftp' ? '22' : '21';
      ayuda.textContent = protocolo.value === 'sftp'
        ? 'Dejá la contraseña vacía para usar una clave SSH configurada.'
        : 'FTP transmite la contraseña sin cifrar. Usá SFTP si el servidor lo admite.';
    };
    protocolo.addEventListener('change', actualizar);
    actualizar();
    if (editando) {
      protocolo.value = editando.protocolo; nombre.value = editando.nombre; servidor.value = editando.servidor;
      puerto.value = editando.puerto; usuario.value = editando.usuario ?? ''; ruta.value = editando.ruta === '.' ? '' : (editando.ruta ?? '');
      clave.placeholder = editando.claveGuardada ? 'Vacía: se conserva la guardada' : '';
      recordar.casilla.checked = !!editando.claveGuardada;
      actualizar();
    }
    const res = await dialogos.modal({
      titulo: editando ? `Editar conexión ${editando.nombre}` : 'Agregar conexión FTP o SFTP', icono: 'ftp', ancho: 500,
      cuerpoNodo: h('div', { class: 'fm-ftp-form' },
        etiqueta('Nombre (opcional)', nombre), etiqueta('Protocolo', protocolo),
        etiqueta('Servidor', servidor), etiqueta('Puerto', puerto),
        etiqueta('Usuario', usuario), etiqueta('Contraseña', clave),
        etiqueta('Carpeta inicial (opcional)', ruta), recordar.nodo, ayuda, error),
      botones: [cancelar, { texto: editando ? 'Guardar' : 'Conectar', valor: 'ok', principal: true, validar: () => {
        const host = servidor.value.trim();
        if (!host || /[\s/]/.test(host)) {
          error.textContent = 'Ingresá el nombre o la dirección del servidor.';
          servidor.focus();
          return false;
        }
        if (!puerto.validity.valid) {
          error.textContent = 'El puerto debe estar entre 1 y 65535.';
          puerto.focus();
          return false;
        }
        if (protocolo.value === 'sftp' && !usuario.value.trim()) {
          error.textContent = 'Ingresá el usuario de SFTP.';
          usuario.focus();
          return false;
        }
        return true;
      } }],
      enfocar: () => servidor,
    });
    if (res !== 'ok' || vida.aborted) return;
    const perfil = {
      id: crypto.randomUUID(), nombre: nombre.value.trim() || servidor.value.trim(),
      protocolo: protocolo.value, servidor: servidor.value.trim(),
      puerto: Number(puerto.value || puerto.placeholder), usuario: usuario.value.trim(), ruta: ruta.value.trim() || '.',
    };
    if (editando) {
      await guardarEdicion(editando, perfil, clave.value, recordar.casilla.checked);
      clave.value = '';
      return;
    }
    const intento = conectar(perfil, clave.value, recordar.casilla.checked);
    clave.value = '';
    await intento;
  }

  /** Aplica la edición de un perfil: conserva el id, corta la sesión abierta y no reusa la contraseña guardada ni la huella si cambió el destino. */
  async function guardarEdicion(anterior, nuevo, clave, recordar) {
    const p = { ...nuevo, id: anterior.id };
    const mismoDestino = p.protocolo === anterior.protocolo && p.servidor === anterior.servidor
      && p.puerto === anterior.puerto && p.usuario === anterior.usuario;
    if (mismoDestino && anterior.huella) p.huella = anterior.huella;
    let conservar = mismoDestino && !clave && anterior.claveGuardada && recordar;
    if (anterior.sinClave && mismoDestino && !clave && recordar) p.sinClave = true;
    try {
      if (clave && recordar) {
        await api('/api/archivos/ftp/clave', { metodo: 'POST', params: { id: p.id }, texto: clave });
        conservar = true;
      } else if (!conservar && anterior.claveGuardada) {
        await api('/api/archivos/ftp/olvidar', { metodo: 'POST', params: { id: p.id } });
      }
    } catch (e) {
      dialogos.aviso('Editar conexión', `Se guardaron los datos, pero no la contraseña: ${e.message}`);
      conservar = false;
    }
    if (conservar) p.claveGuardada = true;
    const estabaConectado = conexiones.has(p.id);
    if (estabaConectado) desconectar(anterior);
    guardar(p);
    if (estabaConectado) dialogos.aviso('Editar conexión', 'Se guardaron los cambios. Vuelve a conectar para usarlos.');
  }

  async function abrir(perfil) {
    const conexion = conexiones.get(perfil.id);
    if (conexion) {
      await navegar(conexion, perfil.ruta);
      return;
    }
    // Contraseña guardada (o conexión sin contraseña): directo. Si no funciona (la cambiaron en el servidor), se pide de nuevo.
    const guardada = perfil.claveGuardada || perfil.sinClave;
    if (guardada && await conectar(perfil, perfil.claveGuardada ? undefined : '')) return;
    if (vida.aborted) return;
    const clave = campo({ type: 'password', maxlength: 512, autocomplete: 'off' });
    const recordar = casillaGuardar();
    const res = await dialogos.modal({
      titulo: perfil.nombre, icono: 'ftp',
      cuerpoNodo: h('div', { class: 'fm-ftp-form' }, etiqueta('Contraseña', clave), recordar.nodo,
        h('p', { class: 'fm-ftp-ayuda', texto: (guardada ? 'La contraseña guardada no funcionó. ' : '') + (perfil.protocolo === 'sftp'
          ? 'Dejala vacía para usar una clave SSH configurada.' : 'Dejala vacía si el servidor lo permite.') })),
      botones: [cancelar, { texto: 'Conectar', valor: 'ok', principal: true }], enfocar: () => clave,
    });
    const intento = res === 'ok' && !vida.aborted ? conectar(perfil, clave.value, recordar.casilla.checked) : null;
    clave.value = '';
    await intento;
  }

  /** Desconecta: olvida la conexión de esta sesión (y la contraseña escrita, si no se guardó) y, si se estaba viendo, vuelve atrás.
   *  No hay una sesión abierta en el servidor: cada operación se conecta y se desconecta sola. */
  function desconectar(perfil) {
    if (!conexiones.delete(perfil.id)) return;
    if (activo() === perfil.id) volver(); else repintar();
  }

  async function quitar(perfil) {
    const r = await dialogos.confirmar('Quitar conexión', `¿Quitar «${perfil.nombre}» de Archivos?`,
      [cancelar, { texto: 'Quitar', valor: 'ok', peligro: true, principal: true }]);
    if (r === 'ok') {
      conexiones.delete(perfil.id);
      guardar({ id: perfil.id, quitar: true });
      api('/api/archivos/ftp/olvidar', { metodo: 'POST', params: { id: perfil.id } }).catch(() => { /* sin contraseña guardada */ });
    }
  }

  async function importar() {
    const elegido = await elegirXml(dialogos, vida);
    if (!elegido || vida.aborted) return;
    try {
      const archivo = await api('/api/editor/leer', { params: { ruta: elegido.ruta }, signal: vida });
      if (vida.aborted) return;
      if (archivo.tamano > maximoXml) throw new Error('El archivo supera 1 MB.');
      const { sitios, omitidos } = leerFileZilla(archivo.contenido);
      if (!sitios.length) throw new Error(omitidos ? 'El XML no contiene sitios compatibles.' : 'El XML no contiene sitios.');
      const claves = Object.fromEntries(sitios.filter(s => s.clave).map(s => [s.perfil.id, s.clave]));
      const ids = Object.keys(claves);
      if (ids.length) await api('/api/archivos/ftp/importar-claves', { metodo: 'POST', json: claves });
      try {
        const lista = perfiles().concat(sitios.map(s => s.perfil));
        localStorage.setItem('solh.' + clavePerfiles, JSON.stringify(lista));
      } catch {
        await Promise.allSettled(ids.map(id => api('/api/archivos/ftp/olvidar', { metodo: 'POST', params: { id } })));
        throw new Error('No se pudieron guardar los perfiles en el almacenamiento del escritorio.');
      }
      document.dispatchEvent(new Event(cambioPerfiles));
      if (!vida.aborted) await dialogos.aviso('Importación completada',
        `Conexiones importadas: ${sitios.length}.${omitidos ? ` Sitios incompatibles omitidos: ${omitidos}.` : ''}`);
    } catch (e) {
      if (!vida.aborted) await dialogos.aviso('No se pudieron importar las conexiones', e.message);
    }
  }

  async function exportar() {
    const ok = await dialogos.confirmar('Exportar conexiones a FileZilla',
      'El XML incluye las contraseñas guardadas en base64, que se pueden leer sin una clave. Guardalo en un lugar privado.',
      [cancelar, { texto: 'Exportar con contraseñas', valor: 'ok', principal: true }]);
    if (ok !== 'ok' || vida.aborted) return;
    try {
      const lista = perfiles();
      if (!lista.length) throw new Error('No hay conexiones guardadas.');
      const ids = lista.filter(p => p.claveGuardada).map(p => p.id);
      const claves = ids.length ? await api('/api/archivos/ftp/exportar-claves', { metodo: 'POST', json: ids, signal: vida }) : {};
      if (vida.aborted) return;
      const xml = escribirFileZilla(lista, claves);
      const url = URL.createObjectURL(new Blob([xml], { type: 'application/xml' }));
      const enlace = h('a', { href: url, download: 'sitemanager.xml' });
      document.body.append(enlace);
      enlace.click();
      enlace.remove();
      setTimeout(() => URL.revokeObjectURL(url), 30_000);
    } catch (e) {
      if (!vida.aborted) await dialogos.aviso('No se pudieron exportar las conexiones', e.message);
    }
  }

  const botonIcono = (icono, nombre, onclick) => h('button', {
    class: 'fm-btn', type: 'button', title: nombre, 'aria-label': nombre, onclick,
  }, ico(icono));
  const pintar = () => {
    const lista = h('ul', { class: arbol ? 'fm-ftp-conexiones' : null, hidden: !!arbol && !desplegado },
      perfiles().map(p => {
        const conectado = conexiones.has(p.id);
        const esActivo = activo() === p.id;
        const detalle = nombreProtocolo(p.protocolo) + (conectado ? ' · Conectado' : p.claveGuardada ? ' · Contraseña guardada' : '');
        const descripcion = `${p.nombre} · ${detalle} · ${p.servidor}:${p.puerto}`;
        const rama = arbol && esActivo ? arbol() : null;
        const fila = h(arbol ? 'div' : 'li', { class: 'fm-lugar-fila' },
          rama?.control ?? (arbol && h('span', { class: 'fm-ftp-rama', 'aria-hidden': 'true' })),
          h('button', { class: 'fm-lugar', type: 'button', title: descripcion,
            'aria-label': p.nombre, 'aria-current': esActivo ? 'true' : null, onclick: () => abrir(p) },
          ico(arbol && esActivo ? 'carpeta' : 'ftp', arbol && esActivo ? 't-carpeta' : 't-ftp'),
          h('span', {}, p.nombre, !arbol && h('small', { texto: detalle }))),
          conectado
            ? botonIcono('power', `Desconectar ${p.nombre}`, () => desconectar(p))
            : botonIcono('enlace', `Conectar ${p.nombre}`, () => abrir(p)),
          botonIcono('editar', `Editar conexión ${p.nombre}`, () => agregar(p)),
          botonIcono('cerrar', `Quitar conexión ${p.nombre}`, () => quitar(p)));
        return arbol ? h('li', {}, fila, rama?.contenido) : fila;
      }));
    const seccion = arbol && h('button', { type: 'button', class: 'fm-ftp-seccion', 'aria-expanded': String(desplegado),
      onclick: () => {
        desplegado = !desplegado;
        seccion.setAttribute('aria-expanded', String(desplegado));
        lista.hidden = !desplegado;
      },
    }, ico('chevron', 'fm-ftp-flecha'), ico('ftp', 't-ftp'), 'FTP');
    return [
      h('div', { class: 'fm-ftp-cab' }, seccion || h('h3', {}, ico('ftp', 't-ftp'), 'FTP'),
        h('div', { class: 'fm-ftp-acciones' },
          botonIcono('subir', 'Importar conexiones de FileZilla', importar),
          botonIcono('descargas', 'Exportar conexiones a FileZilla', exportar),
          botonIcono('mas', 'Agregar conexión FTP o SFTP', () => agregar()))),
      lista,
    ];
  };
  return { pintar, listar, operar, desconectar };
}
