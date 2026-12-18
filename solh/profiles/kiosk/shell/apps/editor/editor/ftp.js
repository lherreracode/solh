import { api } from '../../../api.js';
import { crearFtp } from '../../../archivos-ftp.js';
import { bytes, h, ico } from '../../../dom.js';
import { unir } from '../../../archivos-tipos.js';

export function operarTextoRemoto({ conexion, carpeta, nombre }, accion, signal, datos = {}) {
  return api('/api/archivos/ftp/' + accion, {
    metodo: 'POST', signal,
    json: { ...conexion.perfil, clave: conexion.clave, ruta: carpeta, nombre, ...datos },
  });
}

/** Explorador FTP/SFTP del lateral del Editor. Conectado, deja crear archivos y carpetas: en la carpeta que se está viendo (botones de
 *  la barra de la ruta) o dentro de una subcarpeta (menú contextual). El servidor nunca pisa un nombre que ya existe. */
export function crearExploradorFtp({ panel, dialogos, abrir, signal, categoria, ICONO, collator, menu }) {
  const conexiones = new Map();
  const lugares = h('div', { class: 'fm-lugares ed-ftp-lugares' });
  const estado = h('p', { class: 'ed-vacio', role: 'status', texto: 'Elegí una conexión.' });
  const archivos = h('div', { role: 'group', 'aria-label': 'Archivos remotos' });
  panel.append(lugares, estado, archivos);
  let activo = null;
  let consulta = null;

  const repintar = () => lugares.replaceChildren(...ftp.pintar());
  let actual = null; // { conexion, ruta } de la carpeta que se está viendo

  /** Crea un archivo vacío (y lo abre) o una carpeta dentro de `carpeta`; después vuelve a listar la carpeta que se está viendo. */
  async function crearEn(conexion, carpeta, tipo) {
    const archivo = tipo === 'archivo';
    const nombre = (await dialogos.pedirTexto(archivo ? 'Nuevo archivo en el servidor' : 'Nueva carpeta en el servidor',
      `Nombre ${archivo ? 'del archivo' : 'de la carpeta'} en ${carpeta}`, '', 'Crear'))?.trim();
    if (!nombre) return;
    if (nombre.includes('/') || nombre === '.' || nombre === '..') {
      await dialogos.aviso('Nombre no válido', 'Escribí solo el nombre, sin «/».');
      return;
    }
    try {
      const r = archivo
        ? await operarTextoRemoto({ conexion, carpeta, nombre }, 'guardar_texto', signal, { texto: '', nuevo: true })
        : await api('/api/archivos/ftp/crear', { metodo: 'POST', signal, json: { ...conexion.perfil, clave: conexion.clave, ruta: carpeta, nombre } });
      if (r?.ok !== true) throw new Error('El servidor no confirmó la operación.');
    } catch (e) {
      if (!signal.aborted) await dialogos.aviso(archivo ? 'No se pudo crear el archivo' : 'No se pudo crear la carpeta', e.message);
      return;
    }
    if (actual?.conexion === conexion) await navegar(conexion, actual.ruta);
    if (archivo) abrir({ conexion, carpeta, nombre });
  }
  const accionesCrear = (conexion, carpeta) => [
    ['Nuevo archivo…', () => crearEn(conexion, carpeta, 'archivo')],
    ['Nueva carpeta…', () => crearEn(conexion, carpeta, 'carpeta')],
  ];
  function volver() {
    consulta?.abort();
    activo = null;
    actual = null;
    archivos.replaceChildren();
    estado.textContent = 'Elegí una conexión.';
    repintar();
  }

  function pintarCarpeta(conexion, datos, nivel, signal) {
    const entradas = datos.entradas.sort((a, b) =>
      Number(b.tipo === 'carpeta') - Number(a.tipo === 'carpeta') || collator.compare(a.nombre, b.nombre));
    const filas = entradas.map(entrada => {
      const ruta = unir(datos.ruta, entrada.nombre);
      const carpeta = entrada.tipo === 'carpeta';
      const cat = categoria(entrada);
      const flecha = carpeta ? ico('chevron', 'ed-chev') : h('span', { class: 'ed-chev-hueco' });
      const fila = h('button', { type: 'button', class: 'ed-nodo' + (entrada.oculto ? ' oculto' : ''),
        title: ruta, 'aria-expanded': carpeta ? 'false' : null },
        flecha, ico(ICONO[cat] ?? 'archivo', 't-' + cat), h('span', { class: 'ed-nodo-nombre', texto: entrada.nombre }),
        carpeta ? null : h('span', { class: 'ed-nodo-tam', texto: bytes(entrada.tamano) }));
      fila.style.paddingLeft = (8 + nivel * 14) + 'px';
      if (!carpeta) {
        fila.onclick = () => abrir({ conexion, carpeta: datos.ruta, nombre: entrada.nombre });
        return fila;
      }

      fila.addEventListener('contextmenu', e => {
        e.preventDefault(); e.stopPropagation();
        menu?.([...accionesCrear(conexion, ruta), null, ['Abrir esta carpeta', () => navegar(conexion, ruta)]], e.clientX, e.clientY, () => fila.focus());
      });
      const hijos = h('div', { hidden: true });
      let cargada = false;
      let cargando = false;
      fila.onclick = async () => {
        hijos.hidden = !hijos.hidden;
        fila.setAttribute('aria-expanded', String(!hijos.hidden));
        flecha.classList.toggle('abierto', !hijos.hidden);
        if (hijos.hidden || cargada || cargando) return;

        cargando = true;
        const mensaje = h('p', { class: 'ed-vacio', role: 'status', texto: 'Cargando carpeta…' });
        hijos.replaceChildren(mensaje);
        try {
          const datosHijos = await ftp.listar(conexion, ruta, signal);
          if (signal.aborted) return;
          hijos.replaceChildren(...pintarCarpeta(conexion, datosHijos, nivel + 1, signal));
          cargada = true;
        } catch (e) {
          if (!signal.aborted) mensaje.textContent = e.message;
        } finally {
          cargando = false;
        }
      };
      return h('div', {}, fila, hijos);
    });
    if (datos.truncado || !filas.length) {
      filas.push(h('p', { class: 'ed-vacio', texto: datos.truncado ? 'El servidor devolvió una lista parcial.' : 'La carpeta está vacía.' }));
    }
    return filas;
  }

  async function navegar(conexion, ruta) {
    consulta?.abort();
    consulta = new AbortController();
    const solicitud = AbortSignal.any([signal, consulta.signal]);
    activo = conexion.perfil.id;
    estado.textContent = 'Cargando carpeta…';
    archivos.replaceChildren();
    try {
      const datos = await ftp.listar(conexion, ruta, solicitud);
      if (solicitud.aborted) return false;
      actual = { conexion, ruta: datos.ruta };
      const botonRuta = (icono, titulo, accion) => h('button', { class: 'fm-btn', type: 'button', title: titulo, 'aria-label': titulo, onclick: accion }, ico(icono));
      archivos.replaceChildren(
        h('div', { class: 'ed-ftp-ruta' },
          datos.padre && botonRuta('subir', 'Subir a la carpeta superior', () => navegar(conexion, datos.padre)),
          h('strong', { title: datos.ruta, texto: datos.ruta }),
          h('span', { class: 'ed-ftp-acciones' },
            botonRuta('archivo-mas', 'Nuevo archivo en esta carpeta', () => crearEn(conexion, datos.ruta, 'archivo')),
            botonRuta('carpeta-mas', 'Nueva carpeta en esta carpeta', () => crearEn(conexion, datos.ruta, 'carpeta')),
            botonRuta('actualizar', 'Actualizar', () => navegar(conexion, datos.ruta)),
            botonRuta('power', 'Desconectar', () => ftp.desconectar(conexion.perfil)))),
        ...pintarCarpeta(conexion, datos, 0, solicitud));
      estado.textContent = '';
      repintar();
      return true;
    } catch (e) {
      if (!solicitud.aborted) estado.textContent = e.message;
      return false;
    }
  }

  const ftp = crearFtp(dialogos, repintar, signal, conexiones, navegar, () => activo, volver);
  repintar();
}
